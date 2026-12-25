//! Pure-Rust Native Windows Desktop Renderer & Host: Win32 + Direct2D + DirectWrite + WIC.
//!
//! - True native Windows Arabic shaping, ligatures, diacritics, BiDi, and RTL layout via DirectWrite (`Segoe UI`).
//! - Hardware-accelerated Direct2D rounded geometry, vector icons, and ClearType text.
//! - Per-Monitor-V2 DPI awareness + DWM immersive dark/light title bar sync (Windows 10 22H2 & Windows 11).
//! - Event-driven Win32 message loop: 0% CPU when idle; timer active only during background animations.
//! - Native Windows Shell `IFileOpenDialog` (`FOS_PICKFOLDERS`) folder picker for Undelete.
//! - Native WIC offscreen Direct2D PNG renderer (`render_preview_pngs`) for CI & QA verification.

use crate::duplicate_review::MAX_PICKED_FILES;
use crate::fast_overview::OverviewState;
use crate::layout::{
    build_scene, Color, DrawCmd, IconKind, Rect, Scene, TextAlign, TextWeight, UiAction, VAlign,
};
use crate::profile_advisory::{
    AdvisoryCompletion, AdvisoryError, AdvisoryReport, ObservationRule, ProfileObservation,
};
use crate::startup_placement::{fit_startup_window, StartupWorkArea};
use crate::state::{
    spawn_desktop_worker, ActiveTab, AppState, CleanerSubTab, DesktopGuiBackend,
    DesktopWorkerMessage, StatusBanner, StatusTone, ThemeMode, UndeleteActivity, WorkerCmd,
    WorkerEvent,
};
use crate::transfer_text_flow::TransferTextStyle;
use std::collections::HashMap;
use std::ffi::{c_void, OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use text_size_snapshot::{ScaleReceipt, TextSizeState};
use transfer_text_native::{is_transfer_safety_action, NativeTransferFrame};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    BOOL, D2DERR_RECREATE_TARGET, GENERIC_WRITE, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT,
    RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND, D2D1_PRESENT_OPTIONS_NONE,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_READING_DIRECTION_LEFT_TO_RIGHT,
    DWRITE_READING_DIRECTION_RIGHT_TO_LEFT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromWindow, ScreenToClient,
    UpdateWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppPBGRA, IWICBitmap,
    IWICBitmapFrameEncode, IWICImagingFactory, WICBitmapCacheOnDemand, WICBitmapEncoderNoCache,
};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_F5, VK_NEXT, VK_PRIOR, VK_RETURN, VK_SHIFT, VK_SPACE,
    VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, ShellExecuteW, FOS_ALLOWMULTISELECT, FOS_DONTADDTORECENT,
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_NODEREFERENCELINKS,
    FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, KillTimer, LoadCursorW, PostMessageW, PostQuitMessage,
    RegisterClassExW, SetCursor, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TranslateMessage, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, GWLP_USERDATA, HCURSOR, HMENU,
    IDC_ARROW, IDC_HAND, MINMAXINFO, MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SW_SHOWNORMAL,
    WM_APP, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT, WM_SETCURSOR,
    WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW,
};

const WM_APP_WORKER_EVENT: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
const ANIM_TIMER_ID: usize = 1;
const ANIM_TIMER_MS: u32 = 70;
const INITIAL_W_DIP: f32 = 1080.0;
const INITIAL_H_DIP: f32 = 720.0;
const MIN_W_DIP: f32 = 820.0;
const MIN_H_DIP: f32 = 560.0;

unsafe fn startup_monitor_work_area(hwnd: HWND) -> Option<StartupWorkArea> {
    let mut current = RECT::default();
    GetWindowRect(hwnd, &mut current).ok()?;
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    if monitor.is_invalid() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(monitor, &mut info).as_bool() {
        return None;
    }
    let work = info.rcWork;
    Some(StartupWorkArea {
        current_origin: (current.left, current.top),
        edges: [work.left, work.top, work.right, work.bottom],
    })
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn to_utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

#[inline]
fn to_d2d_color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

#[inline]
fn to_d2d_rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

#[inline]
fn to_d2d_pt(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

pub fn is_process_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

pub fn relaunch_as_admin() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let verb = to_wide("runas");
    let file = to_wide(&exe.to_string_lossy());
    let rc = unsafe {
        ShellExecuteW(
            HWND::default(),
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (rc.0 as isize) > 32 {
        Ok(())
    } else {
        Err("تم إلغاء طلب صلاحية المسؤول".into())
    }
}

fn pick_folder_dialog_impl(owner: HWND, title: &str, private_scope: bool) -> Option<PathBuf> {
    // Preserve the existing advisory picker contract.
    pick_folder_dialog_result(owner, title, private_scope)
        .ok()
        .flatten()
}

fn folder_dialog_accepted(result: windows::core::Result<()>) -> windows::core::Result<bool> {
    match result {
        Ok(()) => Ok(true),
        // IFileDialog::Show uses HRESULT_FROM_WIN32(ERROR_CANCELLED) for user cancellation.
        Err(error) if error.code().0 == 0x800704C7u32 as i32 => Ok(false),
        Err(error) => Err(error),
    }
}

fn pick_folder_dialog_result(
    owner: HWND,
    title: &str,
    private_scope: bool,
) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let cur_opts = dialog.GetOptions()?;
        let options = cur_opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM;
        let options = if private_scope {
            options | FOS_DONTADDTORECENT | FOS_NOCHANGEDIR | FOS_NODEREFERENCELINKS
        } else {
            options
        };
        dialog.SetOptions(options)?;
        let wtitle = to_wide(title);
        let _ = dialog.SetTitle(PCWSTR(wtitle.as_ptr()));
        if !folder_dialog_accepted(dialog.Show(owner))? {
            return Ok(None);
        }
        let item = dialog.GetResult()?;
        let pwstr: PWSTR = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let mut len = 0usize;
        while *pwstr.0.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(pwstr.0, len);
        let path = PathBuf::from(OsString::from_wide(slice));
        CoTaskMemFree(Some(pwstr.0.cast()));
        Ok(Some(path))
    }
}

fn pick_duplicate_files(owner: HWND) -> Result<Option<Vec<PathBuf>>, String> {
    let picker_error = |_| "تعذّر فتح نافذة اختيار الملفات".to_string();
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(picker_error)?;
        let options = dialog.GetOptions().map_err(picker_error)?;
        dialog
            .SetOptions(
                options
                    | FOS_ALLOWMULTISELECT
                    | FOS_DONTADDTORECENT
                    | FOS_FILEMUSTEXIST
                    | FOS_FORCEFILESYSTEM
                    | FOS_NOCHANGEDIR
                    | FOS_NODEREFERENCELINKS,
            )
            .map_err(picker_error)?;
        let title = to_wide("اختر الملفات اللي عايز تتحقق من تطابقها");
        dialog
            .SetTitle(PCWSTR(title.as_ptr()))
            .map_err(picker_error)?;
        if let Err(error) = dialog.Show(owner) {
            if error.code().0 == 0x800704C7u32 as i32 {
                // ERROR_CANCELLED
                return Ok(None);
            }
            return Err(picker_error(error));
        }
        let items = dialog.GetResults().map_err(picker_error)?;
        let count = items.GetCount().map_err(picker_error)? as usize;
        if !(2..=MAX_PICKED_FILES).contains(&count) {
            return Err(format!("اختار من ملفين لحد {MAX_PICKED_FILES} ملف"));
        }
        let mut paths = Vec::with_capacity(count);
        for index in 0..count {
            let item = items.GetItemAt(index as u32).map_err(picker_error)?;
            let pwstr: PWSTR = item
                .GetDisplayName(SIGDN_FILESYSPATH)
                .map_err(picker_error)?;
            if pwstr.0.is_null() {
                return Err("تعذّر قراءة مسار ملف مختار".into());
            }
            let mut len = 0usize;
            while *pwstr.0.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(pwstr.0, len);
            let path = PathBuf::from(OsString::from_wide(slice));
            CoTaskMemFree(Some(pwstr.0.cast()));
            paths.push(path);
        }
        Ok(Some(paths))
    }
}

fn sync_dwm_titlebar(hwnd: HWND, dark: bool) {
    let val: BOOL = BOOL::from(dark);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&val as *const BOOL).cast(),
            std::mem::size_of::<BOOL>() as u32,
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct TextFormatKey {
    size_tenths: u32,
    weight: TextWeight,
    rtl: bool,
    align: TextAlign,
    valign: VAlign,
    wrap: bool,
}

struct D2dResources {
    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    round_stroke: ID2D1StrokeStyle,
    formats: HashMap<TextFormatKey, IDWriteTextFormat>,
}

impl D2dResources {
    fn new() -> Result<Self, String> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory failed: {e}"))?;
            let dwrite_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?;
            let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 4.0,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.0,
            };
            let round_stroke = d2d_factory
                .CreateStrokeStyle(&stroke_props, None)
                .map_err(|e| format!("CreateStrokeStyle failed: {e}"))?;
            Ok(Self {
                d2d_factory,
                dwrite_factory,
                round_stroke,
                formats: HashMap::new(),
            })
        }
    }

    fn text_format(&mut self, key: TextFormatKey) -> Option<IDWriteTextFormat> {
        if let Some(fmt) = self.formats.get(&key) {
            return Some(fmt.clone());
        }
        unsafe {
            let font_name = to_wide("Segoe UI");
            let locale = to_wide(if key.rtl { "ar-EG" } else { "en-US" });
            let weight = match key.weight {
                TextWeight::Regular => DWRITE_FONT_WEIGHT_NORMAL,
                TextWeight::SemiBold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
                TextWeight::Bold => DWRITE_FONT_WEIGHT_BOLD,
            };
            let fmt = self
                .dwrite_factory
                .CreateTextFormat(
                    PCWSTR(font_name.as_ptr()),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    key.size_tenths as f32 / 10.0,
                    PCWSTR(locale.as_ptr()),
                )
                .ok()?;

            let _ = fmt.SetReadingDirection(if key.rtl {
                DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
            } else {
                DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
            });

            let h_align = match (key.rtl, key.align) {
                (true, TextAlign::Right) | (false, TextAlign::Left) => {
                    DWRITE_TEXT_ALIGNMENT_LEADING
                }
                (true, TextAlign::Left) | (false, TextAlign::Right) => {
                    DWRITE_TEXT_ALIGNMENT_TRAILING
                }
                (_, TextAlign::Center) => DWRITE_TEXT_ALIGNMENT_CENTER,
            };
            let _ = fmt.SetTextAlignment(h_align);

            let v_align = match key.valign {
                VAlign::Top => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                VAlign::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            };
            let _ = fmt.SetParagraphAlignment(v_align);

            let _ = fmt.SetWordWrapping(if key.wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });

            if !key.wrap {
                if let Ok(ellipsis) = self.dwrite_factory.CreateEllipsisTrimmingSign(&fmt) {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = fmt.SetTrimming(&trim, &ellipsis);
                }
            }

            self.formats.insert(key, fmt.clone());
            Some(fmt)
        }
    }

    fn render_scene(
        &mut self,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        scene: &Scene,
    ) -> bool {
        self.render_scene_with_measured(rt, brush, scene, None)
    }

    // The explicit measured scene arrives with prevalidated, scene-scoped
    // layouts. No fallback to an unmeasured/clipped Text command is allowed.
    #[allow(clippy::type_complexity)]
    fn render_scene_with_measured(
        &mut self,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        scene: &Scene,
        mut prepared: Option<
            &mut dyn FnMut(
                &ID2D1RenderTarget,
                &ID2D1SolidColorBrush,
                &str,
                Rect,
                TransferTextStyle,
                Color,
            ),
        >,
    ) -> bool {
        if prepared.is_none()
            && scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::MeasuredTransferText { .. }))
        {
            return false;
        }
        unsafe {
            for cmd in &scene.cmds {
                match cmd {
                    DrawCmd::FillRect { rect, color } => {
                        brush.SetColor(&to_d2d_color(*color));
                        let r = to_d2d_rect(*rect);
                        rt.FillRectangle(&r, brush);
                    }
                    DrawCmd::FillRoundedRect {
                        rect,
                        radius,
                        color,
                    } => {
                        brush.SetColor(&to_d2d_color(*color));
                        let rr = D2D1_ROUNDED_RECT {
                            rect: to_d2d_rect(*rect),
                            radiusX: *radius,
                            radiusY: *radius,
                        };
                        rt.FillRoundedRectangle(&rr, brush);
                    }
                    DrawCmd::StrokeRoundedRect {
                        rect,
                        radius,
                        width,
                        color,
                    } => {
                        brush.SetColor(&to_d2d_color(*color));
                        let inset = width * 0.5;
                        let rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: rect.x + inset,
                                top: rect.y + inset,
                                right: rect.right() - inset,
                                bottom: rect.bottom() - inset,
                            },
                            radiusX: *radius,
                            radiusY: *radius,
                        };
                        rt.DrawRoundedRectangle(&rr, brush, *width, None);
                    }
                    DrawCmd::FillCircle {
                        cx,
                        cy,
                        radius,
                        color,
                    } => {
                        brush.SetColor(&to_d2d_color(*color));
                        let ell = D2D1_ELLIPSE {
                            point: to_d2d_pt(*cx, *cy),
                            radiusX: *radius,
                            radiusY: *radius,
                        };
                        rt.FillEllipse(&ell, brush);
                    }
                    DrawCmd::Line {
                        x0,
                        y0,
                        x1,
                        y1,
                        width,
                        color,
                    } => {
                        brush.SetColor(&to_d2d_color(*color));
                        rt.DrawLine(
                            to_d2d_pt(*x0, *y0),
                            to_d2d_pt(*x1, *y1),
                            brush,
                            *width,
                            None,
                        );
                    }
                    DrawCmd::Icon { kind, rect, color } => {
                        brush.SetColor(&to_d2d_color(*color));
                        draw_vector_icon(rt, brush, &self.round_stroke, *kind, *rect);
                    }
                    DrawCmd::Text {
                        text,
                        rect,
                        size,
                        weight,
                        color,
                        rtl,
                        align,
                        valign,
                        wrap,
                    } => {
                        if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
                            continue;
                        }
                        let key = TextFormatKey {
                            size_tenths: (*size * 10.0).round() as u32,
                            weight: *weight,
                            rtl: *rtl,
                            align: *align,
                            valign: *valign,
                            wrap: *wrap,
                        };
                        if let Some(fmt) = self.text_format(key) {
                            let utf16 = to_utf16(text);
                            if let Ok(layout) = self.dwrite_factory.CreateTextLayout(
                                &utf16,
                                &fmt,
                                rect.w.max(1.0),
                                rect.h.max(1.0),
                            ) {
                                brush.SetColor(&to_d2d_color(*color));
                                rt.DrawTextLayout(
                                    to_d2d_pt(rect.x, rect.y),
                                    &layout,
                                    brush,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                        }
                    }
                    DrawCmd::MeasuredTransferText {
                        text,
                        rect,
                        style,
                        color,
                    } => {
                        // Caller preflights all commands before BeginDraw;
                        // the same prepared layout checked by measurement.
                        if let Some(draw) = prepared.as_deref_mut() {
                            draw(rt, brush, text, *rect, *style, *color);
                        }
                    }
                    DrawCmd::PushClip(rect) => {
                        let r = to_d2d_rect(*rect);
                        rt.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    }
                    DrawCmd::PopClip => {
                        rt.PopAxisAlignedClip();
                    }
                }
            }
        }
        true
    }
}

unsafe fn draw_vector_icon(
    rt: &ID2D1RenderTarget,
    brush: &ID2D1SolidColorBrush,
    stroke: &ID2D1StrokeStyle,
    kind: IconKind,
    r: Rect,
) {
    let cx = r.x + r.w * 0.5;
    let cy = r.y + r.h * 0.5;
    let w = r.w;
    let h = r.h;
    let sw = (w * 0.11).clamp(1.4, 2.2);

    match kind {
        IconKind::BrandEmblem => {
            // Crisp geometric sparkle + layered disk emblem
            let s = w * 0.36;
            rt.DrawLine(
                to_d2d_pt(cx, cy - s),
                to_d2d_pt(cx, cy + s),
                brush,
                sw * 1.1,
                stroke,
            );
            rt.DrawLine(
                to_d2d_pt(cx - s, cy),
                to_d2d_pt(cx + s, cy),
                brush,
                sw * 1.1,
                stroke,
            );
            let d = s * 0.62;
            rt.DrawLine(
                to_d2d_pt(cx - d, cy - d),
                to_d2d_pt(cx + d, cy + d),
                brush,
                sw * 0.9,
                stroke,
            );
            rt.DrawLine(
                to_d2d_pt(cx + d, cy - d),
                to_d2d_pt(cx - d, cy + d),
                brush,
                sw * 0.9,
                stroke,
            );
            let center = D2D1_ELLIPSE {
                point: to_d2d_pt(cx, cy),
                radiusX: w * 0.14,
                radiusY: h * 0.14,
            };
            rt.FillEllipse(&center, brush);
        }
        IconKind::Cleaner => {
            // Four-point sparkle icon
            let s = w * 0.38;
            rt.DrawLine(
                to_d2d_pt(cx, cy - s),
                to_d2d_pt(cx, cy + s),
                brush,
                sw,
                stroke,
            );
            rt.DrawLine(
                to_d2d_pt(cx - s, cy),
                to_d2d_pt(cx + s, cy),
                brush,
                sw,
                stroke,
            );
            let d = s * 0.48;
            rt.DrawLine(
                to_d2d_pt(cx - d, cy - d),
                to_d2d_pt(cx + d, cy + d),
                brush,
                sw * 0.85,
                stroke,
            );
            rt.DrawLine(
                to_d2d_pt(cx + d, cy - d),
                to_d2d_pt(cx - d, cy + d),
                brush,
                sw * 0.85,
                stroke,
            );
        }
        IconKind::AppMove => {
            // Bidirectional horizontal transfer arrows
            let y1 = r.y + h * 0.32;
            let y2 = r.y + h * 0.68;
            let x0 = r.x + w * 0.16;
            let x1 = r.x + w * 0.84;
            rt.DrawLine(to_d2d_pt(x0, y1), to_d2d_pt(x1, y1), brush, sw, stroke);
            rt.DrawLine(
                to_d2d_pt(x1 - w * 0.2, y1 - h * 0.16),
                to_d2d_pt(x1, y1),
                brush,
                sw,
                stroke,
            );
            rt.DrawLine(
                to_d2d_pt(x1 - w * 0.2, y1 + h * 0.16),
                to_d2d_pt(x1, y1),
                brush,
                sw,
                stroke,
            );
            rt.DrawLine(to_d2d_pt(x0, y2), to_d2d_pt(x1, y2), brush, sw, stroke);
            rt.DrawLine(
                to_d2d_pt(x0 + w * 0.2, y2 - h * 0.16),
                to_d2d_pt(x0, y2),
                brush,
                sw,
                stroke,
            );
            rt.DrawLine(
                to_d2d_pt(x0 + w * 0.2, y2 + h * 0.16),
                to_d2d_pt(x0, y2),
                brush,
                sw,
                stroke,
            );
        }
        IconKind::Undelete => {
            // History clock/restore circle + hands
            let ell = D2D1_ELLIPSE {
                point: to_d2d_pt(cx, cy),
                radiusX: w * 0.38,
                radiusY: h * 0.38,
            };
            rt.DrawEllipse(&ell, brush, sw, stroke);
            rt.DrawLine(
                to_d2d_pt(cx, cy),
                to_d2d_pt(cx, cy - h * 0.22),
                brush,
                sw,
                stroke,
            );
            rt.DrawLine(
                to_d2d_pt(cx, cy),
                to_d2d_pt(cx + w * 0.18, cy + h * 0.10),
                brush,
                sw,
                stroke,
            );
        }
        IconKind::Settings => {
            // Three horizontal sliders with knobs
            for (frac, knob_frac) in [(0.25f32, 0.35f32), (0.50, 0.68), (0.75, 0.42)] {
                let ly = r.y + h * frac;
                rt.DrawLine(
                    to_d2d_pt(r.x + w * 0.14, ly),
                    to_d2d_pt(r.x + w * 0.86, ly),
                    brush,
                    sw * 0.9,
                    stroke,
                );
                let ell = D2D1_ELLIPSE {
                    point: to_d2d_pt(r.x + w * knob_frac, ly),
                    radiusX: w * 0.11,
                    radiusY: h * 0.11,
                };
                rt.FillEllipse(&ell, brush);
            }
        }
        IconKind::Shield => {
            let top = to_d2d_pt(cx, r.y + h * 0.1);
            let lt = to_d2d_pt(r.x + w * 0.18, r.y + h * 0.28);
            let rt_p = to_d2d_pt(r.x + w * 0.82, r.y + h * 0.28);
            let lm = to_d2d_pt(r.x + w * 0.22, r.y + h * 0.64);
            let rm = to_d2d_pt(r.x + w * 0.78, r.y + h * 0.64);
            let bot = to_d2d_pt(cx, r.y + h * 0.9);
            rt.DrawLine(top, lt, brush, sw, stroke);
            rt.DrawLine(top, rt_p, brush, sw, stroke);
            rt.DrawLine(lt, lm, brush, sw, stroke);
            rt.DrawLine(rt_p, rm, brush, sw, stroke);
            rt.DrawLine(lm, bot, brush, sw, stroke);
            rt.DrawLine(rm, bot, brush, sw, stroke);
        }
        IconKind::Sun => {
            let ell = D2D1_ELLIPSE {
                point: to_d2d_pt(cx, cy),
                radiusX: w * 0.22,
                radiusY: h * 0.22,
            };
            rt.DrawEllipse(&ell, brush, sw, stroke);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (s, c) = a.sin_cos();
                rt.DrawLine(
                    to_d2d_pt(cx + c * w * 0.33, cy + s * h * 0.33),
                    to_d2d_pt(cx + c * w * 0.45, cy + s * h * 0.45),
                    brush,
                    sw * 0.9,
                    stroke,
                );
            }
        }
        IconKind::Moon => {
            // Crisp crescent moon silhouette using smooth arc segments
            let r_out = w * 0.36;
            let pts = [
                (0.18f32, -0.92f32),
                (-0.42, -0.78),
                (-0.82, -0.30),
                (-0.82, 0.34),
                (-0.40, 0.80),
                (0.22, 0.90),
                (0.72, 0.56),
                (0.22, 0.50),
                (-0.14, 0.14),
                (-0.14, -0.34),
                (0.18, -0.92),
            ];
            for seg in pts.windows(2) {
                rt.DrawLine(
                    to_d2d_pt(cx + seg[0].0 * r_out, cy + seg[0].1 * r_out),
                    to_d2d_pt(cx + seg[1].0 * r_out, cy + seg[1].1 * r_out),
                    brush,
                    sw,
                    stroke,
                );
            }
        }
        IconKind::Folder => {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: r.x + w * 0.12,
                    top: r.y + h * 0.28,
                    right: r.x + w * 0.88,
                    bottom: r.y + h * 0.84,
                },
                radiusX: 2.0,
                radiusY: 2.0,
            };
            rt.DrawRoundedRectangle(&rr, brush, sw, stroke);
            rt.DrawLine(
                to_d2d_pt(r.x + w * 0.14, r.y + h * 0.22),
                to_d2d_pt(r.x + w * 0.48, r.y + h * 0.22),
                brush,
                sw,
                stroke,
            );
        }
        IconKind::Refresh => {
            let ell = D2D1_ELLIPSE {
                point: to_d2d_pt(cx, cy),
                radiusX: w * 0.34,
                radiusY: h * 0.34,
            };
            rt.DrawEllipse(&ell, brush, sw, stroke);
        }
        IconKind::Check => {
            let p0 = to_d2d_pt(r.x + w * 0.18, r.y + h * 0.54);
            let p1 = to_d2d_pt(r.x + w * 0.42, r.y + h * 0.78);
            let p2 = to_d2d_pt(r.x + w * 0.84, r.y + h * 0.24);
            rt.DrawLine(p0, p1, brush, sw * 1.15, stroke);
            rt.DrawLine(p1, p2, brush, sw * 1.15, stroke);
        }
        IconKind::ChevronDown => {
            let p0 = to_d2d_pt(r.x + w * 0.20, r.y + h * 0.34);
            let p1 = to_d2d_pt(cx, r.y + h * 0.68);
            let p2 = to_d2d_pt(r.x + w * 0.80, r.y + h * 0.34);
            rt.DrawLine(p0, p1, brush, sw, stroke);
            rt.DrawLine(p1, p2, brush, sw, stroke);
        }
        IconKind::ChevronLeft => {
            let p0 = to_d2d_pt(r.x + w * 0.64, r.y + h * 0.20);
            let p1 = to_d2d_pt(r.x + w * 0.32, cy);
            let p2 = to_d2d_pt(r.x + w * 0.64, r.y + h * 0.80);
            rt.DrawLine(p0, p1, brush, sw, stroke);
            rt.DrawLine(p1, p2, brush, sw, stroke);
        }
        IconKind::Spinner(tick) => {
            let segs = 8usize;
            let active = (tick as usize) % segs;
            let r_in = w * 0.22;
            let r_out = w * 0.42;
            for i in 0..segs {
                let a = (i as f32) * std::f32::consts::TAU / (segs as f32);
                let (s, c) = a.sin_cos();
                let dist = (i + segs - active) % segs;
                let width = if dist == 0 {
                    sw * 1.35
                } else if dist <= 2 {
                    sw * 1.0
                } else {
                    sw * 0.55
                };
                rt.DrawLine(
                    to_d2d_pt(cx + c * r_in, cy + s * r_in),
                    to_d2d_pt(cx + c * r_out, cy + s * r_out),
                    brush,
                    width,
                    stroke,
                );
            }
        }
    }
}

#[cfg(test)]
type MockUndeletePicker = fn(&mut WindowHost) -> Result<Option<PathBuf>, std::io::ErrorKind>;

struct WindowHost {
    hwnd: HWND,
    dpi: u32,
    width_dip: f32,
    height_dip: f32,
    state: AppState,
    cmd_tx: Sender<WorkerCmd>,
    evt_rx: Receiver<DesktopWorkerMessage>,
    d2d: D2dResources,
    render_target: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    last_scene: Option<Scene>,
    text_size: TextSizeState,
    scene_epoch: u64,
    published_epoch: Option<u64>,
    hovered: Option<UiAction>,
    pressed: Option<UiAction>,
    keyboard_focus: Option<UiAction>,
    #[cfg(test)]
    mock_undelete_picker: Option<MockUndeletePicker>,
    #[cfg(test)]
    mock_duplicate_picker: Option<fn(&mut WindowHost) -> Result<Option<Vec<PathBuf>>, String>>,
    tracking_mouse: bool,
    dragging_scrollbar: bool,
    dragging_sidebar: bool,
    sidebar_scroll: f32,
    drag_start_y: f32,
    drag_start_scroll: f32,
    timer_running: bool,
    cursor_arrow: HCURSOR,
    cursor_hand: HCURSOR,
}

impl WindowHost {
    fn ensure_render_target(&mut self) -> Result<(), String> {
        if self.render_target.is_some() && self.brush.is_some() {
            return Ok(());
        }
        unsafe {
            let mut rc = RECT::default();
            let _ = GetClientRect(self.hwnd, &mut rc);
            let px_w = (rc.right - rc.left).max(1) as u32;
            let px_h = (rc.bottom - rc.top).max(1) as u32;

            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: self.dpi as f32,
                dpiY: self.dpi as f32,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U {
                    width: px_w,
                    height: px_h,
                },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            let rt = self
                .d2d
                .d2d_factory
                .CreateHwndRenderTarget(&rt_props, &hwnd_props)
                .map_err(|e| format!("CreateHwndRenderTarget failed: {e}"))?;
            rt.SetDpi(self.dpi as f32, self.dpi as f32);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
            let brush = rt
                .CreateSolidColorBrush(&to_d2d_color(Color::WHITE), None)
                .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))?;
            self.render_target = Some(rt);
            self.brush = Some(brush);
        }
        Ok(())
    }

    fn discard_render_target(&mut self) {
        self.brush = None;
        self.render_target = None;
    }

    fn sync_busy_timer(&mut self) {
        let should_run = self.state.is_any_busy();
        unsafe {
            if should_run && !self.timer_running {
                let _ = SetTimer(self.hwnd, ANIM_TIMER_ID, ANIM_TIMER_MS, None);
                self.timer_running = true;
            } else if !should_run && self.timer_running {
                let _ = KillTimer(self.hwnd, ANIM_TIMER_ID);
                self.timer_running = false;
            }
        }
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, BOOL(0));
        }
    }

    fn px_to_dip(&self, px: i32) -> f32 {
        (px as f32) * 96.0 / (self.dpi.max(96) as f32)
    }

    fn scaled_transfer_active(&self) -> bool {
        self.text_size.enlarged() && self.state.tab == ActiveTab::Transfer
    }

    fn scaled_overview_active(&self) -> bool {
        self.text_size.enlarged() && self.state.tab == ActiveTab::Overview
    }
    fn scaled_cleaner_active(&self) -> bool {
        self.text_size.enlarged() && self.state.tab == ActiveTab::Cleaner
    }
    fn scaled_undelete_active(&self) -> bool {
        self.text_size.enlarged() && self.state.tab == ActiveTab::Undelete
    }
    fn scaled_appmove_active(&self) -> bool {
        self.text_size.enlarged() && self.state.tab == ActiveTab::AppMove
    }
    fn scaled_settings_active(&self) -> bool {
        self.text_size.enlarged() && self.state.tab == ActiveTab::Settings
    }
    fn scaled_scene_active(&self) -> bool {
        self.text_size.enlarged()
            && matches!(
                self.state.tab,
                ActiveTab::Home
                    | ActiveTab::Transfer
                    | ActiveTab::Overview
                    | ActiveTab::Cleaner
                    | ActiveTab::Undelete
                    | ActiveTab::AppMove
                    | ActiveTab::Settings
            )
    }

    fn interactive_scene(&self) -> Option<&Scene> {
        if self.scaled_scene_active() && self.published_epoch != Some(self.scene_epoch) {
            return None;
        }
        self.last_scene.as_ref()
    }

    // Geometry changes retire interactive hits immediately. During scrolling,
    // retain the prior scrollbar extent only to continue a drag, not to
    // resolve a button press or keyboard action.
    fn retire_geometry(&mut self, clear_frame: bool, clear_focus: bool) {
        self.scene_epoch = self.scene_epoch.wrapping_add(1);
        self.published_epoch = None;
        let cancel_capture = self.pressed.is_some() || (clear_frame && self.dragging_scrollbar);
        self.pressed = None;
        self.hovered = None;
        if clear_frame {
            self.last_scene = None;
            self.dragging_scrollbar = false;
            self.dragging_sidebar = false;
        }
        if clear_focus {
            self.keyboard_focus = None;
        }
        if cancel_capture && !self.hwnd.is_invalid() {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }

    fn retire_scaled_scroll(&mut self) {
        if self.scaled_scene_active() {
            self.retire_geometry(false, false);
        }
    }

    // The background provider is not activated automatically until the
    // enlarged scene covers Restore and remaining Transfer controls. This
    // entry accepts explicit injected receipts; no OS-setting write.
    #[allow(dead_code)]
    fn apply_text_size_receipt(&mut self, receipt: ScaleReceipt) -> bool {
        let was_enlarged = self.text_size.enlarged();
        if !self.text_size.apply(receipt) {
            return false;
        }
        self.retire_geometry(
            true,
            !matches!(
                self.state.tab,
                ActiveTab::Home | ActiveTab::Overview | ActiveTab::Cleaner | ActiveTab::Undelete
            ),
        );
        if !was_enlarged && self.scaled_appmove_active() {
            // A prior baseline preview is not a measured local review.
            self.state.pending_move_idx = None;
        }
        if !self.text_size.enlarged() {
            self.sidebar_scroll = 0.0;
            if was_enlarged && self.state.tab == ActiveTab::AppMove {
                // Local review must never persist as baseline move confirmation.
                self.state.pending_move_idx = None;
            }
            if was_enlarged
                && (self.state.tab == ActiveTab::AppMove
                    || self.state.tab == ActiveTab::Settings
                    || self.state.tab == ActiveTab::Undelete
                    || (self.state.tab == ActiveTab::Cleaner
                        && self.state.cleaner_subtab == CleanerSubTab::Duplicates))
            {
                // Reconcile only these explicit measured-to-baseline transitions.
                // The ordinary 100% scene stays unchanged; never publish
                // a first frame at a former enlarged, out-of-range offset.
                let max_scroll = self.cleaner_keyboard_scene().max_scroll;
                let scroll = self.state.current_scroll().min(max_scroll);
                self.state.set_current_scroll(scroll);
            }
        }
        if !self.hwnd.is_invalid() {
            self.invalidate();
        }
        true
    }

    fn prepare_scene_frame(&mut self) -> NativeTransferFrame {
        NativeTransferFrame::build_with_sidebar_scroll(
            &mut self.d2d,
            &self.state,
            self.width_dip,
            self.height_dip,
            self.hovered.as_ref(),
            self.pressed.as_ref(),
            self.text_size.effective_scale(),
            self.text_size.stale(),
            self.sidebar_scroll,
            None,
        )
    }

    // A stale generation or any failed drawing must not publish scene hits.
    fn publish_scene_frame(&mut self, epoch: u64, scene: Scene, rendered: bool) -> bool {
        if epoch != self.scene_epoch {
            return false;
        }
        if !rendered {
            self.retire_geometry(true, true);
            return false;
        }
        if self.state.current_scroll() > scene.max_scroll {
            self.state.set_current_scroll(scene.max_scroll);
        }
        self.sidebar_scroll = scene
            .sidebar
            .as_ref()
            .map_or(0.0, |rail| rail.scroll_offset);
        self.last_scene = Some(scene);
        self.published_epoch = Some(epoch);
        true
    }

    fn on_paint(&mut self) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(self.hwnd, &mut ps);

            if self.ensure_render_target().is_ok() {
                let epoch = self.scene_epoch;
                let mut frame = self.prepare_scene_frame();
                if let Some(overlay) = self
                    .keyboard_focus
                    .as_ref()
                    .and_then(|focus| frame.scene.keyboard_focus_overlay(focus, self.state.theme))
                {
                    frame
                        .scene
                        .cmds
                        .push(DrawCmd::PushClip(frame.scene.content_viewport));
                    frame.scene.cmds.push(overlay);
                    frame.scene.cmds.push(DrawCmd::PopClip);
                }

                let mut recreate = false;
                let mut rendered = false;
                if let (Some(rt), Some(brush)) = (&self.render_target, &self.brush) {
                    rt.BeginDraw();
                    let prepared = frame.render(&mut self.d2d, rt, brush);
                    match rt.EndDraw(None, None) {
                        Ok(()) => rendered = prepared,
                        Err(err) => {
                            recreate = err.code() == D2DERR_RECREATE_TARGET;
                        }
                    }
                }
                self.publish_scene_frame(epoch, frame.scene, rendered);
                if recreate {
                    self.discard_render_target();
                    self.invalidate();
                }
            } else {
                self.retire_geometry(true, true);
            }

            let _ = EndPaint(self.hwnd, &ps);
        }
    }

    fn on_resize(&mut self, px_w: u32, px_h: u32) {
        let w = px_w.max(1);
        let h = px_h.max(1);
        self.width_dip = (w as f32) * 96.0 / (self.dpi.max(96) as f32);
        self.height_dip = (h as f32) * 96.0 / (self.dpi.max(96) as f32);
        if let Some(ref rt) = self.render_target {
            let size = D2D_SIZE_U {
                width: w,
                height: h,
            };
            unsafe {
                if rt.Resize(&size).is_err() {
                    self.discard_render_target();
                }
            }
        }
        if self.scaled_scene_active() {
            self.retire_geometry(
                true,
                !matches!(
                    self.state.tab,
                    ActiveTab::Home
                        | ActiveTab::Overview
                        | ActiveTab::Cleaner
                        | ActiveTab::Undelete
                ),
            );
        }
        self.invalidate();
    }

    fn poll_worker(&mut self) {
        let mut changed = false;
        let receive_error = loop {
            let DesktopWorkerMessage {
                event: ev,
                archive_written_prefix,
            } = match self.evt_rx.try_recv() {
                Ok(event) => event,
                Err(err) => break err,
            };
            let sync_theme = matches!(ev, WorkerEvent::Initialized { .. });
            let overview = self.state.tab == ActiveTab::Overview;
            let overview_busy = self.state.fast_overview.busy();
            let advisory_busy = self.state.profile_advisory.busy();
            let following_advisory = overview
                && advisory_busy
                && matches!(ev, WorkerEvent::ProfileAdvisory(_))
                && if self.scaled_overview_active() {
                    self.interactive_scene()
                        .is_some_and(Scene::follows_advisory_status)
                } else {
                    self.cleaner_keyboard_scene().follows_advisory_status()
                };
            if !overview
                && matches!(
                    ev,
                    WorkerEvent::Analyzed { .. }
                        | WorkerEvent::Drives(_)
                        | WorkerEvent::DeletedSafe { .. }
                )
            {
                self.keyboard_focus = None;
            }
            if self.scaled_appmove_active()
                && matches!(
                    &ev,
                    WorkerEvent::AppsDiscovered { .. }
                        | WorkerEvent::AppMoved { .. }
                        | WorkerEvent::AppRestored { .. }
                        | WorkerEvent::AppManaged(_)
                        | WorkerEvent::PersonalFolderMoved { .. }
                        | WorkerEvent::Drives(_)
                        | WorkerEvent::Initialized { .. }
                )
            {
                // A replacement inventory or target list retires the local preview.
                self.state.pending_move_idx = None;
            }
            self.state
                .apply_event_with_archive_prefix(ev, archive_written_prefix);
            if overview {
                if following_advisory
                    && !self.state.profile_advisory.busy()
                    && self
                        .state
                        .profile_advisory
                        .outcome()
                        .is_some_and(|result| result.as_ref().is_ok_and(|r| !r.items.is_empty()))
                {
                    if let Some(scroll) = self.overview_navigation_scene().reveal_advisory_status()
                    {
                        self.state.set_current_scroll(scroll);
                    }
                }
                let retired = match self.keyboard_focus.as_ref() {
                    Some(UiAction::CancelFastOverview)
                        if overview_busy && !self.state.fast_overview.busy() =>
                    {
                        Some(UiAction::CancelFastOverview)
                    }
                    Some(UiAction::CancelProfileAdvisory)
                        if advisory_busy && !self.state.profile_advisory.busy() =>
                    {
                        Some(UiAction::CancelProfileAdvisory)
                    }
                    _ => None,
                };
                if let Some(retired) = retired {
                    if retired == UiAction::CancelProfileAdvisory {
                        // Repair the retired keyboard target without reclaiming the
                        // viewport if the user scrolled elsewhere during the review.
                        self.keyboard_focus = self
                            .overview_navigation_scene()
                            .overview_replacement_focus(&retired);
                    } else {
                        self.restore_overview_focus(&retired);
                    }
                }
            }
            if sync_theme {
                sync_dwm_titlebar(self.hwnd, self.state.theme.is_dark());
            }
            changed = true;
        };
        if receive_error == std::sync::mpsc::TryRecvError::Disconnected
            && self.state.handle_archive_refresh_disconnect()
        {
            changed = true;
        }
        if self
            .state
            .fast_overview
            .handle_worker_receive_error(receive_error)
        {
            if matches!(
                self.keyboard_focus.as_ref(),
                Some(UiAction::RunFastOverview | UiAction::CancelFastOverview)
            ) {
                self.keyboard_focus = None;
            }
            changed = true;
        }
        if changed {
            if self.scaled_scene_active() {
                self.retire_geometry(
                    true,
                    !matches!(
                        self.state.tab,
                        ActiveTab::Home
                            | ActiveTab::Overview
                            | ActiveTab::Cleaner
                            | ActiveTab::Undelete
                    ),
                );
            }
            self.sync_busy_timer();
            self.invalidate();
        }
    }

    fn queue_undelete(&mut self, activity: UndeleteActivity, command: WorkerCmd) {
        debug_assert!(!self.state.undelete_busy());
        let accepted = self.cmd_tx.send(command).is_ok();
        self.state.note_undelete_enqueue(activity, accepted);
    }

    fn handle_action(&mut self, action: UiAction) {
        let was_scaled = self.scaled_scene_active();
        if self.scaled_cleaner_active() {
            // Enlarged Safe review, Smart local selection, and read-only
            // Tree snapshot and explicit Duplicate Review. No ConfirmClean,
            // Undo, Smart/Tree quarantine, worker-backed Tree drill/back or other unmeasured mutation
            // can be dispatched through this path. Existing Ctrl+digit
            // navigation and safe Escape cancellation remain.
            let allowed = match &action {
                UiAction::SwitchTab(_)
                | UiAction::ToggleTheme
                | UiAction::ElevateAdmin
                | UiAction::CancelConfirmClean => true,
                // Existing explicit F5 scan shortcut is safe only with
                // a current scoped and measured action target. Keyboard
                // focus/activation still requires a fully revealed row.
                UiAction::RunAnalyze => self
                    .interactive_scene()
                    .is_some_and(|scene| scene.keyboard_target(&action).is_some()),
                UiAction::RefreshDrives
                | UiAction::SelectCleanerDrive(_)
                | UiAction::SetCleanerSubTab(_)
                | UiAction::RequestConfirmClean
                | UiAction::ToggleSafeItem(_)
                | UiAction::ToggleExpandItem(_)
                | UiAction::SafePagePrevious
                | UiAction::SafePageNext => self
                    .interactive_scene()
                    .is_some_and(|scene| scene.hits.iter().any(|hit| hit.action == action)),
                UiAction::PickDuplicateFiles | UiAction::VerifyDuplicateFiles => {
                    self.state.cleaner_subtab == CleanerSubTab::Duplicates
                        && self
                            .interactive_scene()
                            .is_some_and(|scene| scene.hits.iter().any(|hit| hit.action == action))
                }
                UiAction::ToggleSmartFinding(_) | UiAction::ToggleSmartSelectAll => {
                    self.state.cleaner_subtab == CleanerSubTab::Smart
                        && self
                            .interactive_scene()
                            .is_some_and(|scene| scene.hits.iter().any(|hit| hit.action == action))
                }
                _ => false,
            };
            if !allowed {
                return;
            }
        }
        if self.scaled_undelete_active() {
            // Measured read-only recovery review: no raw scan, folder picker,
            // elevation, Vault/image, Save, or unrelated worker action.
            let allowed = match &action {
                UiAction::SwitchTab(_) => true,
                UiAction::ToggleTheme => {
                    self.state.undelete_subtab == crate::state::UndeleteSubTab::Recovery
                }
                UiAction::SetUndeleteSubTab(_) => self
                    .interactive_scene()
                    .is_some_and(|scene| scene.hits.iter().any(|hit| hit.action == action)),
                UiAction::SelectUndeleteSource(_)
                | UiAction::SetUndeleteFilter(_)
                | UiAction::ToggleUndeleteSelect(_)
                | UiAction::ToggleUndeleteSelectAll
                | UiAction::ToggleUndeletePreview(_) => {
                    self.state.undelete_subtab == crate::state::UndeleteSubTab::Recovery
                        && !self.state.undelete_busy()
                        && self
                            .interactive_scene()
                            .is_some_and(|scene| scene.hits.iter().any(|hit| hit.action == action))
                }
                _ => false,
            };
            if !allowed {
                return;
            }
        }
        if self.scaled_appmove_active() {
            // A local review is not consent for a move, restore, folder write,
            // uninstall/repair, discovery, elevation, or any other worker op.
            let allowed = match &action {
                UiAction::SwitchTab(_) | UiAction::ToggleTheme => true,
                UiAction::SetAppSubTab(_) => self
                    .interactive_scene()
                    .is_some_and(|s| s.hits.iter().any(|h| h.action == action)),
                UiAction::SelectAppMoveTarget(drive) => {
                    self.state.drives_loaded
                        && !self.state.drives_busy
                        && !self.state.apps_busy
                        && self
                            .state
                            .drives
                            .iter()
                            .filter(|d| d.letter.eq_ignore_ascii_case(drive))
                            .take(2)
                            .count()
                            == 1
                        && self
                            .state
                            .drives
                            .iter()
                            .any(|d| d.letter.as_str() == drive.as_str())
                        && self
                            .interactive_scene()
                            .is_some_and(|s| s.hits.iter().any(|h| h.action == action))
                }
                UiAction::RequestMoveApp(index) => self
                    .interactive_scene()
                    .is_some_and(|s| s.appmove_review_matches(&self.state, *index)),
                UiAction::CancelMoveApp => self.state.pending_move_idx.is_some(),
                _ => false,
            };
            if !allowed {
                return;
            }
        }
        if self.scaled_settings_active() && !matches!(&action, UiAction::SwitchTab(_)) {
            // The enlarged settings screen is a read-only snapshot.
            // Do not enqueue persisted settings changes or elevation.
            return;
        }
        let is_measured_safety = (self.scaled_transfer_active()
            && is_transfer_safety_action(&action))
            || (was_scaled && matches!(action, UiAction::ElevateAdmin | UiAction::ToggleTheme))
            || (was_scaled
                && self.state.tab == ActiveTab::Home
                && matches!(
                    action,
                    UiAction::OpenHomeGoal(_) | UiAction::ToggleHomeTasks
                ))
            || (self.scaled_overview_active()
                && matches!(
                    action,
                    UiAction::RunFastOverview
                        | UiAction::PickAdvisoryProfile
                        | UiAction::RunProfileAdvisory
                ));
        if is_measured_safety
            && !self
                .interactive_scene()
                .is_some_and(|scene| scene.hits.iter().any(|hit| hit.action == action))
        {
            return;
        }
        if was_scaled {
            self.retire_geometry(
                true,
                !matches!(
                    self.state.tab,
                    ActiveTab::Home
                        | ActiveTab::Overview
                        | ActiveTab::Cleaner
                        | ActiveTab::Undelete
                ),
            );
        }
        match action {
            UiAction::OpenHomeGoal(goal) => {
                // Unlike SwitchTab, opening a Home goal cannot send work.
                if self.state.open_home_goal(goal) {
                    self.keyboard_focus = None;
                    if self.scaled_appmove_active() {
                        self.state.pending_move_idx = None;
                    }
                    if self.state.tab == ActiveTab::Cleaner
                        && self.state.cleaner_subtab == crate::state::CleanerSubTab::Duplicates
                    {
                        let scroll = self
                            .cleaner_navigation_scene()
                            .reveal_duplicate_entry()
                            .unwrap_or(0.0);
                        self.state.set_current_scroll(scroll);
                    }
                }
            }
            UiAction::ToggleHomeTasks => {
                if self.state.tab == ActiveTab::Home {
                    self.state.home_more = !self.state.home_more;
                    if matches!(self.keyboard_focus, Some(UiAction::OpenHomeGoal(_))) {
                        self.keyboard_focus = Some(UiAction::ToggleHomeTasks);
                    }
                }
            }
            UiAction::SwitchTab(tab) => {
                if self.state.tab != tab {
                    self.keyboard_focus = None;
                    if self.text_size.enlarged()
                        && (self.state.tab == ActiveTab::AppMove || tab == ActiveTab::AppMove)
                    {
                        self.state.pending_move_idx = None;
                    }
                    self.state
                        .set_navigation_view(tab, self.state.transfer_subtab);
                    if tab == ActiveTab::AppMove
                        && !self.text_size.enlarged()
                        && !self.state.apps_loaded
                        && !self.state.apps_busy
                    {
                        self.state.apps_busy = true;
                        let _ = self.cmd_tx.send(WorkerCmd::DiscoverApps);
                    } else if tab == ActiveTab::Transfer
                        && !self.state.transfer_loaded
                        && !self.state.transfer_busy
                    {
                        self.state.transfer_busy = true;
                        let _ = self.cmd_tx.send(WorkerCmd::LoadTransferHub);
                    }
                }
            }
            UiAction::ToggleTheme => {
                self.state.theme = self.state.theme.toggle();
                sync_dwm_titlebar(self.hwnd, self.state.theme.is_dark());
                let _ = self.cmd_tx.send(WorkerCmd::UpdateSettings {
                    refpack_enabled: self.state.refpack_enabled,
                    live_query_opt_in: self.state.live_query_opt_in,
                    dark_mode: self.state.theme.is_dark(),
                    quarantine_days: self.state.quarantine_days,
                });
            }
            UiAction::ElevateAdmin
                if matches!(self.state.tab, ActiveTab::Home | ActiveTab::Overview) => {}
            UiAction::ElevateAdmin => match relaunch_as_admin() {
                Ok(()) => unsafe {
                    PostQuitMessage(0);
                },
                Err(msg) => {
                    self.state.global_banner = Some(StatusBanner {
                        tone: StatusTone::Warning,
                        text: msg,
                    });
                }
            },
            UiAction::RefreshDrives => {
                if !self.state.drives_busy {
                    self.state.drives_busy = true;
                    let _ = self.cmd_tx.send(WorkerCmd::RefreshDrives);
                }
            }
            UiAction::RunFastOverview => {
                if self.state.tab == ActiveTab::Overview && !self.state.profile_advisory.busy() {
                    if let Some(job) = self.state.fast_overview.begin() {
                        self.state.set_current_scroll(0.0);
                        if self.cmd_tx.send(WorkerCmd::RunFastOverview(job)).is_err() {
                            self.state.fast_overview.start_failed();
                        }
                        // Keep keyboard users on the safe stop control as the page changes state.
                        if self.keyboard_focus.as_ref() == Some(&UiAction::RunFastOverview) {
                            let scene = self.overview_navigation_scene();
                            if self.scaled_overview_active()
                                && scene
                                    .keyboard_target(&UiAction::CancelFastOverview)
                                    .is_none()
                            {
                                self.keyboard_focus = None;
                            } else {
                                self.focus_cleaner_target(&scene, &UiAction::CancelFastOverview);
                            }
                        }
                    }
                }
            }
            UiAction::CancelFastOverview => {
                if self.state.tab == ActiveTab::Overview {
                    self.state.fast_overview.cancel();
                }
            }
            UiAction::PickAdvisoryProfile => {
                if self.state.tab == ActiveTab::Overview && !self.state.profile_advisory.busy() {
                    let keyboard =
                        self.keyboard_focus.as_ref() == Some(&UiAction::PickAdvisoryProfile);
                    let selected =
                        pick_folder_dialog_impl(self.hwnd, "اختار مجلّد حساب واحد داخل Users", true)
                            .is_some_and(|path| self.state.profile_advisory.select(path));
                    if keyboard {
                        self.restore_overview_focus(&UiAction::PickAdvisoryProfile);
                    } else if selected {
                        let scene = self.overview_navigation_scene();
                        if let Some(scroll) = scene.reveal_advisory_controls() {
                            self.state.set_current_scroll(scroll);
                        }
                    }
                }
            }
            UiAction::RunProfileAdvisory => {
                if self.state.tab == ActiveTab::Overview && !self.state.fast_overview.busy() {
                    if let Some(job) = self.state.profile_advisory.begin() {
                        let epoch = job.epoch;
                        let started = self.cmd_tx.send(WorkerCmd::RunProfileAdvisory(job)).is_ok();
                        if !started {
                            self.state.profile_advisory.finish(AdvisoryCompletion {
                                epoch,
                                result: Err(AdvisoryError::Unsupported),
                            });
                        }
                        let scene = self.overview_navigation_scene();
                        if started
                            && self.keyboard_focus.as_ref() == Some(&UiAction::RunProfileAdvisory)
                        {
                            if self.scaled_overview_active()
                                && scene
                                    .keyboard_target(&UiAction::CancelProfileAdvisory)
                                    .is_none()
                            {
                                self.keyboard_focus = None;
                            } else {
                                self.focus_cleaner_target(&scene, &UiAction::CancelProfileAdvisory);
                            }
                        }
                        if let Some(scroll) = scene.reveal_advisory_status() {
                            self.state.set_current_scroll(scroll);
                        }
                    }
                }
            }
            UiAction::CancelProfileAdvisory => {
                if self.state.tab == ActiveTab::Overview {
                    self.state.profile_advisory.cancel();
                }
            }
            UiAction::SelectCleanerDrive(drv) => {
                if !self.state.cleaner_busy && !self.state.cleaner_drive.eq_ignore_ascii_case(&drv)
                {
                    self.state.cleaner_drive = drv.clone();
                    self.state.summary = None;
                    self.state.analyzed_items.clear();
                    self.state.inventory = None;
                    self.state.tree_stack.clear();
                    self.state.clear_tree_projection();
                    self.state.selected_smart_ids.clear();
                    self.state.reset_safe_selection();
                    self.state.duplicate_review.invalidate();
                    self.state.cleaner_status = None;
                    if self.scaled_cleaner_active() {
                        self.restore_scaled_cleaner_focus(&UiAction::SelectCleanerDrive(
                            drv.clone(),
                        ));
                    }
                }
            }
            UiAction::SetCleanerSubTab(sub) => {
                if self.state.cleaner_subtab != sub {
                    self.state.cancel_safe_preview();
                    self.state.cleaner_subtab = sub;
                    let offset = if sub == CleanerSubTab::Duplicates {
                        self.cleaner_navigation_scene()
                            .reveal_duplicate_entry()
                            .unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    self.state.set_current_scroll(offset);
                    if self.scaled_cleaner_active() {
                        self.restore_scaled_cleaner_focus(&UiAction::SetCleanerSubTab(sub));
                    }
                }
            }
            UiAction::ToggleSmartFinding(id) => {
                let selectable = self.state.inventory.as_ref().is_some_and(|inventory| {
                    inventory
                        .smart_findings
                        .iter()
                        .any(|finding| finding.id == id && finding.offers_manual_quarantine())
                });
                if !self.state.selected_smart_ids.remove(&id) && selectable {
                    self.state.selected_smart_ids.insert(id);
                }
            }
            UiAction::ToggleSmartSelectAll => {
                if let Some(ref inv) = self.state.inventory {
                    let eligible: Vec<_> = inv
                        .smart_findings
                        .iter()
                        .filter(|finding| finding.offers_manual_quarantine())
                        .collect();
                    let all_sel = eligible
                        .iter()
                        .all(|finding| self.state.selected_smart_ids.contains(&finding.id));
                    if all_sel {
                        self.state.selected_smart_ids.clear();
                    } else {
                        self.state.selected_smart_ids = eligible
                            .into_iter()
                            .map(|finding| finding.id.clone())
                            .collect();
                    }
                }
            }
            UiAction::QuarantineSelectedSmart => {
                if !self.state.cleaner_busy && !self.state.selected_smart_ids.is_empty() {
                    let paths: Vec<PathBuf> = self
                        .state
                        .inventory
                        .as_ref()
                        .map(|inv| {
                            inv.smart_findings
                                .iter()
                                .filter(|f| {
                                    f.offers_manual_quarantine()
                                        && self.state.selected_smart_ids.contains(&f.id)
                                })
                                .map(|f| f.path.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                    if !paths.is_empty() {
                        self.state.cleaner_busy = true;
                        let _ = self.cmd_tx.send(WorkerCmd::QuarantinePaths {
                            paths,
                            drive: self.state.cleaner_drive.clone(),
                        });
                    }
                }
            }
            UiAction::DrillTreeNode(frn, name) => {
                if frn > 0 {
                    self.state.tree_stack.push((frn, name));
                    self.state.set_current_scroll(0.0);
                    let cmd = self.state.request_tree_children(frn);
                    if self.cmd_tx.send(cmd).is_err() {
                        self.state.clear_tree_projection();
                    }
                }
            }
            UiAction::TreeGoUp => {
                self.state.tree_stack.pop();
                self.state.set_current_scroll(0.0);
                if let Some(&(parent_frn, _)) = self.state.tree_stack.last() {
                    let cmd = self.state.request_tree_children(parent_frn);
                    if self.cmd_tx.send(cmd).is_err() {
                        self.state.clear_tree_projection();
                    }
                } else {
                    self.state.show_root_tree();
                }
            }
            UiAction::QuarantineTreePath(path) => {
                if !self.state.cleaner_busy {
                    self.state.cleaner_busy = true;
                    let _ = self.cmd_tx.send(WorkerCmd::QuarantinePaths {
                        paths: vec![path],
                        drive: self.state.cleaner_drive.clone(),
                    });
                }
            }
            UiAction::RunAnalyze => {
                if !self.state.cleaner_busy && !self.state.drives.is_empty() {
                    self.keyboard_focus = None;
                    self.state.submit_clean_scan(&self.cmd_tx);
                }
            }
            UiAction::PickDuplicateFiles => {
                self.pick_duplicate_files_with(|host| {
                    #[cfg(test)]
                    if let Some(pick) = host.mock_duplicate_picker {
                        return pick(host);
                    }
                    pick_duplicate_files(host.hwnd)
                });
            }
            UiAction::VerifyDuplicateFiles => {
                if !self.state.cleaner_busy {
                    if let Some(request) = self.state.duplicate_review.begin() {
                        let id = request.id;
                        if self
                            .cmd_tx
                            .send(WorkerCmd::VerifyDuplicates(request))
                            .is_err()
                        {
                            self.state
                                .duplicate_review
                                .finish(id, Err("تعذّر بدء التحقق من التكرار".into()));
                        }
                    }
                }
            }
            UiAction::ToggleSafeItem(idx) => {
                self.state.toggle_safe_item(idx);
                if self.scaled_cleaner_active() {
                    self.restore_scaled_cleaner_focus(&UiAction::ToggleSafeItem(idx));
                }
            }
            page_action @ (UiAction::SafePagePrevious | UiAction::SafePageNext) => {
                let forward = page_action == UiAction::SafePageNext;
                self.state.safe_page = if forward {
                    (self.state.safe_page + 1).min(self.state.safe_page_count() - 1)
                } else {
                    self.state.safe_page.saturating_sub(1)
                };
                self.state.expanded_item_idx = None;
                if self.keyboard_focus.as_ref() == Some(&page_action) {
                    let scene = self.cleaner_navigation_scene();
                    let neighbor = if forward {
                        UiAction::SafePagePrevious
                    } else {
                        UiAction::SafePageNext
                    };
                    if let Some(target) = scene
                        .keyboard_target(&page_action)
                        .or_else(|| scene.keyboard_target(&neighbor))
                    {
                        self.focus_cleaner_target(&scene, &target.action);
                    }
                }
            }
            UiAction::RequestConfirmClean => {
                self.state.begin_safe_preview();
                if self.state.pending_clean.is_some() {
                    let scene = self.cleaner_navigation_scene();
                    self.focus_cleaner_target(&scene, &UiAction::CancelConfirmClean);
                }
            }
            UiAction::CancelConfirmClean => {
                self.state.cancel_safe_preview();
                let scene = self.cleaner_navigation_scene();
                if self.scaled_cleaner_active()
                    && scene
                        .keyboard_target(&UiAction::RequestConfirmClean)
                        .is_none()
                {
                    self.keyboard_focus = None;
                } else {
                    self.focus_cleaner_target(&scene, &UiAction::RequestConfirmClean);
                }
            }
            UiAction::ConfirmClean => {
                if !self.state.cleaner_busy {
                    if let Some(selection) = self.state.pending_clean.take() {
                        if self.state.completed_clean_scan == Some(selection.scan_id)
                            && self
                                .state
                                .cleaner_drive
                                .eq_ignore_ascii_case(&selection.drive)
                        {
                            self.state.cleaner_busy = true;
                            if self.cmd_tx.send(WorkerCmd::DeleteSafe(selection)).is_err() {
                                self.state.cleaner_busy = false;
                                self.state.cleaner_status = Some(StatusBanner {
                                    tone: StatusTone::Error,
                                    text: "تعذّر بدء نقل العناصر المختارة إلى الحجر".into(),
                                });
                            }
                        }
                    }
                }
            }
            UiAction::RunUndo => {
                if !self.state.cleaner_busy && self.state.can_undo {
                    self.state.cleaner_busy = true;
                    let _ = self.cmd_tx.send(WorkerCmd::Undo);
                }
            }
            UiAction::ToggleExpandItem(idx) => {
                self.state.expanded_item_idx = if self.state.expanded_item_idx == Some(idx) {
                    None
                } else {
                    Some(idx)
                };
                if self.scaled_cleaner_active() {
                    self.restore_scaled_cleaner_focus(&UiAction::ToggleExpandItem(idx));
                }
            }
            UiAction::SetAppSubTab(sub) => {
                self.state.app_subtab = sub;
                self.state.pending_move_idx = None;
                self.state.set_current_scroll(0.0);
                if !self.scaled_appmove_active() && !self.state.apps_loaded && !self.state.apps_busy
                {
                    self.state.apps_busy = true;
                    let _ = self.cmd_tx.send(WorkerCmd::DiscoverApps);
                }
            }
            UiAction::SelectAppMoveTarget(drv) => {
                self.state.select_appmove_target(drv);
            }
            UiAction::UninstallApp(idx) => {
                if !self.state.apps_busy {
                    if let Some(app) = self.state.all_apps.get(idx).cloned() {
                        self.state.apps_busy = true;
                        let _ = self.cmd_tx.send(WorkerCmd::UninstallApp(app));
                    }
                }
            }
            UiAction::RepairApp(idx) => {
                if !self.state.apps_busy {
                    if let Some(app) = self.state.all_apps.get(idx).cloned() {
                        self.state.apps_busy = true;
                        let _ = self.cmd_tx.send(WorkerCmd::RepairApp(app));
                    }
                }
            }
            UiAction::MovePersonalFolder(idx) => {
                if !self.state.apps_busy {
                    if let Some(folder) = self.state.personal_folders.get(idx).cloned() {
                        self.state.apps_busy = true;
                        let _ = self.cmd_tx.send(WorkerCmd::MovePersonalFolder {
                            folder,
                            target_drive: self.state.appmove_target_drive.clone(),
                        });
                    }
                }
            }
            UiAction::RefreshApps => {
                if !self.state.apps_busy {
                    self.state.apps_busy = true;
                    self.state.pending_move_idx = None;
                    self.state.appmove_status = None;
                    let _ = self.cmd_tx.send(WorkerCmd::DiscoverApps);
                }
            }
            UiAction::RequestMoveApp(idx) => {
                self.state.pending_move_idx = Some(idx);
                if self.scaled_appmove_active() {
                    let scene = self.prepare_scene_frame().scene;
                    if let Some(scroll) = scene.reveal_appmove_review(idx) {
                        self.state.set_current_scroll(scroll);
                    }
                }
            }
            UiAction::CancelMoveApp => {
                self.state.pending_move_idx = None;
            }
            UiAction::ConfirmMoveApp(idx) => {
                if !self.state.apps_busy {
                    if let Some(app) = self.state.apps.get(idx).cloned() {
                        self.state.pending_move_idx = None;
                        self.state.apps_busy = true;
                        let _ = self.cmd_tx.send(WorkerCmd::MoveApp {
                            source_path: app.install_path,
                            app_name: app.name,
                            target_drive: self.state.appmove_target_drive.clone(),
                        });
                    }
                }
            }
            UiAction::RestoreApp(id) => {
                if !self.state.apps_busy {
                    self.state.apps_busy = true;
                    let _ = self.cmd_tx.send(WorkerCmd::RestoreApp(id));
                }
            }
            UiAction::SetTransferSubTab(sub) => {
                self.state.set_navigation_view(self.state.tab, sub);
                self.state.set_current_scroll(0.0);
                if !self.state.transfer_loaded && !self.state.transfer_busy {
                    self.state.transfer_busy = true;
                    let _ = self.cmd_tx.send(WorkerCmd::LoadTransferHub);
                }
            }
            UiAction::RefreshTransferHub => {
                self.state.request_transfer_hub_refresh(&self.cmd_tx);
            }
            UiAction::ConfirmArchiveTarget(drive) => {
                self.state.confirm_archive_destination(&drive);
            }
            UiAction::CreatePersonalBackup(drive) => {
                self.state
                    .request_archive_operation(&self.cmd_tx, None, &drive);
            }
            UiAction::RestoreBackup(archive_path, drive) => {
                self.state
                    .request_archive_operation(&self.cmd_tx, Some(archive_path), &drive);
            }
            // Stale UI actions cannot arm reception during the protective hold.
            UiAction::StartLanReceive => {}
            UiAction::SelectRescueSourceDrive(drv) => {
                if !self.state.transfer_busy {
                    self.state.rescue_source_drive = drv;
                    self.state.offline_profiles.clear();
                }
            }
            UiAction::ScanOfflineDrive => {
                if !self.state.transfer_busy {
                    self.state.transfer_busy = true;
                    let _ = self.cmd_tx.send(WorkerCmd::ScanOfflineDrive(
                        self.state.rescue_source_drive.clone(),
                    ));
                }
            }
            UiAction::RescueOfflineProfile(idx) => {
                if let Some(entry) = self.state.offline_profiles.get(idx).cloned() {
                    if let Some(target) = self.state.rescue_copy_target(&entry) {
                        self.state.transfer_busy = true;
                        let _ = self.cmd_tx.send(WorkerCmd::RescueOfflineEntry {
                            entry,
                            target_drive: target.into(),
                        });
                    }
                }
            }
            UiAction::ToggleRevealKey(id) => {
                if !self.state.revealed_key_ids.remove(&id) {
                    self.state.revealed_key_ids.insert(id);
                }
            }
            UiAction::ExportProductKeys => {
                if !self.state.transfer_busy && !self.state.product_keys.is_empty() {
                    self.state.transfer_busy = true;
                    let _ = self.cmd_tx.send(WorkerCmd::ExportProductKeys {
                        keys: self.state.product_keys.clone(),
                        target_drive: self.state.appmove_target_drive.clone(),
                    });
                }
            }
            UiAction::SetUndeleteSubTab(sub) => {
                self.state.undelete_subtab = sub;
                self.state.set_current_scroll(0.0);
                if self.scaled_undelete_active() {
                    self.keyboard_focus = None;
                }
                if sub == crate::state::UndeleteSubTab::DiskHealth
                    && !self.scaled_undelete_active()
                    && !self.state.disk_health_loaded
                    && !self.state.undelete_busy()
                {
                    self.queue_undelete(UndeleteActivity::DiskHealth, WorkerCmd::RefreshDiskHealth);
                }
            }
            UiAction::SetUndeleteFilter(f) => self.state.set_undelete_filter(f),
            UiAction::ToggleUndeletePreview(id) => {
                self.state.toggle_undelete_preview(id.clone());
                if self.scaled_undelete_active()
                    && self.state.undelete_preview_id.as_deref() == Some(id.as_str())
                {
                    let scene = self.prepare_scene_frame().scene;
                    if let Some(scroll) = scene.reveal_recovery_preview(&id) {
                        self.state.set_current_scroll(scroll);
                    }
                }
            }
            UiAction::RefreshDiskHealth => {
                if !self.state.undelete_busy() {
                    self.queue_undelete(UndeleteActivity::DiskHealth, WorkerCmd::RefreshDiskHealth);
                }
            }
            UiAction::RunVaultSnapshot => {
                if !self.state.undelete_busy() {
                    self.queue_undelete(
                        UndeleteActivity::VaultSnapshot,
                        WorkerCmd::RunVaultSnapshot,
                    );
                }
            }
            UiAction::RunByteBackup => {
                if !self.state.undelete_busy() {
                    let source_drive = self.state.undelete_source_drive.clone();
                    self.queue_undelete(
                        UndeleteActivity::ByteBackup {
                            source_drive: source_drive.clone(),
                        },
                        WorkerCmd::RunByteBackup {
                            source_drive,
                            target_drive: self.state.appmove_target_drive.clone(),
                        },
                    );
                }
            }
            UiAction::SelectUndeleteSource(drv) => {
                self.state.set_undelete_source_drive(drv.clone());
                let action = UiAction::SelectUndeleteSource(drv);
                if self.scaled_undelete_active() && self.keyboard_focus.as_ref() == Some(&action) {
                    let scene = self.prepare_scene_frame().scene;
                    if scene.keyboard_target(&action).is_some() {
                        self.focus_cleaner_target(&scene, &action);
                    } else {
                        self.keyboard_focus = None;
                    }
                }
            }
            UiAction::PickUndeleteFolder => self.pick_undelete_folder(),
            UiAction::QuickSetUndeleteDestDrive(drv) => {
                self.state
                    .set_undelete_destination(format!(r"{drv}:\FaddaRecovered"));
            }
            UiAction::RunUndeleteQuick => {
                if !self.state.undelete_busy() {
                    let source_drive = self.state.undelete_source_drive.clone();
                    self.queue_undelete(
                        UndeleteActivity::Scan {
                            source_drive: source_drive.clone(),
                        },
                        WorkerCmd::UndeleteQuick(source_drive),
                    );
                }
            }
            UiAction::RunUndeleteDeep => {
                if !self.state.undelete_busy() {
                    let source_drive = self.state.undelete_source_drive.clone();
                    self.queue_undelete(
                        UndeleteActivity::Scan {
                            source_drive: source_drive.clone(),
                        },
                        WorkerCmd::UndeleteDeep(source_drive),
                    );
                }
            }
            UiAction::ToggleUndeleteSelect(id) => self.state.toggle_undelete_entry(id),
            UiAction::ToggleUndeleteSelectAll => self.state.toggle_visible_undelete_entries(),
            UiAction::RunUndeleteRecover => {
                let entries = self.state.undelete_entries_to_recover();
                if !entries.is_empty() {
                    let dest_dir = PathBuf::from(&self.state.undelete_dest_dir);
                    self.queue_undelete(
                        UndeleteActivity::Save {
                            destination: dest_dir.clone(),
                        },
                        WorkerCmd::UndeleteRecover { entries, dest_dir },
                    );
                }
            }
            UiAction::ToggleRefpack => {
                self.state.refpack_enabled = !self.state.refpack_enabled;
                let _ = self.cmd_tx.send(WorkerCmd::UpdateSettings {
                    refpack_enabled: self.state.refpack_enabled,
                    live_query_opt_in: self.state.live_query_opt_in,
                    dark_mode: self.state.theme.is_dark(),
                    quarantine_days: self.state.quarantine_days,
                });
            }
            UiAction::ToggleLiveQuery => {
                self.state.live_query_opt_in = !self.state.live_query_opt_in;
                let _ = self.cmd_tx.send(WorkerCmd::UpdateSettings {
                    refpack_enabled: self.state.refpack_enabled,
                    live_query_opt_in: self.state.live_query_opt_in,
                    dark_mode: self.state.theme.is_dark(),
                    quarantine_days: self.state.quarantine_days,
                });
            }
            UiAction::SetQuarantineDays(days) => {
                self.state.quarantine_days = days;
                let _ = self.cmd_tx.send(WorkerCmd::UpdateSettings {
                    refpack_enabled: self.state.refpack_enabled,
                    live_query_opt_in: self.state.live_query_opt_in,
                    dark_mode: self.state.theme.is_dark(),
                    quarantine_days: self.state.quarantine_days,
                });
            }
        }
        if !was_scaled && self.scaled_scene_active() {
            self.retire_geometry(true, true);
        }
        self.sync_busy_timer();
        self.invalidate();
    }

    fn open_undelete_folder_dialog(&mut self) -> Result<Option<PathBuf>, std::io::ErrorKind> {
        pick_folder_dialog_result(self.hwnd, "اختر مجلد الحفظ (على قرص مختلف)", false).map_err(
            |error| {
                if error.code().0 == 0x80070005u32 as i32 {
                    std::io::ErrorKind::PermissionDenied
                } else {
                    std::io::ErrorKind::Other
                }
            },
        )
    }

    fn pick_undelete_folder(&mut self) {
        let picker = UiAction::PickUndeleteFolder;
        // A queued mouse release must not open a picker removed by a busy or stale view.
        if self
            .cleaner_keyboard_scene()
            .keyboard_target(&picker)
            .is_none()
        {
            return;
        }
        let keyboard_origin = self.keyboard_focus.as_ref() == Some(&picker);
        let source = self.state.undelete_source_drive.clone();
        #[cfg(not(test))]
        let open = Self::open_undelete_folder_dialog;
        #[cfg(test)]
        let open = self
            .mock_undelete_picker
            .unwrap_or(Self::open_undelete_folder_dialog);
        let result = open(self);
        self.state.apply_undelete_picker_result(result);

        // Modal focus loss clears the painted focus. Restore only the same still-current
        // Recovery button; a newer focus owner, another page or source wins.
        if keyboard_origin
            && self.state.undelete_source_drive == source
            && self
                .keyboard_focus
                .as_ref()
                .is_none_or(|current| *current == picker)
        {
            let scene = self.cleaner_keyboard_scene();
            self.focus_cleaner_target(&scene, &picker);
        }
    }

    fn pick_duplicate_files_with(
        &mut self,
        pick: impl FnOnce(&mut Self) -> Result<Option<Vec<PathBuf>>, String>,
    ) {
        if self.state.duplicate_review.pending() {
            return;
        }
        let picker = UiAction::PickDuplicateFiles;
        // Mouse down clears logical focus. Snapshot keyboard origin before the
        // modal dialog receives focus and WM_KILLFOCUS clears it here as well.
        let opened_with_keyboard = self.keyboard_focus.as_ref() == Some(&picker);
        match pick(self) {
            Ok(Some(paths)) => {
                self.state.duplicate_review.select(paths);
                self.state.cleaner_status = None;
            }
            Ok(None) => {}
            Err(text) => {
                self.state.cleaner_status = Some(StatusBanner {
                    tone: StatusTone::Error,
                    text,
                });
            }
        }
        if opened_with_keyboard
            && self
                .keyboard_focus
                .as_ref()
                .is_none_or(|focus| *focus == picker)
        {
            // A fresh scene rejects a different page or a now-disabled picker.
            // Restore logical focus only: no SetFocus and no action dispatch.
            if let Some(scroll) = self
                .cleaner_navigation_scene()
                .reveal_keyboard_target(&picker)
            {
                self.keyboard_focus = Some(picker);
                self.state.set_current_scroll(scroll);
            }
        }
    }

    // Only measured geometry for focus repair after an enlarged Cleaner
    // local state change. This preflight never publishes actionable hits.
    fn cleaner_navigation_scene(&mut self) -> Scene {
        if self.scaled_cleaner_active() {
            self.prepare_scene_frame().scene
        } else {
            self.cleaner_keyboard_scene()
        }
    }
    fn restore_scaled_cleaner_focus(&mut self, action: &UiAction) {
        if self.keyboard_focus.as_ref() != Some(action) {
            return;
        }
        let scene = self.cleaner_navigation_scene();
        if scene.keyboard_target(action).is_some() {
            self.focus_cleaner_target(&scene, action);
        } else {
            self.keyboard_focus = None;
        }
    }

    fn cleaner_keyboard_scene(&self) -> Scene {
        // Rebuild from current state; old hit regions can outlive a page, scan or pending preview.
        build_scene(&self.state, self.width_dip, self.height_dip, None, None)
    }

    /// Geometry-only preflight after an Overview state transition. It
    /// uses actual checked DWrite layouts at enlarged scale; does not
    /// publish hits or authorize an action before paint succeeds.
    fn overview_navigation_scene(&mut self) -> Scene {
        if self.scaled_overview_active() {
            self.prepare_scene_frame().scene
        } else {
            self.cleaner_keyboard_scene()
        }
    }

    fn restore_overview_focus(&mut self, previous: &UiAction) {
        if self.state.tab != ActiveTab::Overview {
            return;
        }
        let scene = self.overview_navigation_scene();
        if let Some(action) = scene.overview_replacement_focus(previous) {
            self.focus_cleaner_target(&scene, &action);
        } else if self.scaled_overview_active() {
            self.keyboard_focus = None;
        }
    }

    fn focus_cleaner_target(&mut self, scene: &Scene, action: &UiAction) {
        let Some(next) = scene.reveal_keyboard_target(action) else {
            return;
        };
        self.keyboard_focus = Some(action.clone());
        let moved = (self.state.current_scroll() - next).abs() > 0.1;
        self.state.set_current_scroll(next);
        if moved {
            self.retire_scaled_scroll();
        }
        self.invalidate();
    }

    fn keyboard_scene_for_input(&self) -> Option<Scene> {
        if self.scaled_scene_active() {
            self.interactive_scene().cloned()
        } else {
            Some(self.cleaner_keyboard_scene())
        }
    }

    fn move_cleaner_keyboard_focus(&mut self, backward: bool) {
        let Some(scene) = self.keyboard_scene_for_input() else {
            return;
        };
        if let Some(target) = scene.next_keyboard_target(self.keyboard_focus.as_ref(), backward) {
            self.focus_cleaner_target(&scene, &target.action);
        }
    }

    fn activate_cleaner_keyboard_focus(&mut self, repeat: bool) {
        if repeat {
            return;
        }
        let Some(focus) = self.keyboard_focus.clone() else {
            return;
        };
        let Some(scene) = self.keyboard_scene_for_input() else {
            return;
        };
        if let Some(action) = scene.keyboard_activation(&focus, repeat) {
            if matches!(self.state.tab, ActiveTab::Undelete | ActiveTab::Transfer) {
                if !crate::layout::first_screen_read_only_key(&self.state, &action) {
                    return;
                }
                if let UiAction::SetTransferSubTab(sub) = action {
                    // The allowlisted archive/receive selectors only change the view.
                    // Bypass the pointer handler's implicit hub load; no Start action.
                    if self.scaled_transfer_active() {
                        self.retire_geometry(true, true);
                    }
                    self.state.set_navigation_view(self.state.tab, sub);
                    self.state.set_current_scroll(0.0);
                    self.keyboard_focus = None;
                    self.invalidate();
                    return;
                }
            }
            self.handle_action(action);
        } else {
            // A manual scroll may have moved the focus off screen. First reveal it;
            // a separate press is required to activate it.
            self.focus_cleaner_target(&scene, &focus);
        }
    }

    /// Independent rail scrolling never changes the active content scroll or
    /// logical keyboard focus. A new frame is required before pointer hits.
    fn set_sidebar_scroll(&mut self, requested: f32) {
        let Some(maximum) = self
            .last_scene
            .as_ref()
            .and_then(|scene| scene.sidebar.as_ref())
            .map(|rail| rail.max_scroll)
        else {
            return;
        };
        if !requested.is_finite() {
            return;
        }
        let next = requested.clamp(0.0, maximum);
        if (next - self.sidebar_scroll).abs() > 0.1 {
            self.sidebar_scroll = next;
            self.retire_scaled_scroll();
            if !self.hwnd.is_invalid() {
                self.invalidate();
            }
        }
    }

    fn scroll_sidebar_by(&mut self, delta: f32) {
        self.set_sidebar_scroll(self.sidebar_scroll + delta);
    }

    fn scroll_by(&mut self, delta_dip: f32) {
        let max_scroll = self
            .last_scene
            .as_ref()
            .map(|s| s.max_scroll)
            .unwrap_or(0.0);
        let next = (self.state.current_scroll() + delta_dip).clamp(0.0, max_scroll);
        if (next - self.state.current_scroll()).abs() > 0.1 {
            self.state.set_current_scroll(next);
            self.retire_scaled_scroll();
            self.invalidate();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SceneVirtualKey {
    MoveFocus,
    Activate,
}

/// Ctrl+number and F5 are handled first by the window and stay unchanged.
fn scene_virtual_key(tab: ActiveTab, key: u16) -> Option<SceneVirtualKey> {
    if !matches!(
        tab,
        ActiveTab::Home
            | ActiveTab::Cleaner
            | ActiveTab::Overview
            | ActiveTab::Undelete
            | ActiveTab::Transfer
    ) {
        return None;
    }
    match key {
        key if key == VK_TAB.0 => Some(SceneVirtualKey::MoveFocus),
        key if key == VK_SPACE.0 || key == VK_RETURN.0 => Some(SceneVirtualKey::Activate),
        _ => None,
    }
}

fn loword_i16(lp: LPARAM) -> i32 {
    ((lp.0 & 0xFFFF) as u16 as i16) as i32
}

fn hiword_i16(lp: LPARAM) -> i32 {
    (((lp.0 >> 16) & 0xFFFF) as u16 as i16) as i32
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowHost;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let host = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            host.on_paint();
            LRESULT(0)
        }
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as u32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
            host.on_resize(w, h);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            let scale = host.dpi.max(96) as f32 / 96.0;
            mmi.ptMinTrackSize = POINT {
                x: (MIN_W_DIP * scale).round() as i32,
                y: (MIN_H_DIP * scale).round() as i32,
            };
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            host.dpi = new_dpi.max(96);
            if host.scaled_scene_active() {
                host.retire_geometry(
                    true,
                    !matches!(
                        host.state.tab,
                        ActiveTab::Home
                            | ActiveTab::Overview
                            | ActiveTab::Cleaner
                            | ActiveTab::Undelete
                    ),
                );
            }
            if let Some(ref rt) = host.render_target {
                rt.SetDpi(host.dpi as f32, host.dpi as f32);
            }
            let suggested = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                HWND::default(),
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            host.invalidate();
            LRESULT(0)
        }
        WM_APP_WORKER_EVENT => {
            host.poll_worker();
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == ANIM_TIMER_ID {
                host.state.anim_tick = host.state.anim_tick.wrapping_add(1);
                host.poll_worker();
                host.invalidate();
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !host.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tme).is_ok() {
                    host.tracking_mouse = true;
                }
            }
            let x = host.px_to_dip(loword_i16(lparam));
            let y = host.px_to_dip(hiword_i16(lparam));

            if host.dragging_scrollbar {
                let bar = host.last_scene.as_ref().and_then(|scene| {
                    if host.dragging_sidebar {
                        scene.sidebar.as_ref()?.scrollbar.clone()
                    } else {
                        scene.scrollbar.clone()
                    }
                });
                if let Some(sb) = bar {
                    let travel = (sb.track.h - sb.thumb.h).max(1.0);
                    let dy = y - host.drag_start_y;
                    let next = (host.drag_start_scroll + (dy / travel) * sb.max_scroll)
                        .clamp(0.0, sb.max_scroll);
                    if host.dragging_sidebar {
                        host.set_sidebar_scroll(next);
                    } else {
                        host.state.set_current_scroll(next);
                        host.retire_scaled_scroll();
                        host.invalidate();
                    }
                }
                return LRESULT(0);
            }

            let next_hover = host
                .interactive_scene()
                .and_then(|s| s.hit_test(x, y).cloned());
            if next_hover != host.hovered {
                host.hovered = next_hover;
                host.invalidate();
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            host.tracking_mouse = false;
            if host.hovered.is_some() {
                host.hovered = None;
                host.invalidate();
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let hit_code = (lparam.0 & 0xFFFF) as u32;
            if hit_code == 1 {
                // HTCLIENT
                let cursor = if host.hovered.is_some() || host.dragging_scrollbar {
                    host.cursor_hand
                } else {
                    host.cursor_arrow
                };
                SetCursor(cursor);
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            let x = host.px_to_dip(loword_i16(lparam));
            let y = host.px_to_dip(hiword_i16(lparam));
            if let Some(sb) = host
                .interactive_scene()
                .and_then(|s| s.sidebar.as_ref()?.scrollbar.clone())
            {
                let hit_bar = Rect::new(sb.track.x - 2.0, sb.track.y, sb.track.w + 4.0, sb.track.h);
                if hit_bar.contains(x, y) {
                    host.dragging_scrollbar = true;
                    host.dragging_sidebar = true;
                    host.drag_start_y = y;
                    host.drag_start_scroll = host.sidebar_scroll;
                    SetCapture(hwnd);
                    return LRESULT(0);
                }
            }
            if host.keyboard_focus.take().is_some() {
                host.invalidate();
            }
            if let Some(ref sb) = host.interactive_scene().and_then(|s| s.scrollbar.clone()) {
                let hit_bar = Rect::new(sb.track.x - 4.0, sb.track.y, sb.track.w + 8.0, sb.track.h);
                if hit_bar.contains(x, y) {
                    host.dragging_scrollbar = true;
                    host.dragging_sidebar = false;
                    host.drag_start_y = y;
                    host.drag_start_scroll = host.state.current_scroll();
                    SetCapture(hwnd);
                    return LRESULT(0);
                }
            }
            host.pressed = host
                .interactive_scene()
                .and_then(|s| s.hit_test(x, y).cloned());
            if host.pressed.is_some() {
                SetCapture(hwnd);
                host.invalidate();
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = host.px_to_dip(loword_i16(lparam));
            let y = host.px_to_dip(hiword_i16(lparam));
            if host.dragging_scrollbar {
                host.dragging_scrollbar = false;
                host.dragging_sidebar = false;
                let _ = ReleaseCapture();
                return LRESULT(0);
            }
            let pressed = host.pressed.take();
            let _ = ReleaseCapture();
            if let Some(act) = pressed {
                let released_on = host
                    .interactive_scene()
                    .and_then(|s| s.hit_test(x, y).cloned());
                if released_on.as_ref() == Some(&act) {
                    host.handle_action(act);
                } else {
                    host.invalidate();
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16 as i16) as f32;
            if host.scaled_scene_active() {
                // WM_MOUSEWHEEL uses signed screen coordinates. This window
                // draws RTL itself (not WS_EX_LAYOUTRTL), so ScreenToClient
                // supplies the client coordinates before the existing DIP conversion.
                let mut point = POINT {
                    x: loword_i16(lparam),
                    y: hiword_i16(lparam),
                };
                if !ScreenToClient(hwnd, &mut point).as_bool() {
                    return LRESULT(0);
                }
                if host
                    .last_scene
                    .as_ref()
                    .and_then(|scene| scene.sidebar.as_ref())
                    .is_some_and(|rail| {
                        rail.viewport
                            .contains(host.px_to_dip(point.x), host.px_to_dip(point.y))
                    })
                {
                    host.scroll_sidebar_by(-delta * 0.45);
                    return LRESULT(0);
                }
            }
            host.scroll_by(-delta * 0.45);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            if ctrl {
                match vk {
                    0x30 => host.handle_action(UiAction::SwitchTab(ActiveTab::Home)),
                    0x31 => host.handle_action(UiAction::SwitchTab(ActiveTab::Cleaner)),
                    0x32 => host.handle_action(UiAction::SwitchTab(ActiveTab::AppMove)),
                    0x33 => host.handle_action(UiAction::SwitchTab(ActiveTab::Transfer)),
                    0x34 => host.handle_action(UiAction::SwitchTab(ActiveTab::Undelete)),
                    0x35 => host.handle_action(UiAction::SwitchTab(ActiveTab::Settings)),
                    0x36 => host.handle_action(UiAction::SwitchTab(ActiveTab::Overview)),
                    _ => {}
                }
            } else if vk == VK_F5.0 {
                match host.state.tab {
                    ActiveTab::Cleaner => host.handle_action(UiAction::RunAnalyze),
                    ActiveTab::AppMove => host.handle_action(UiAction::RefreshApps),
                    ActiveTab::Transfer => host.handle_action(UiAction::RefreshTransferHub),
                    ActiveTab::Undelete => host.handle_action(UiAction::RunUndeleteQuick),
                    ActiveTab::Home | ActiveTab::Settings | ActiveTab::Overview => {}
                }
            } else if let Some(input) = scene_virtual_key(host.state.tab, vk) {
                match input {
                    SceneVirtualKey::MoveFocus => {
                        let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                        host.move_cleaner_keyboard_focus(shift);
                    }
                    SceneVirtualKey::Activate => {
                        let repeat = (lparam.0 & (1 << 30)) != 0;
                        host.activate_cleaner_keyboard_focus(repeat);
                    }
                }
            } else if vk == VK_ESCAPE.0 {
                if host.state.tab == ActiveTab::Overview {
                    if host.state.profile_advisory.busy() {
                        host.handle_action(UiAction::CancelProfileAdvisory);
                    } else {
                        host.handle_action(UiAction::CancelFastOverview);
                    }
                } else if host.state.pending_clean.is_some() {
                    host.handle_action(UiAction::CancelConfirmClean);
                }
                host.state.pending_move_idx = None;
                host.invalidate();
            } else if vk == VK_DOWN.0 {
                host.scroll_by(48.0);
            } else if vk == VK_UP.0 {
                host.scroll_by(-48.0);
            } else if vk == VK_NEXT.0 {
                host.scroll_by(240.0);
            } else if vk == VK_PRIOR.0 {
                host.scroll_by(-240.0);
            }
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            if host.scaled_scene_active() {
                host.retire_geometry(true, true);
            }
            host.keyboard_focus = None;
            host.invalidate();
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DESTROY => {
            host.state.fast_overview.cancel();
            host.state.profile_advisory.cancel();
            if host.timer_running {
                let _ = KillTimer(hwnd, ANIM_TIMER_ID);
                host.timer_running = false;
            }
            host.discard_render_target();
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Launches the pure-Rust native Win32 + Direct2D + DirectWrite desktop window.
pub fn run_native_d2d_window(backend: Box<dyn DesktopGuiBackend>) -> Result<(), String> {
    if let Ok(capture_dir) = std::env::var("FADDA_CAPTURE_DIR") {
        let dir = PathBuf::from(capture_dir.trim());
        if !dir.as_os_str().is_empty() {
            let include_demo = std::env::var("FADDA_CAPTURE_DEMO").is_ok();
            let _ = render_preview_pngs(backend, &dir, include_demo)?;
            let _ = std::fs::write(
                dir.join("capture-complete.txt"),
                "Rendered native Direct2D + DirectWrite PNG captures.",
            );
            return Ok(());
        }
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let com_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let com_init = com_hr.is_ok();

        let res = run_window_loop(backend);

        if com_init {
            CoUninitialize();
        }
        res
    }
}

unsafe fn run_window_loop(mut backend: Box<dyn DesktopGuiBackend>) -> Result<(), String> {
    let storage_root_display = backend.storage_root_display();
    let refpack_enabled = backend.settings().refpack_enabled;
    let live_query_opt_in = backend.settings().live_query_opt_in;
    let is_elevated = is_process_elevated();

    let hmodule =
        GetModuleHandleW(PCWSTR::null()).map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
    let hinstance = HINSTANCE(hmodule.0);

    let cursor_arrow =
        LoadCursorW(HINSTANCE::default(), IDC_ARROW).map_err(|e| format!("LoadCursorW: {e}"))?;
    let cursor_hand =
        LoadCursorW(HINSTANCE::default(), IDC_HAND).map_err(|e| format!("LoadCursorW: {e}"))?;

    let class_name = to_wide("FaddaNativeD2DWindowV2");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: Default::default(),
        hCursor: cursor_arrow,
        hbrBackground: Default::default(),
        lpszMenuName: PCWSTR::null(),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        hIconSm: Default::default(),
    };
    let _ = RegisterClassExW(&wc);

    let title = to_wide("فضّي — منظّف ويندوز الذكي");
    let hwnd = CreateWindowExW(
        WS_EX_APPWINDOW,
        PCWSTR(class_name.as_ptr()),
        PCWSTR(title.as_ptr()),
        WS_OVERLAPPEDWINDOW,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        INITIAL_W_DIP as i32,
        INITIAL_H_DIP as i32,
        HWND::default(),
        HMENU::default(),
        hinstance,
        None,
    )
    .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

    let dpi = GetDpiForWindow(hwnd).max(96);
    let scale = dpi as f32 / 96.0;
    let init_px_w = (INITIAL_W_DIP * scale).round() as i32;
    let init_px_h = (INITIAL_H_DIP * scale).round() as i32;
    let startup = fit_startup_window(init_px_w, init_px_h, startup_monitor_work_area(hwnd));
    let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
    let (x, y) = startup.position.unwrap_or_else(|| {
        flags |= SWP_NOMOVE;
        (0, 0)
    });
    let _ = SetWindowPos(
        hwnd,
        HWND::default(),
        x,
        y,
        startup.width,
        startup.height,
        flags,
    );

    sync_dwm_titlebar(hwnd, false);

    let d2d = D2dResources::new()?;
    let hwnd_raw = hwnd.0 as usize;
    let (cmd_tx, evt_rx) = spawn_desktop_worker(backend, move || {
        let _ = PostMessageW(
            HWND(hwnd_raw as *mut c_void),
            WM_APP_WORKER_EVENT,
            WPARAM(0),
            LPARAM(0),
        );
    });

    let state = AppState::new(
        storage_root_display,
        refpack_enabled,
        live_query_opt_in,
        is_elevated,
    );

    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let width_dip = ((rc.right - rc.left).max(1) as f32) * 96.0 / (dpi as f32);
    let height_dip = ((rc.bottom - rc.top).max(1) as f32) * 96.0 / (dpi as f32);

    let mut host = Box::new(WindowHost {
        hwnd,
        dpi,
        width_dip,
        height_dip,
        state,
        cmd_tx,
        evt_rx,
        d2d,
        render_target: None,
        brush: None,
        last_scene: None,
        text_size: TextSizeState::default(),
        scene_epoch: 0,
        published_epoch: None,
        hovered: None,
        pressed: None,
        keyboard_focus: None,
        #[cfg(test)]
        mock_undelete_picker: None,
        #[cfg(test)]
        mock_duplicate_picker: None,
        tracking_mouse: false,
        dragging_scrollbar: false,
        dragging_sidebar: false,
        sidebar_scroll: 0.0,
        drag_start_y: 0.0,
        drag_start_scroll: 0.0,
        timer_running: false,
        cursor_arrow,
        cursor_hand,
    });

    SetWindowLongPtrW(
        hwnd,
        GWLP_USERDATA,
        (&mut *host as *mut WindowHost) as isize,
    );

    // Kick off non-blocking drive & quarantine detection right after the window is created.
    let _ = host.cmd_tx.send(WorkerCmd::Init);
    host.sync_busy_timer();

    let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
    let _ = UpdateWindow(hwnd);

    let mut msg = MSG::default();
    while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    // Clear GWLP_USERDATA before dropping host
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    Ok(())
}

/// Offscreen WIC + Direct2D + DirectWrite PNG renderer for deterministic visual verification
/// on both headless Windows CI runners and live Windows machines.
pub fn render_preview_pngs(
    mut backend: Box<dyn DesktopGuiBackend>,
    out_dir: &Path,
    include_demo: bool,
) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("create_dir_all failed: {e}"))?;

    unsafe {
        let com_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let com_init = com_hr.is_ok();
        let res = render_preview_pngs_inner(&mut *backend, out_dir, include_demo);
        if com_init {
            CoUninitialize();
        }
        res
    }
}

unsafe fn render_preview_pngs_inner(
    backend: &mut dyn DesktopGuiBackend,
    out_dir: &Path,
    include_demo: bool,
) -> Result<Vec<PathBuf>, String> {
    let mut d2d = D2dResources::new()?;
    let wic: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("CoCreateInstance(WIC) failed: {e}"))?;

    let width = 1080u32;
    let height = 720u32;

    let mut live_state = AppState::new(
        backend.storage_root_display(),
        backend.settings().refpack_enabled,
        backend.settings().live_query_opt_in,
        is_process_elevated(),
    );
    let drives = backend.list_drives();
    live_state.apply_drives(drives, true);
    live_state.can_undo = backend.has_quarantine_items();

    let mut written = Vec::new();

    for tab in ActiveTab::ALL {
        live_state.tab = tab;
        let scene = build_scene(&live_state, width as f32, height as f32, None, None);
        let path = out_dir.join(format!("native-{}.png", tab.slug()));
        render_scene_to_png(&mut d2d, &wic, &scene, width, height, &path)?;
        written.push(path);
    }

    if include_demo {
        let mut demo =
            AppState::demo_preview(backend.storage_root_display(), is_process_elevated());
        for tab in ActiveTab::ALL {
            demo.tab = tab;
            demo.theme = ThemeMode::Light;
            let scene = build_scene(&demo, width as f32, height as f32, None, None);
            let path = out_dir.join(format!("demo-{}-light.png", tab.slug()));
            render_scene_to_png(&mut d2d, &wic, &scene, width, height, &path)?;
            written.push(path);
        }
        demo.tab = ActiveTab::Cleaner;
        demo.theme = ThemeMode::Dark;
        let dark_scene = build_scene(&demo, width as f32, height as f32, None, None);
        let dark_path = out_dir.join("demo-cleaner-dark.png");
        render_scene_to_png(&mut d2d, &wic, &dark_scene, width, height, &dark_path)?;
        written.push(dark_path);

        // The Overview images are synthetic and don't use the backend or the file picker.
        for (filename, scene) in synthetic_overview_scenes() {
            let path = out_dir.join(filename);
            render_scene_to_png(
                &mut d2d,
                &wic,
                &scene,
                OVERVIEW_DEMO_W,
                OVERVIEW_DEMO_H,
                &path,
            )?;
            written.push(path);
        }
    }

    Ok(written)
}

const OVERVIEW_DEMO_W: u32 = 820;
const OVERVIEW_DEMO_H: u32 = 460;

fn synthetic_overview_scenes() -> [(&'static str, Scene); 2] {
    [
        ("demo-overview-offered-small.png", true, ThemeMode::Light),
        ("demo-overview-zero-small.png", false, ThemeMode::Dark),
    ]
    .map(|(filename, offered, theme)| {
        let mut state = AppState::new("عرض تجريبي".into(), false, false, false);
        state.tab = ActiveTab::Overview;
        state.theme = theme;
        state.fast_overview = OverviewState::synthetic_demo();
        state
            .profile_advisory
            .select(PathBuf::from(r"C:\Users\ليلى"));
        let job = state.profile_advisory.begin().expect("synthetic scope");
        let items = if offered {
            vec![ProfileObservation {
                relative: r"appdata\local\mozilla\firefox\profiles\qa.default\cache2".into(),
                rule: ObservationRule::FirefoxCache,
                files: 2,
                logical_bytes: 36_864,
            }]
        } else {
            Vec::new()
        };
        state.profile_advisory.finish(AdvisoryCompletion {
            epoch: job.epoch,
            result: Ok(AdvisoryReport {
                elapsed_ms: 11,
                omitted: if offered { 2 } else { 0 },
                items,
            }),
        });
        let (w, h) = (OVERVIEW_DEMO_W as f32, OVERVIEW_DEMO_H as f32);
        // Scroll to show the selected scope, status and advisory rows in one small screenshot.
        let top = build_scene(&state, w, h, None, None);
        state.set_current_scroll(top.max_scroll);
        (filename, build_scene(&state, w, h, None, None))
    })
}

unsafe fn render_scene_to_bitmap(
    d2d: &mut D2dResources,
    wic: &IWICImagingFactory,
    scene: &Scene,
    width: u32,
    height: u32,
) -> Result<IWICBitmap, String> {
    let bitmap = wic
        .CreateBitmap(
            width,
            height,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapCacheOnDemand,
        )
        .map_err(|e| format!("WIC CreateBitmap failed: {e}"))?;

    let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        usage: D2D1_RENDER_TARGET_USAGE_NONE,
        minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
    };
    let rt = d2d
        .d2d_factory
        .CreateWicBitmapRenderTarget(&bitmap, &rt_props)
        .map_err(|e| format!("CreateWicBitmapRenderTarget failed: {e}"))?;
    rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    let brush = rt
        .CreateSolidColorBrush(&to_d2d_color(Color::WHITE), None)
        .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))?;

    rt.BeginDraw();
    let rendered = d2d.render_scene(&rt, &brush, scene);
    rt.EndDraw(None, None)
        .map_err(|e| format!("Direct2D EndDraw failed: {e}"))?;
    if !rendered {
        return Err("Prepared Transfer layout unavailable".into());
    }
    Ok(bitmap)
}

unsafe fn render_scene_to_png(
    d2d: &mut D2dResources,
    wic: &IWICImagingFactory,
    scene: &Scene,
    width: u32,
    height: u32,
    out_path: &Path,
) -> Result<(), String> {
    let bitmap = render_scene_to_bitmap(d2d, wic, scene, width, height)?;
    let stream = wic
        .CreateStream()
        .map_err(|e| format!("WIC CreateStream failed: {e}"))?;
    let wpath = to_wide(&out_path.to_string_lossy());
    stream
        .InitializeFromFilename(PCWSTR(wpath.as_ptr()), GENERIC_WRITE.0)
        .map_err(|e| format!("WIC InitializeFromFilename failed: {e}"))?;

    let encoder = wic
        .CreateEncoder(&GUID_ContainerFormatPng, core::ptr::null())
        .map_err(|e| format!("WIC CreateEncoder failed: {e}"))?;
    encoder
        .Initialize(&stream, WICBitmapEncoderNoCache)
        .map_err(|e| format!("WIC encoder Initialize failed: {e}"))?;

    let mut frame_opt: Option<IWICBitmapFrameEncode> = None;
    encoder
        .CreateNewFrame(&mut frame_opt, core::ptr::null_mut())
        .map_err(|e| format!("WIC CreateNewFrame failed: {e}"))?;
    let frame = frame_opt.ok_or_else(|| "WIC CreateNewFrame returned None".to_string())?;
    frame
        .Initialize(None)
        .map_err(|e| format!("WIC frame Initialize failed: {e}"))?;
    frame
        .SetSize(width, height)
        .map_err(|e| format!("WIC frame SetSize failed: {e}"))?;
    let mut pixel_fmt = GUID_WICPixelFormat32bppPBGRA;
    frame
        .SetPixelFormat(&mut pixel_fmt)
        .map_err(|e| format!("WIC frame SetPixelFormat failed: {e}"))?;
    frame
        .WriteSource(&bitmap, core::ptr::null())
        .map_err(|e| format!("WIC frame WriteSource failed: {e}"))?;
    frame
        .Commit()
        .map_err(|e| format!("WIC frame Commit failed: {e}"))?;
    encoder
        .Commit()
        .map_err(|e| format!("WIC encoder Commit failed: {e}"))?;
    Ok(())
}

#[path = "text_size_snapshot.rs"]
mod text_size_snapshot;
#[path = "transfer_text_native.rs"]
mod transfer_text_native;

#[cfg(test)]
#[path = "transfer_text_dwrite_qa.rs"]
mod transfer_text_dwrite_qa;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duplicate_review::{DuplicateReview, MatchGroup};
    use crate::state::CleanerSubTab;
    use windows::Win32::Graphics::DirectWrite::{DWRITE_OVERHANG_METRICS, DWRITE_TEXT_METRICS};

    #[test]
    fn folder_dialog_result_distinguishes_user_cancel_from_shell_failure() {
        use windows::core::{Error, HRESULT};
        assert!(folder_dialog_accepted(Ok(())).unwrap());
        let cancelled = Error::from(HRESULT(0x800704C7u32 as i32));
        assert!(!folder_dialog_accepted(Err(cancelled)).unwrap());
        let denied = HRESULT(0x80070005u32 as i32);
        assert_eq!(
            folder_dialog_accepted(Err(Error::from(denied)))
                .unwrap_err()
                .code(),
            denied,
        );
    }

    #[test]
    fn native_scene_key_scope_enables_first_routes_without_claiming_shared_shortcuts() {
        for tab in [
            ActiveTab::Home,
            ActiveTab::Cleaner,
            ActiveTab::Overview,
            ActiveTab::Undelete,
            ActiveTab::Transfer,
        ] {
            assert_eq!(
                scene_virtual_key(tab, VK_TAB.0),
                Some(SceneVirtualKey::MoveFocus)
            );
            for key in [VK_SPACE.0, VK_RETURN.0] {
                assert_eq!(scene_virtual_key(tab, key), Some(SceneVirtualKey::Activate));
            }
            for key in [VK_ESCAPE.0, VK_F5.0, 0x33, 0x34] {
                assert_eq!(scene_virtual_key(tab, key), None);
            }
        }
        for tab in [ActiveTab::AppMove, ActiveTab::Settings] {
            assert_eq!(scene_virtual_key(tab, VK_TAB.0), None);
            assert_eq!(scene_virtual_key(tab, VK_RETURN.0), None);
        }
    }

    fn synthetic_host(
        state: AppState,
        cmd_tx: Sender<WorkerCmd>,
        evt_rx: Receiver<DesktopWorkerMessage>,
    ) -> WindowHost {
        WindowHost {
            hwnd: HWND::default(),
            dpi: 96,
            width_dip: 800.0,
            height_dip: 560.0,
            state,
            cmd_tx,
            evt_rx,
            d2d: D2dResources::new().expect("synthetic native resources"),
            render_target: None,
            brush: None,
            last_scene: None,
            text_size: TextSizeState::default(),
            scene_epoch: 0,
            published_epoch: None,
            hovered: None,
            pressed: None,
            keyboard_focus: None,
            mock_undelete_picker: None,
            mock_duplicate_picker: None,
            tracking_mouse: false,
            dragging_scrollbar: false,
            dragging_sidebar: false,
            sidebar_scroll: 0.0,
            drag_start_y: 0.0,
            drag_start_scroll: 0.0,
            timer_running: false,
            cursor_arrow: HCURSOR::default(),
            cursor_hand: HCURSOR::default(),
        }
    }

    /// Actual headless WindowHost frame path: render into WIC, then publish
    /// only if the same geometry epoch and both draw completion checks pass.
    fn paint_snapshot_headless(
        host: &mut WindowHost,
        wic: &IWICImagingFactory,
        drop_layouts: bool,
        inject_end_draw_failure: bool,
    ) -> bool {
        let epoch = host.scene_epoch;
        let mut frame = host.prepare_scene_frame();
        if drop_layouts {
            frame.runs.clear();
        }
        unsafe {
            let bitmap = wic
                .CreateBitmap(
                    frame.scene.width as u32,
                    frame.scene.height as u32,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapCacheOnDemand,
                )
                .unwrap();
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let rt = host
                .d2d
                .d2d_factory
                .CreateWicBitmapRenderTarget(&bitmap, &props)
                .unwrap();
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = rt
                .CreateSolidColorBrush(&to_d2d_color(Color::WHITE), None)
                .unwrap();
            rt.BeginDraw();
            let rendered = frame.render(&mut host.d2d, &rt, &brush);
            let ended = rt.EndDraw(None, None).is_ok();
            host.publish_scene_frame(
                epoch,
                frame.scene,
                rendered && ended && !inject_end_draw_failure,
            )
        }
    }

    #[test]
    fn injected_text_size_host_scene_publication_and_stale_hit_retirement() {
        use super::text_size_snapshot::{ProbeFailure, ScaleStatus};
        use crate::state::{archive_test_drive, TransferSubTab};
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::BackupRestore;
        state.transfer_loaded = true;
        state.appmove_target_drive = "H".into();
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("H")],
            false,
        );
        state.confirm_archive_destination("H");
        let mut host = synthetic_host(state, cmd_tx, evt_rx);
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let create = UiAction::CreatePersonalBackup("H".into());

        // Unknown observation is the unchanged default, not "observed 100".
        let baseline = build_scene(&host.state, 640.0, 460.0, None, None);
        assert_eq!(host.text_size.status(), ScaleStatus::Unknown(None));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert_eq!(host.last_scene.as_ref().unwrap().cmds, baseline.cmds);
        assert_eq!(
            host.last_scene
                .as_ref()
                .unwrap()
                .hits
                .iter()
                .map(|h| (&h.action, h.rect))
                .collect::<Vec<_>>(),
            baseline
                .hits
                .iter()
                .map(|h| (&h.action, h.rect))
                .collect::<Vec<_>>()
        );

        let scale150 = TextScale::from_percent(150.0).unwrap();
        let scale225 = TextScale::from_percent(225.0).unwrap();
        let scale100 = TextScale::from_percent(100.0).unwrap();
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 1,
            result: Ok(scale150)
        }));
        assert!(host.interactive_scene().is_none());
        assert!(host.keyboard_scene_for_input().is_none());
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let scene150 = host.interactive_scene().unwrap().clone();
        assert!(scene150
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::MeasuredTransferText { .. })));
        assert_eq!(host.keyboard_scene_for_input().unwrap().cmds, scene150.cmds);
        // Scroll to the measured Create button using this same frame's label
        // rectangle. No input scene is usable while the new scroll paints.
        let label = scene150
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::MeasuredTransferText { text, rect, .. } if text == "إنشاء نسخة ملفات" => {
                    Some(*rect)
                }
                _ => None,
            })
            .unwrap();
        let scroll = (label.bottom() + 20.0 - scene150.height).clamp(0.0, scene150.max_scroll);
        host.state.set_current_scroll(scroll);
        host.retire_scaled_scroll();
        assert!(host.interactive_scene().is_none());
        assert!(host.keyboard_scene_for_input().is_none());
        host.handle_action(create.clone()); // stale/unpainted action must not enqueue
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let visible = host
            .interactive_scene()
            .unwrap()
            .hits
            .iter()
            .find(|hit| hit.action == create)
            .expect("measured action now reachable")
            .rect;
        assert_eq!(
            host.interactive_scene()
                .unwrap()
                .hit_test(visible.x + 2.0, visible.y + 2.0),
            Some(&create)
        );
        host.pressed = Some(create.clone());
        host.keyboard_focus = Some(UiAction::SetTransferSubTab(TransferSubTab::BackupRestore));

        // A refresh between preparing and publishing a frame cannot bring its
        // prior action coordinates or pending pointer press back.
        let stale_epoch = host.scene_epoch;
        let stale_frame = host.prepare_scene_frame();
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 2,
            result: Ok(scale225)
        }));
        assert!(host.pressed.is_none() && host.keyboard_focus.is_none());
        assert!(!host.publish_scene_frame(stale_epoch, stale_frame.scene, true));
        assert!(host.interactive_scene().is_none());
        assert!(!host.apply_text_size_receipt(ScaleReceipt {
            sequence: 1,
            result: Ok(scale150)
        }));
        host.state.set_current_scroll(0.0);
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host.interactive_scene().unwrap().content_height > scene150.content_height);

        // Both missing prepared layout and an injected failed EndDraw leave
        // no pointer/keyboard frame, despite successful construction.
        assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
        assert!(host.interactive_scene().is_none() && host.keyboard_scene_for_input().is_none());
        host.handle_action(create.clone());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(!paint_snapshot_headless(&mut host, &wic, false, true));
        assert!(host.last_scene.is_none());

        // Provider failure keeps the last measured scale but visibly disables
        // its safety actions. Failure is stale, not fake 100%.
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 3,
            result: Err(ProbeFailure::Read)
        }));
        assert_eq!(
            host.text_size.status(),
            ScaleStatus::Stale(scale225, ProbeFailure::Read)
        );
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let stale = host.interactive_scene().unwrap();
        assert!(stale
            .hits
            .iter()
            .all(|h| !is_transfer_safety_action(&h.action)));
        assert!(stale.cmds.iter().any(
            |cmd| matches!(cmd, DrawCmd::MeasuredTransferText { text, .. }
            if text == "حجم النص لسه مش متأكدين منه. العملية غير متاحة مؤقتًا.")
        ));
        host.handle_action(create);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 4,
            result: Ok(scale100)
        }));
        host.state.set_current_scroll(0.0);
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert_eq!(host.last_scene.as_ref().unwrap().cmds, baseline.cmds);
        assert_eq!(
            host.last_scene
                .as_ref()
                .unwrap()
                .hits
                .iter()
                .map(|h| (&h.action, h.rect))
                .collect::<Vec<_>>(),
            baseline
                .hits
                .iter()
                .map(|h| (&h.action, h.rect))
                .collect::<Vec<_>>()
        );
        println!("TEXT_SIZE_HOST_PUBLICATION_AND_EPOCH_PASS");
    }

    #[test]
    fn measured_restore_requires_current_frame_and_never_gains_keyboard_write() {
        use super::text_size_snapshot::ProbeFailure;
        use crate::state::{archive_test_drive, TransferSubTab};
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::BackupRestore;
        state.transfer_loaded = true;
        state.appmove_target_drive = "H".into();
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("H")],
            false,
        );
        let archive = PathBuf::from(r"G:\Fixture\backups\نسخة عربية صناعية.faddabak");
        state.backups.push(fadda_mover::BackupArchiveSummary {
            archive_path: archive.clone(),
            label: "نسخة صناعية".into(),
            created_unix: 1,
            entry_count: 2,
            archive_bytes: 1234,
        });
        state.confirm_archive_destination("H");
        let restore = UiAction::RestoreBackup(archive, "H".into());
        let mut host = synthetic_host(state, cmd_tx, evt_rx);
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let scale150 = TextScale::from_percent(150.0).unwrap();
        let scale225 = TextScale::from_percent(225.0).unwrap();
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 1,
            result: Ok(scale150)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let initial = host.interactive_scene().unwrap();
        let label = initial
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::MeasuredTransferText { text, rect, .. } if text == "استعادة النسخة" => {
                    Some(*rect)
                }
                _ => None,
            })
            .unwrap();
        let scroll = (label.bottom() + 20.0 - initial.height).clamp(0.0, initial.max_scroll);
        host.state.set_current_scroll(scroll);
        host.retire_scaled_scroll();
        host.handle_action(restore.clone()); // invalidated frame: must not enqueue
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let visible = host
            .interactive_scene()
            .unwrap()
            .hits
            .iter()
            .find(|h| h.action == restore)
            .expect("measured reviewed restore hit")
            .rect;
        assert_eq!(
            host.interactive_scene()
                .unwrap()
                .hit_test(visible.x + 2.0, visible.y + 2.0),
            Some(&restore)
        );
        let keyboard = host.keyboard_scene_for_input().unwrap();
        assert!(keyboard.keyboard_target(&restore).is_none());
        assert!(keyboard.keyboard_activation(&restore, false).is_none());
        host.keyboard_focus = Some(restore.clone()); // synthetic invalid focus cannot grant write
        host.activate_cleaner_keyboard_focus(false);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        host.pressed = Some(restore.clone());
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 2,
            result: Ok(scale225)
        }));
        assert!(host.pressed.is_none() && host.keyboard_focus.is_none());
        assert!(host.interactive_scene().is_none() && host.keyboard_scene_for_input().is_none());
        host.handle_action(restore.clone());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
        assert!(host.interactive_scene().is_none());
        host.handle_action(restore.clone());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 3,
            result: Err(ProbeFailure::Read)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host
            .interactive_scene()
            .unwrap()
            .hits
            .iter()
            .all(|h| !is_transfer_safety_action(&h.action)));
        host.handle_action(restore);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        println!("MEASURED_RESTORE_STALE_KEYBOARD_AND_FRAME_PASS");
    }

    #[test]
    fn enlarged_informational_transfer_routes_keep_secret_and_receiver_actions_held() {
        use super::text_size_snapshot::ProbeFailure;
        use crate::state::TransferSubTab;
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::ProductKeys;
        state.transfer_loaded = true;
        state.apply_event(WorkerEvent::ProductKeysLoaded(vec![
            fadda_mover::DiscoveredProductKey {
                id: "synthetic".into(),
                product_name: "Synthetic product".into(),
                source_ar: "مصدر صناعي".into(),
                key_value: "SYNTHETIC_FULL_SECRET".into(),
                masked_key: "SYNTHETIC_MASKED_SENTINEL".into(),
            },
        ]));
        state.revealed_key_ids.insert("synthetic".into());
        let mut host = synthetic_host(state, cmd_tx, evt_rx);
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 1,
            result: Ok(TextScale::from_percent(225.0).unwrap())
        }));
        assert!(host.scaled_transfer_active());
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let scene = host.interactive_scene().unwrap();
        assert!(scene.cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("قيم المفاتيح مخفية"))));
        assert!(scene.cmds.iter().all(|cmd| match cmd {
            DrawCmd::Text { text, .. } | DrawCmd::MeasuredTransferText { text, .. } =>
                !text.contains("SYNTHETIC_FULL_SECRET")
                    && !text.contains("SYNTHETIC_MASKED_SENTINEL"),
            _ => true,
        }));
        assert!(scene.hits.iter().all(|hit| !matches!(
            hit.action,
            UiAction::ExportProductKeys | UiAction::ToggleRevealKey(_)
        )));
        host.handle_action(UiAction::ExportProductKeys);
        host.handle_action(UiAction::ToggleRevealKey("synthetic".into()));
        assert!(host.state.revealed_key_ids.contains("synthetic"));
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        // Same existing navigation action, not a Start Receive action.
        host.handle_action(UiAction::SetTransferSubTab(TransferSubTab::LanTransfer));
        assert!(host.interactive_scene().is_none());
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host
            .interactive_scene()
            .unwrap()
            .cmds
            .iter()
            .any(|cmd| matches!(cmd,DrawCmd::MeasuredTransferText{text,..}
            if text==crate::state::LAN_RECEIVE_PAUSED_AR)));
        assert!(host
            .interactive_scene()
            .unwrap()
            .hits
            .iter()
            .all(|h| h.action != UiAction::StartLanReceive));
        host.handle_action(UiAction::StartLanReceive);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
        assert!(host.interactive_scene().is_none() && host.keyboard_scene_for_input().is_none());
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 2,
            result: Err(ProbeFailure::Read)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let stale = host.interactive_scene().unwrap();
        assert!(stale
            .hits
            .iter()
            .all(|hit| stale.content_viewport.intersect(hit.rect).is_none()));
        println!("TRANSFER_INFORMATIONAL_HOLD_AND_STALE_FRAME_PASS");
    }

    #[test]
    fn enlarged_smart_local_selection_and_tree_snapshot_never_dispatch_worker_or_quarantine() {
        use super::text_size_snapshot::ProbeFailure;
        use super::transfer_text_dwrite_qa::{
            synthetic_smart_review_state, synthetic_tree_review_state,
        };
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};
        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = synthetic_smart_review_state();
        state.selected_smart_ids.clear();
        let eligible = state
            .inventory
            .as_ref()
            .unwrap()
            .smart_findings
            .iter()
            .filter(|f| f.offers_manual_quarantine())
            .map(|f| f.id.clone())
            .collect::<std::collections::HashSet<_>>();
        let mut host = synthetic_host(state, cmd_tx, evt_rx);
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let scale = TextScale::from_percent(225.0).unwrap();
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 1,
            result: Ok(scale)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(
            host.state.selected_smart_ids.is_empty(),
            "classifier selected flags are not consent"
        );
        let choose = UiAction::ToggleSmartFinding("installer".into());
        let scene = host.interactive_scene().unwrap();
        assert!(scene.keyboard_target(&choose).is_none());
        let label = scene
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::MeasuredTransferText {
                    text, rect, style, ..
                } if text.starts_with("اختيار synthetic-installer للمراجعة")
                    && style.align == TextAlign::Center =>
                {
                    Some(*rect)
                }
                _ => None,
            })
            .unwrap();
        let scroll = (scene.scroll_offset + label.bottom() + 20.0 - scene.height)
            .clamp(0.0, scene.max_scroll);
        host.state.set_current_scroll(scroll);
        host.retire_scaled_scroll();
        assert!(host.interactive_scene().is_none());
        host.handle_action(choose.clone());
        assert!(host.state.selected_smart_ids.is_empty());
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host
            .interactive_scene()
            .unwrap()
            .hits
            .iter()
            .any(|h| h.action == choose));
        host.handle_action(choose.clone());
        assert_eq!(
            host.state.selected_smart_ids,
            ["installer".to_owned()]
                .into_iter()
                .collect::<std::collections::HashSet<_>>()
        );
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        host.handle_action(UiAction::ToggleSmartFinding("duplicate".into()));
        host.handle_action(UiAction::ToggleSmartFinding("observation".into()));
        host.handle_action(UiAction::QuarantineSelectedSmart);
        assert_eq!(host.state.selected_smart_ids.len(), 1);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        let scene = host.interactive_scene().unwrap();
        let all = scene
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::MeasuredTransferText { text, rect, .. }
                    if text == "اختيار كل المرشحات للمراجعة" =>
                {
                    Some(*rect)
                }
                _ => None,
            })
            .unwrap();
        let scroll =
            (scene.scroll_offset + all.bottom() + 20.0 - scene.height).clamp(0.0, scene.max_scroll);
        host.state.set_current_scroll(scroll);
        host.retire_scaled_scroll();
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host
            .interactive_scene()
            .unwrap()
            .hits
            .iter()
            .any(|h| h.action == UiAction::ToggleSmartSelectAll));
        host.handle_action(UiAction::ToggleSmartSelectAll);
        assert_eq!(host.state.selected_smart_ids, eligible);
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
        host.handle_action(UiAction::ToggleSmartSelectAll);
        assert_eq!(host.state.selected_smart_ids, eligible);
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 2,
            result: Err(ProbeFailure::Read)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host.interactive_scene().unwrap().hits.is_empty());
        host.handle_action(UiAction::ToggleSmartSelectAll);
        host.handle_action(UiAction::QuarantineSelectedSmart);
        host.handle_action(UiAction::RunAnalyze);
        assert_eq!(host.state.selected_smart_ids, eligible);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        // Tree snapshot has existing original FRN/name/path state, but
        // enlarged read-only review intentionally offers no worker-backed
        // drill/back or quarantine authority, by pointer or direct dispatch.
        host.state = synthetic_tree_review_state();
        let original_stack = host.state.tree_stack.clone();
        let original_nodes = host.state.tree_nodes.clone();
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 3,
            result: Ok(scale)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let node = original_nodes[0].clone();
        for action in [
            UiAction::DrillTreeNode(node.frn, node.name.clone()),
            UiAction::TreeGoUp,
            UiAction::QuarantineTreePath(node.full_path.clone()),
            UiAction::RunAnalyze,
            UiAction::RunUndo,
            UiAction::ConfirmClean,
        ] {
            host.handle_action(action);
        }
        assert_eq!(host.state.tree_stack, original_stack);
        assert_eq!(host.state.tree_nodes, original_nodes);
        assert!(!host.state.tree_loading && !host.state.cleaner_busy);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 4,
            result: Ok(TextScale::from_percent(100.0).unwrap())
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let baseline = build_scene(&host.state, 640.0, 460.0, None, None);
        assert_eq!(host.last_scene.as_ref().unwrap().cmds, baseline.cmds);
        println!("ENLARGED_SMART_TREE_SELECTION_READONLY_NO_WORKER_PASS");
    }

    #[test]
    fn enlarged_duplicate_host_explicit_picker_and_verify_bind_current_request_without_worker() {
        use super::text_size_snapshot::ProbeFailure;
        use super::transfer_text_dwrite_qa::{
            synthetic_duplicate_paths, synthetic_duplicate_result, synthetic_duplicate_state,
        };
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};
        use UiAction::*;
        // Fake the modal return only. The actual host guard and action
        // dispatch run; the real shell picker/worker are never called.
        fn inert_picker(host: &mut WindowHost) -> Result<Option<Vec<PathBuf>>, String> {
            assert_eq!(host.keyboard_focus, Some(PickDuplicateFiles));
            host.keyboard_focus = None; // simulated WM_KILLFOCUS
            let paths = if host.state.duplicate_review.paths().is_empty() {
                synthetic_duplicate_paths()
            } else {
                [r"E:\Synthetic\جديد\a.bin", r"E:\Synthetic\جديد\b.bin"]
                    .into_iter()
                    .map(PathBuf::from)
                    .collect()
            };
            Ok(Some(paths))
        }
        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        for (percent, width, height) in [(150.0, 820.0, 560.0), (225.0, 640.0, 460.0)] {
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let (evt_tx, evt_rx) = mpsc::channel();
            let mut host = synthetic_host(synthetic_duplicate_state(), cmd_tx, evt_rx);
            host.mock_duplicate_picker = Some(inert_picker);
            host.width_dip = width;
            host.height_dip = height;
            let scale = TextScale::from_percent(percent).unwrap();
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 1,
                result: Ok(scale)
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host
                .interactive_scene()
                .unwrap()
                .keyboard_target(&VerifyDuplicateFiles)
                .is_none());
            let scene = host.interactive_scene().unwrap().clone();
            host.focus_cleaner_target(&scene, &PickDuplicateFiles);
            host.retire_scaled_scroll();
            assert!(host.interactive_scene().is_none());
            // Stale geometry never calls the injected modal.
            host.handle_action(PickDuplicateFiles);
            assert!(host.state.duplicate_review.paths().is_empty());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.activate_cleaner_keyboard_focus(true);
            assert!(host.state.duplicate_review.paths().is_empty());
            host.activate_cleaner_keyboard_focus(false);
            assert_eq!(
                host.state.duplicate_review.paths(),
                synthetic_duplicate_paths()
            );
            assert_eq!(host.keyboard_focus, Some(PickDuplicateFiles));
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let scene = host.interactive_scene().unwrap().clone();
            // Measured original Tab/Shift+Tab adjacency after re-pick.
            assert_eq!(
                scene
                    .next_keyboard_target(Some(&PickDuplicateFiles), false)
                    .map(|t| t.action.clone()),
                Some(VerifyDuplicateFiles)
            );
            assert_eq!(
                scene
                    .next_keyboard_target(Some(&VerifyDuplicateFiles), true)
                    .map(|t| t.action.clone()),
                Some(PickDuplicateFiles)
            );
            host.focus_cleaner_target(&scene, &VerifyDuplicateFiles);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert_eq!(
                host.interactive_scene()
                    .unwrap()
                    .keyboard_activation(&VerifyDuplicateFiles, false),
                Some(VerifyDuplicateFiles)
            );
            host.activate_cleaner_keyboard_focus(false);
            let request = match cmd_rx.try_recv().unwrap() {
                WorkerCmd::VerifyDuplicates(req) => req,
                _ => panic!("unexpected command"),
            };
            assert_eq!(request.paths, synthetic_duplicate_paths());
            assert!(host.state.duplicate_review.pending());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            for action in [
                PickDuplicateFiles,
                VerifyDuplicateFiles,
                RunAnalyze,
                ConfirmClean,
                RunUndo,
                QuarantineSelectedSmart,
            ] {
                host.handle_action(action);
            }
            assert!(host.state.duplicate_review.outcome().is_none());
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            evt_tx
                .send(DesktopWorkerMessage {
                    event: WorkerEvent::DuplicatesVerified {
                        id: request.id.wrapping_add(1),
                        result: Ok(synthetic_duplicate_result()),
                    },
                    archive_written_prefix: None,
                })
                .unwrap();
            host.poll_worker();
            assert!(
                host.state.duplicate_review.pending()
                    && host.state.duplicate_review.outcome().is_none()
            );
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host
                .interactive_scene()
                .unwrap()
                .keyboard_target(&PickDuplicateFiles)
                .is_none());
            evt_tx
                .send(DesktopWorkerMessage {
                    event: WorkerEvent::DuplicatesVerified {
                        id: request.id,
                        result: Ok(synthetic_duplicate_result()),
                    },
                    archive_written_prefix: None,
                })
                .unwrap();
            host.poll_worker();
            assert!(!host.state.duplicate_review.pending());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.interactive_scene().unwrap().cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("1234567 B"))));
            let scene = host.interactive_scene().unwrap().clone();
            host.focus_cleaner_target(&scene, &PickDuplicateFiles);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
            host.handle_action(PickDuplicateFiles);
            assert_eq!(host.state.duplicate_review.paths(), request.paths);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(!paint_snapshot_headless(&mut host, &wic, false, true));
            host.handle_action(PickDuplicateFiles);
            assert_eq!(host.state.duplicate_review.paths(), request.paths);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let scene = host.interactive_scene().unwrap().clone();
            host.focus_cleaner_target(&scene, &PickDuplicateFiles);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.activate_cleaner_keyboard_focus(false);
            let new_paths = host.state.duplicate_review.paths().to_vec();
            assert_eq!(new_paths.len(), 2);
            assert_ne!(new_paths, request.paths);
            assert!(host.state.duplicate_review.outcome().is_none());
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            evt_tx
                .send(DesktopWorkerMessage {
                    event: WorkerEvent::DuplicatesVerified {
                        id: request.id,
                        result: Ok(synthetic_duplicate_result()),
                    },
                    archive_written_prefix: None,
                })
                .unwrap();
            host.poll_worker();
            assert!(host.state.duplicate_review.outcome().is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(!host.interactive_scene().unwrap().cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("1234567 B"))));
            let scene = host.interactive_scene().unwrap().clone();
            host.focus_cleaner_target(&scene, &VerifyDuplicateFiles);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
            host.handle_action(VerifyDuplicateFiles);
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 2,
                result: Err(ProbeFailure::Read)
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.handle_action(PickDuplicateFiles);
            host.handle_action(VerifyDuplicateFiles);
            assert_eq!(host.state.duplicate_review.paths(), new_paths);
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 3,
                result: Ok(scale)
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let scene = host.interactive_scene().unwrap().clone();
            host.focus_cleaner_target(&scene, &VerifyDuplicateFiles);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.activate_cleaner_keyboard_focus(false);
            let next = match cmd_rx.try_recv().unwrap() {
                WorkerCmd::VerifyDuplicates(req) => req,
                _ => panic!("unexpected command"),
            };
            assert_ne!(next.id, request.id);
            assert_eq!(next.paths, new_paths);
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            let max_baseline = host.cleaner_keyboard_scene().max_scroll;
            assert!(host.state.current_scroll() > max_baseline);
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 4,
                result: Ok(TextScale::from_percent(100.0).unwrap())
            }));
            assert_eq!(host.state.current_scroll(), max_baseline);
            assert!(host.interactive_scene().is_none());
            let baseline = build_scene(&host.state, width, height, None, None);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let rendered = host.last_scene.as_ref().unwrap();
            assert_eq!(rendered.cmds, baseline.cmds);
            assert_eq!(rendered.hits.len(), baseline.hits.len());
            for (actual, expected) in rendered.hits.iter().zip(&baseline.hits) {
                assert_eq!(actual.action, expected.action);
                assert_eq!(actual.rect, expected.rect);
            }
        }
        println!("ENLARGED_DUPLICATE_EXPLICIT_PICK_VERIFY_REQUEST_LIFECYCLE_SYNTHETIC_PASS");
    }

    #[test]
    fn enlarged_recovery_host_current_projection_local_actions_and_inert_replies_only() {
        use super::text_size_snapshot::ProbeFailure;
        use super::transfer_text_dwrite_qa::synthetic_recovery_state;
        use crate::state::{UndeleteCategoryFilter, UndeleteSubTab};
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};
        use UiAction::*;
        // All actions below use actual measured scene guards and inert
        // channels. There is no worker, OS folder dialog or raw volume.
        fn reveal_pointer(
            host: &mut WindowHost,
            wic: &IWICImagingFactory,
            label: &str,
            action: &UiAction,
        ) {
            let scene = host.interactive_scene().unwrap();
            let rect = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::MeasuredTransferText { text, rect, .. } if text == label => {
                        Some(*rect)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing measured label {label}"));
            let scroll = (scene.scroll_offset + rect.y - 26.0).clamp(0.0, scene.max_scroll);
            host.state.set_current_scroll(scroll);
            host.retire_scaled_scroll();
            assert!(paint_snapshot_headless(host, wic, false, false));
            assert!(
                host.interactive_scene()
                    .unwrap()
                    .hits
                    .iter()
                    .any(|hit| &hit.action == action),
                "unrevealed {action:?}"
            );
        }
        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        for (percent, width, height) in [(150.0, 820.0, 560.0), (225.0, 640.0, 460.0)] {
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let (evt_tx, evt_rx) = mpsc::channel();
            let mut state = synthetic_recovery_state(false);
            let current = state.undelete_report.clone().unwrap();
            state.undelete_activity = Some(UndeleteActivity::Scan {
                source_drive: "C".into(),
            });
            let mut host = synthetic_host(state, cmd_tx, evt_rx);
            host.width_dip = width;
            host.height_dip = height;
            let scale = TextScale::from_percent(percent).unwrap();
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 1,
                result: Ok(scale)
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host
                .interactive_scene()
                .unwrap()
                .keyboard_target(&SelectUndeleteSource("C".into()))
                .is_none());
            assert!(!host.interactive_scene().unwrap().cmds.iter().any(
                |cmd| matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("321 B"))
            ));
            let mut foreign = current.clone();
            foreign.drive_letter = "D".into();
            evt_tx
                .send(DesktopWorkerMessage {
                    event: WorkerEvent::UndeleteScanned(Ok(foreign)),
                    archive_written_prefix: None,
                })
                .unwrap();
            host.poll_worker();
            assert!(!host.state.undelete_busy() && host.state.undelete_report.is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.interactive_scene().unwrap().cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("نتيجة الفحص مش للقرص المختار"))));
            // Model an already queued baseline operation; do not submit it.
            host.state.note_undelete_enqueue(
                UndeleteActivity::Scan {
                    source_drive: "C".into(),
                },
                true,
            );
            host.retire_geometry(true, false);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            evt_tx
                .send(DesktopWorkerMessage {
                    event: WorkerEvent::UndeleteScanned(Ok(current.clone())),
                    archive_written_prefix: None,
                })
                .unwrap();
            host.poll_worker();
            assert!(host.state.scoped_undelete_report().is_some() && !host.state.undelete_busy());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let choose = ToggleUndeleteSelect("resident".into());
            let preview = ToggleUndeletePreview("resident".into());
            reveal_pointer(
                &mut host,
                &wic,
                "اختار المرشّح للمراجعة: ليلى-مريم.pdf",
                &choose,
            );
            host.retire_scaled_scroll();
            host.handle_action(choose.clone());
            assert!(host.state.selected_undelete_ids.is_empty());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.handle_action(choose.clone());
            assert_eq!(host.state.selected_undelete_ids.len(), 1);
            assert!(host.state.selected_undelete_ids.contains("resident"));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            reveal_pointer(
                &mut host,
                &wic,
                "معاينة دليل الفحص: ليلى-مريم.pdf",
                &preview,
            );
            host.handle_action(preview.clone());
            assert_eq!(host.state.undelete_preview_id.as_deref(), Some("resident"));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let scene = host.interactive_scene().unwrap();
            assert!(scene
                .reveal_recovery_preview("resident")
                .is_some_and(|target| (target - scene.scroll_offset).abs() < 0.5));
            assert!(scene.cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,rect,..}if text=="معاينة دليل الفحص (من النتيجة فقط)"&&rect.y>=scene.content_viewport.y&&rect.bottom()<=scene.content_viewport.bottom())));
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            let filter = SetUndeleteFilter(UndeleteCategoryFilter::Images);
            reveal_pointer(&mut host, &wic, "صور", &filter);
            host.handle_action(filter);
            assert_eq!(host.state.undelete_filter, UndeleteCategoryFilter::Images);
            assert!(
                host.state.selected_undelete_ids.is_empty()
                    && host.state.undelete_preview_id.is_none()
            );
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.handle_action(choose.clone()); // hidden current projection cannot be selected
            assert!(host.state.selected_undelete_ids.is_empty());
            reveal_pointer(
                &mut host,
                &wic,
                "حدد المعروض للمراجعة",
                &ToggleUndeleteSelectAll,
            );
            host.handle_action(ToggleUndeleteSelectAll);
            assert_eq!(
                host.state.selected_undelete_ids,
                ["uncertain".to_owned()]
                    .into_iter()
                    .collect::<std::collections::HashSet<_>>()
            );
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            for action in [
                RunUndeleteQuick,
                RunUndeleteDeep,
                RunUndeleteRecover,
                QuickSetUndeleteDestDrive("E".into()),
                RefreshDiskHealth,
                RunVaultSnapshot,
                RunByteBackup,
            ] {
                host.handle_action(action);
            }
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(host.state.undelete_dest_dir.starts_with("D:"));
            assert!(!host.state.undelete_busy());
            let source = SelectUndeleteSource("D".into());
            let scene = host.interactive_scene().unwrap().clone();
            assert_eq!(
                scene
                    .next_keyboard_target(Some(&SelectUndeleteSource("C".into())), false)
                    .map(|t| t.action.clone()),
                Some(source.clone())
            );
            host.focus_cleaner_target(&scene, &source);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let content_scroll = host.state.current_scroll();
            host.scroll_sidebar_by(65.0);
            assert_eq!(host.state.current_scroll(), content_scroll);
            assert_eq!(host.keyboard_focus, Some(source.clone()));
            host.handle_action(source.clone());
            assert_eq!(host.state.undelete_source_drive, "C");
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.activate_cleaner_keyboard_focus(true);
            assert_eq!(host.state.undelete_source_drive, "C");
            host.activate_cleaner_keyboard_focus(false);
            assert_eq!(host.state.undelete_source_drive, "D");
            assert!(
                host.state.undelete_report.is_none()
                    && host.state.selected_undelete_ids.is_empty()
                    && host.state.undelete_preview_id.is_none()
            );
            assert_eq!(host.keyboard_focus, Some(source));
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let health = SetUndeleteSubTab(UndeleteSubTab::DiskHealth);
            reveal_pointer(&mut host, &wic, "صحة الأقراص (S.M.A.R.T.)", &health);
            host.handle_action(health);
            assert_eq!(host.state.undelete_subtab, UndeleteSubTab::DiskHealth);
            assert!(!host.state.undelete_busy());
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let scene = host.interactive_scene().unwrap().clone();
            let recovery = SetUndeleteSubTab(UndeleteSubTab::Recovery);
            assert!(scene.keyboard_target(&recovery).is_some());
            host.focus_cleaner_target(&scene, &recovery);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.activate_cleaner_keyboard_focus(false);
            assert_eq!(host.state.undelete_subtab, UndeleteSubTab::Recovery);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let scene = host.interactive_scene().unwrap().clone();
            let source_c = SelectUndeleteSource("C".into());
            host.focus_cleaner_target(&scene, &source_c);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
            host.handle_action(source_c.clone());
            assert_eq!(host.state.undelete_source_drive, "D");
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(!paint_snapshot_headless(&mut host, &wic, false, true));
            host.handle_action(source_c.clone());
            assert_eq!(host.state.undelete_source_drive, "D");
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 2,
                result: Err(ProbeFailure::Read)
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.interactive_scene().unwrap().hits.is_empty());
            host.handle_action(source_c);
            assert_eq!(host.state.undelete_source_drive, "D");
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 3,
                result: Ok(scale)
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let max = host.interactive_scene().unwrap().max_scroll;
            host.state.set_current_scroll(max);
            host.retire_scaled_scroll();
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let baseline_limit = host.cleaner_keyboard_scene().max_scroll;
            assert!(host.state.current_scroll() > baseline_limit);
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 4,
                result: Ok(TextScale::from_percent(100.0).unwrap())
            }));
            assert_eq!(host.state.current_scroll(), baseline_limit);
            assert!(host.interactive_scene().is_none());
            let baseline = build_scene(&host.state, width, height, None, None);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let rendered = host.last_scene.as_ref().unwrap();
            assert_eq!(rendered.cmds, baseline.cmds);
            assert_eq!(rendered.hits.len(), baseline.hits.len());
            for (actual, expected) in rendered.hits.iter().zip(&baseline.hits) {
                assert_eq!(actual.action, expected.action);
                assert_eq!(actual.rect, expected.rect);
            }
        }
        println!("ENLARGED_RECOVERY_READONLY_CURRENT_PROJECTION_NO_WORKER_PASS");
    }

    #[test]
    fn enlarged_appmove_host_exact_index_target_preview_never_acquires_move_authority() {
        use super::text_size_snapshot::ProbeFailure;
        use super::transfer_text_dwrite_qa::synthetic_appmove_state;
        use crate::state::AppSubTab;
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};
        use UiAction::*;
        fn reveal_pointer(
            host: &mut WindowHost,
            wic: &IWICImagingFactory,
            label: &str,
            action: &UiAction,
        ) {
            let scene = host.interactive_scene().unwrap();
            let rect = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::MeasuredTransferText { text, rect, .. } if text == label => {
                        Some(*rect)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing measured label {label}"));
            host.state.set_current_scroll(
                (scene.scroll_offset + rect.y - 26.0).clamp(0.0, scene.max_scroll),
            );
            host.retire_scaled_scroll();
            assert!(paint_snapshot_headless(host, wic, false, false));
            assert!(
                host.interactive_scene()
                    .unwrap()
                    .hits
                    .iter()
                    .any(|h| &h.action == action),
                "unrevealed {action:?}"
            );
        }
        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        for (percent, width, height) in [(150.0, 820.0, 560.0), (225.0, 640.0, 460.0)] {
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let (evt_tx, evt_rx) = mpsc::channel();
            let mut state = synthetic_appmove_state();
            // A pre-existing baseline confirmation does not become a
            // measured local review when scale first enlarges.
            state.pending_move_idx = Some(0);
            let mut host = synthetic_host(state, cmd_tx, evt_rx);
            host.width_dip = width;
            host.height_dip = height;
            let scale = TextScale::from_percent(percent).unwrap();
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 1,
                result: Ok(scale)
            }));
            assert!(host.state.pending_move_idx.is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let review = RequestMoveApp(1);
            reveal_pointer(&mut host, &wic, "راجع النقل: Studio Pro", &review);
            assert!(host
                .interactive_scene()
                .unwrap()
                .appmove_review_matches(&host.state, 1));
            // Synthetic direct replacement without epoch change tests the
            // identity binding itself in addition to normal retirement.
            host.state.apps.swap(0, 1);
            host.handle_action(review.clone());
            assert!(host.state.pending_move_idx.is_none());
            host.state.apps.swap(0, 1);
            host.retire_scaled_scroll();
            host.handle_action(review.clone());
            assert!(host.state.pending_move_idx.is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.handle_action(review.clone());
            assert_eq!(host.state.pending_move_idx, Some(1));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let scene = host.interactive_scene().unwrap();
            assert!(scene
                .reveal_appmove_review(1)
                .is_some_and(|target| (target - scene.scroll_offset).abs() < 0.5));
            assert!(scene.cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text==r"G:\FaddaApps\Studio Pro")));
            assert!(!scene.cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text==r"G:\FaddaApps\Studio")));
            for action in [
                ConfirmMoveApp(1),
                RestoreApp("moved".into()),
                MovePersonalFolder(0),
                UninstallApp(0),
                RepairApp(0),
                RefreshApps,
            ] {
                host.handle_action(action);
            }
            assert_eq!(host.state.pending_move_idx, Some(1));
            assert!(!host.state.apps_busy);
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            // Real UI reply application retires index/target review; no worker
            // was ever started, all data and channel messages are synthetic.
            let mut replacement = host.state.apps.clone();
            replacement.swap(0, 1);
            evt_tx
                .send(DesktopWorkerMessage {
                    event: WorkerEvent::AppsDiscovered {
                        movable_apps: replacement.clone(),
                        all_apps: replacement.clone(),
                        personal_folders: host.state.personal_folders.clone(),
                    },
                    archive_written_prefix: None,
                })
                .unwrap();
            host.poll_worker();
            assert!(host.state.pending_move_idx.is_none() && host.interactive_scene().is_none());
            host.handle_action(review.clone());
            assert!(host.state.pending_move_idx.is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let new_review = RequestMoveApp(0);
            reveal_pointer(&mut host, &wic, "راجع النقل: Studio Pro", &new_review);
            host.handle_action(new_review.clone());
            assert_eq!(host.state.pending_move_idx, Some(0));
            assert_eq!(host.state.apps[0].id, "studio-pro");
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            // Destination changes retire preview, never authorizes non-G.
            let target = SelectAppMoveTarget("D".into());
            reveal_pointer(&mut host, &wic, "D:", &target);
            host.handle_action(target);
            assert_eq!(host.state.appmove_target_drive, "D");
            assert!(host.state.pending_move_idx.is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(!host
                .interactive_scene()
                .unwrap()
                .hits
                .iter()
                .any(|hit| matches!(hit.action, RequestMoveApp(_) | ConfirmMoveApp(_))));
            host.handle_action(new_review.clone());
            assert!(host.state.pending_move_idx.is_none());
            let target_g = SelectAppMoveTarget("G".into());
            reveal_pointer(&mut host, &wic, "G:", &target_g);
            host.handle_action(target_g);
            assert_eq!(host.state.appmove_target_drive, "G");
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            reveal_pointer(&mut host, &wic, "راجع النقل: Studio Pro", &new_review);
            let scroll = host.state.current_scroll();
            host.scroll_sidebar_by(60.0);
            assert_eq!(host.state.current_scroll(), scroll);
            host.handle_action(new_review.clone());
            assert!(host.state.pending_move_idx.is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
            host.handle_action(new_review.clone());
            assert!(host.state.pending_move_idx.is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(!paint_snapshot_headless(&mut host, &wic, false, true));
            host.handle_action(new_review.clone());
            assert!(host.state.pending_move_idx.is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 2,
                result: Err(ProbeFailure::Read)
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.interactive_scene().unwrap().hits.is_empty());
            host.handle_action(new_review.clone());
            assert!(host.state.pending_move_idx.is_none());
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 3,
                result: Ok(scale)
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            reveal_pointer(&mut host, &wic, "راجع النقل: Studio Pro", &new_review);
            host.handle_action(new_review.clone());
            assert_eq!(host.state.pending_move_idx, Some(0));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            // Cancel is local even on a retired frame; never a worker cancel.
            host.retire_scaled_scroll();
            host.handle_action(CancelMoveApp);
            assert!(host.state.pending_move_idx.is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let usage = SetAppSubTab(AppSubTab::UnusedAndManage);
            reveal_pointer(&mut host, &wic, "استخدام البرامج", &usage);
            host.handle_action(usage);
            assert_eq!(host.state.app_subtab, AppSubTab::UnusedAndManage);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.handle_action(UninstallApp(0));
            host.handle_action(RepairApp(0));
            let folders = SetAppSubTab(AppSubTab::PersonalFolders);
            reveal_pointer(&mut host, &wic, "مجلداتك", &folders);
            host.handle_action(folders);
            assert_eq!(host.state.app_subtab, AppSubTab::PersonalFolders);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.handle_action(MovePersonalFolder(0));
            // Existing sidebar navigation must no longer auto-discover in
            // the enlarged held route when inventory has not arrived.
            host.handle_action(SwitchTab(ActiveTab::Home));
            assert_eq!(host.state.tab, ActiveTab::Home);
            host.state.apps_loaded = false;
            host.state.apps_busy = false;
            host.handle_action(SwitchTab(ActiveTab::AppMove));
            assert_eq!(host.state.tab, ActiveTab::AppMove);
            assert!(!host.state.apps_busy);
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let move_tab = SetAppSubTab(AppSubTab::Move);
            reveal_pointer(&mut host, &wic, "نقل البرامج", &move_tab);
            host.handle_action(move_tab);
            assert_eq!(host.state.app_subtab, AppSubTab::Move);
            assert!(!host.state.apps_busy && !host.state.apps_loaded);
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            // Deliver a prior already-requested discovery result inertly.
            evt_tx
                .send(DesktopWorkerMessage {
                    event: WorkerEvent::AppsDiscovered {
                        movable_apps: replacement.clone(),
                        all_apps: replacement.clone(),
                        personal_folders: host.state.personal_folders.clone(),
                    },
                    archive_written_prefix: None,
                })
                .unwrap();
            host.poll_worker();
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            reveal_pointer(&mut host, &wic, "راجع النقل: Studio Pro", &new_review);
            host.handle_action(new_review.clone());
            assert_eq!(host.state.pending_move_idx, Some(0));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let max = host.interactive_scene().unwrap().max_scroll;
            host.state.set_current_scroll(max);
            host.retire_scaled_scroll();
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 4,
                result: Ok(TextScale::from_percent(100.0).unwrap())
            }));
            assert!(host.state.pending_move_idx.is_none() && host.interactive_scene().is_none());
            let baseline = build_scene(&host.state, width, height, None, None);
            assert!(host.state.current_scroll() <= baseline.max_scroll);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let rendered = host.last_scene.as_ref().unwrap();
            assert_eq!(rendered.cmds, baseline.cmds);
            assert_eq!(rendered.hits.len(), baseline.hits.len());
            for (actual, expected) in rendered.hits.iter().zip(&baseline.hits) {
                assert_eq!(actual.action, expected.action);
                assert_eq!(actual.rect, expected.rect);
            }
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        }
        println!("ENLARGED_APPMOVE_LOCAL_REVIEW_EXACT_IDENTITY_NO_WORKER_PASS");
    }

    #[test]
    fn enlarged_readout_host_settings_protection_and_health_navigation_never_dispatch_work() {
        use super::text_size_snapshot::ProbeFailure;
        use super::transfer_text_dwrite_qa::{
            synthetic_disk_health_readout, synthetic_settings_readout,
        };
        use crate::state::UndeleteSubTab;
        use crate::transfer_text_flow::TextScale;
        use fadda_undelete::ByteBackupOutcome;
        use std::sync::mpsc::{self, TryRecvError};
        use UiAction::*;
        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        for (percent, width, height) in [(150.0, 820.0, 560.0), (225.0, 640.0, 460.0)] {
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let (evt_tx, evt_rx) = mpsc::channel();
            let mut state = synthetic_settings_readout();
            state.undelete_subtab = UndeleteSubTab::Protection;
            let original = (
                state.theme,
                state.refpack_enabled,
                state.live_query_opt_in,
                state.quarantine_days,
                state.storage_root_display.clone(),
            );
            let mut host = synthetic_host(state, cmd_tx, evt_rx);
            host.width_dip = width;
            host.height_dip = height;
            let scale = TextScale::from_percent(percent).unwrap();
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 1,
                result: Ok(scale)
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host
                .interactive_scene()
                .unwrap()
                .next_keyboard_target(None, false)
                .is_none());
            assert!(!host
                .interactive_scene()
                .unwrap()
                .hits
                .iter()
                .any(|h| matches!(
                    h.action,
                    ToggleTheme
                        | ToggleRefpack
                        | ToggleLiveQuery
                        | SetQuarantineDays(_)
                        | ElevateAdmin
                )));
            for action in [
                ToggleTheme,
                ToggleRefpack,
                ToggleLiveQuery,
                SetQuarantineDays(60),
                RunVaultSnapshot,
                RunByteBackup,
                RefreshDiskHealth,
            ] {
                host.handle_action(action);
            }
            assert_eq!(
                (
                    host.state.theme,
                    host.state.refpack_enabled,
                    host.state.live_query_opt_in,
                    host.state.quarantine_days,
                    host.state.storage_root_display.clone()
                ),
                original
            );
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            let max = host.interactive_scene().unwrap().max_scroll;
            host.state.set_current_scroll(max);
            host.retire_scaled_scroll();
            host.handle_action(ToggleRefpack);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
            host.handle_action(SetQuarantineDays(60));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(!paint_snapshot_headless(&mut host, &wic, false, true));
            host.handle_action(ToggleLiveQuery);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 2,
                result: Err(ProbeFailure::Read)
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.interactive_scene().unwrap().hits.is_empty());
            host.handle_action(ToggleTheme);
            assert_eq!(
                (
                    host.state.theme,
                    host.state.refpack_enabled,
                    host.state.live_query_opt_in,
                    host.state.quarantine_days,
                    host.state.storage_root_display.clone()
                ),
                original
            );
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 3,
                result: Ok(scale)
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            // Navigation only; the existing raw commands remain held.
            host.handle_action(SwitchTab(ActiveTab::Undelete));
            assert_eq!(host.state.undelete_subtab, UndeleteSubTab::Protection);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            for action in [
                ToggleTheme,
                RunVaultSnapshot,
                RunByteBackup,
                RefreshDiskHealth,
                RunUndeleteQuick,
                RunUndeleteDeep,
                RunUndeleteRecover,
            ] {
                host.handle_action(action);
            }
            assert!(!host.state.undelete_busy());
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            // Inert completion of a modeled previous baseline request, not
            // an actual image operation and not a queued worker command.
            host.state.note_undelete_enqueue(
                UndeleteActivity::ByteBackup {
                    source_drive: "D".into(),
                },
                true,
            );
            host.retire_geometry(true, true);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.interactive_scene().unwrap().cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("حرف الوجهة المرسَل مع الطلب غير محفوظ هنا"))));
            evt_tx
                .send(DesktopWorkerMessage {
                    event: WorkerEvent::ByteBackupDone(Ok(ByteBackupOutcome {
                        output_path: PathBuf::from(r"G:\Synthetic\old-image.img"),
                        bytes_imaged: 123,
                        sha256: "synthetic".into(),
                        message_ar: "synthetic".into(),
                    })),
                    archive_written_prefix: None,
                })
                .unwrap();
            host.poll_worker();
            assert!(host.interactive_scene().is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.interactive_scene().unwrap().cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("صورة خام جزئية من وحدة D: (123 بايت)"))));
            let recovery = SetUndeleteSubTab(UndeleteSubTab::Recovery);
            let scene = host.interactive_scene().unwrap().clone();
            assert_eq!(
                scene
                    .next_keyboard_target(None, false)
                    .map(|t| t.action.clone()),
                Some(recovery.clone())
            );
            assert_eq!(
                scene
                    .next_keyboard_target(None, true)
                    .map(|t| t.action.clone()),
                Some(recovery.clone())
            );
            host.focus_cleaner_target(&scene, &recovery);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host
                .interactive_scene()
                .unwrap()
                .keyboard_focus_overlay(&recovery, host.state.theme)
                .is_some());
            let content_scroll = host.state.current_scroll();
            host.scroll_sidebar_by(65.0);
            assert_eq!(host.state.current_scroll(), content_scroll);
            assert_eq!(host.keyboard_focus, Some(recovery.clone()));
            host.activate_cleaner_keyboard_focus(false);
            assert_eq!(host.state.undelete_subtab, UndeleteSubTab::Protection);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.activate_cleaner_keyboard_focus(true);
            assert_eq!(host.state.undelete_subtab, UndeleteSubTab::Protection);
            host.activate_cleaner_keyboard_focus(false);
            assert_eq!(host.state.undelete_subtab, UndeleteSubTab::Recovery);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            let health = SetUndeleteSubTab(UndeleteSubTab::DiskHealth);
            let scene = host.interactive_scene().unwrap();
            let rect = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::MeasuredTransferText { text, rect, .. }
                        if text == "صحة الأقراص (S.M.A.R.T.)" =>
                    {
                        Some(*rect)
                    }
                    _ => None,
                })
                .unwrap();
            let offset = (scene.scroll_offset + rect.y - 24.0).clamp(0.0, scene.max_scroll);
            host.state.set_current_scroll(offset);
            host.retire_scaled_scroll();
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.handle_action(health);
            assert_eq!(host.state.undelete_subtab, UndeleteSubTab::DiskHealth);
            assert!(!host.state.undelete_busy() && !host.state.disk_health_loaded);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            evt_tx
                .send(DesktopWorkerMessage {
                    event: WorkerEvent::DiskHealthLoaded(
                        synthetic_disk_health_readout().disk_health,
                    ),
                    archive_written_prefix: None,
                })
                .unwrap();
            host.poll_worker();
            assert!(host.interactive_scene().is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.state.disk_health_loaded && host.state.disk_health.len() == 3);
            assert!(host.interactive_scene().unwrap().cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("ظهر تحذير S.M.A.R.T. في 1 من 2 قراءة متاحة"))));
            host.handle_action(RefreshDiskHealth);
            host.handle_action(ToggleTheme);
            assert!(!host.state.undelete_busy());
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            host.handle_action(SwitchTab(ActiveTab::Settings));
            assert_eq!(host.state.tab, ActiveTab::Settings);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let max = host.interactive_scene().unwrap().max_scroll;
            host.state.set_current_scroll(max);
            host.retire_scaled_scroll();
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 4,
                result: Ok(TextScale::from_percent(100.0).unwrap())
            }));
            assert!(host.interactive_scene().is_none());
            let baseline = build_scene(&host.state, width, height, None, None);
            assert!(host.state.current_scroll() <= baseline.max_scroll);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let rendered = host.last_scene.as_ref().unwrap();
            assert_eq!(rendered.cmds, baseline.cmds);
            assert_eq!(rendered.hits.len(), baseline.hits.len());
            for (actual, expected) in rendered.hits.iter().zip(&baseline.hits) {
                assert_eq!(actual.action, expected.action);
                assert_eq!(actual.rect, expected.rect);
            }
            assert_eq!(
                (
                    host.state.theme,
                    host.state.refpack_enabled,
                    host.state.live_query_opt_in,
                    host.state.quarantine_days,
                    host.state.storage_root_display.clone()
                ),
                original
            );
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        }
        println!("ENLARGED_READOUT_SETTINGS_PROTECTION_HEALTH_NO_WORKER_PASS");
    }

    fn synthetic_safe_cleaner_host_state(count: usize) -> AppState {
        use crate::state::archive_test_drive;
        use fadda_core::{AnalyzedItem, VerdictTier};
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Safe;
        state.apply_drives(vec![archive_test_drive("C")], true);
        if count > 0 {
            state.analyzed_items = (0..count)
                .map(|i| AnalyzedItem {
                    path: PathBuf::from(format!(r"C:\Synthetic\Cache\entry-{i}")),
                    size_bytes: 10 + i as u64,
                    file_count: 1,
                    tier: VerdictTier::Safe,
                    rule_id: Some("synthetic".into()),
                    owner_app: Some("Synthetic".into()),
                    reason_ar: "مثال مراجعة عنصر كاش صناعي".into(),
                    reason_en: "synthetic".into(),
                    ai: None,
                    netref: Default::default(),
                    selected: true,
                })
                .collect();
            state.summary = Some(crate::UiSummary::from_items(
                &state.analyzed_items,
                4,
                false,
                None,
                None,
                Some("تغطية جزئية صناعية".into()),
            ));
            state.completed_clean_scan = Some(11);
            state.can_undo = true;
        }
        state
    }

    #[test]
    fn enlarged_cleaner_host_safe_selection_crosses_pages_into_frozen_review_without_cleanup() {
        use super::text_size_snapshot::ProbeFailure;
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};
        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut host = synthetic_host(synthetic_safe_cleaner_host_state(42), cmd_tx, evt_rx);
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 1,
            result: Ok(TextScale::from_percent(225.0).unwrap())
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host.scaled_cleaner_active());
        let first = UiAction::ToggleSafeItem(0);
        let second = UiAction::ToggleSafeItem(41);
        let page_next = UiAction::SafePageNext;
        let review = UiAction::RequestConfirmClean;
        let scene = host.interactive_scene().unwrap().clone();
        assert!(scene.keyboard_target(&second).is_none());
        host.focus_cleaner_target(&scene, &first);
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert_eq!(
            host.interactive_scene()
                .unwrap()
                .keyboard_activation(&first, false),
            Some(first.clone())
        );
        let content_scroll = host.state.current_scroll();
        host.scroll_sidebar_by(52.0);
        assert_eq!(host.state.current_scroll(), content_scroll);
        assert_eq!(host.keyboard_focus.as_ref(), Some(&first));
        assert!(host.interactive_scene().is_none());
        host.handle_action(first.clone());
        assert!(host.state.selected_safe_paths.is_empty());
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        host.activate_cleaner_keyboard_focus(true);
        assert!(host.state.selected_safe_paths.is_empty());
        host.activate_cleaner_keyboard_focus(false);
        assert_eq!(host.state.selected_safe_paths.len(), 1);
        assert!(host
            .state
            .selected_safe_paths
            .contains(&host.state.analyzed_items[0].path));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        // Direct off-page index never acquires authority.
        host.handle_action(second.clone());
        assert_eq!(host.state.selected_safe_paths.len(), 1);
        let scene = host.interactive_scene().unwrap().clone();
        host.focus_cleaner_target(&scene, &page_next);
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        host.activate_cleaner_keyboard_focus(false);
        assert_eq!(host.state.safe_page, 1);
        assert_eq!(host.keyboard_focus, Some(UiAction::SafePagePrevious));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let scene = host.interactive_scene().unwrap().clone();
        assert!(scene.keyboard_target(&first).is_none());
        host.focus_cleaner_target(&scene, &second);
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        host.activate_cleaner_keyboard_focus(false);
        assert_eq!(host.state.selected_safe_paths.len(), 2);
        assert!(host
            .state
            .selected_safe_paths
            .contains(&host.state.analyzed_items[41].path));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let scene = host.interactive_scene().unwrap().clone();
        host.focus_cleaner_target(&scene, &review);
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert_eq!(
            host.interactive_scene()
                .unwrap()
                .keyboard_activation(&review, false),
            Some(review.clone())
        );
        host.activate_cleaner_keyboard_focus(false);
        let snapshot = host
            .state
            .pending_clean
            .clone()
            .expect("frozen explicit review");
        assert_eq!(snapshot.scan_id, 11);
        assert_eq!(snapshot.drive, "C");
        assert_eq!(
            snapshot.paths,
            [
                PathBuf::from(r"C:\Synthetic\Cache\entry-0"),
                PathBuf::from(r"C:\Synthetic\Cache\entry-41")
            ]
        );
        assert_eq!(snapshot.estimated_bytes, 61);
        assert_eq!(host.keyboard_focus, Some(UiAction::CancelConfirmClean));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host
            .interactive_scene()
            .unwrap()
            .keyboard_target(&UiAction::ConfirmClean)
            .is_none());
        assert_eq!(
            host.state
                .safe_page_rows()
                .map(|(i, _)| i)
                .collect::<Vec<_>>(),
            [0, 41]
        );
        for action in [
            UiAction::ConfirmClean,
            UiAction::RunUndo,
            UiAction::QuarantineSelectedSmart,
            UiAction::QuarantineTreePath(PathBuf::from(r"C:\Synthetic")),
            UiAction::PickDuplicateFiles,
            UiAction::VerifyDuplicateFiles,
        ] {
            host.handle_action(action);
        }
        assert_eq!(host.state.pending_clean, Some(snapshot.clone()));
        assert!(!host.state.cleaner_busy);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 2,
            result: Err(ProbeFailure::Read)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host.interactive_scene().unwrap().hits.is_empty());
        host.handle_action(UiAction::ConfirmClean);
        assert_eq!(host.state.pending_clean, Some(snapshot.clone()));
        // Existing Escape cancellation path remains usable when text size
        // becomes uncertain; cannot issue a cleanup or alter selections.
        host.handle_action(UiAction::CancelConfirmClean);
        assert!(host.state.pending_clean.is_none());
        assert_eq!(host.state.selected_safe_paths.len(), 2);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 3,
            result: Ok(TextScale::from_percent(100.0).unwrap())
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let baseline = build_scene(&host.state, 640.0, 460.0, None, None);
        assert_eq!(host.last_scene.as_ref().unwrap().cmds, baseline.cmds);
        assert!(host.last_scene.as_ref().unwrap().sidebar.is_none());
        println!("ENLARGED_CLEANER_EXACT_CROSS_PAGE_SAFE_PREVIEW_NO_MUTATION_PASS");
    }

    #[test]
    fn enlarged_cleaner_stale_or_failed_frame_refuses_actions_and_explicit_scan_is_inert() {
        use super::text_size_snapshot::ProbeFailure;
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};
        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut host = synthetic_host(synthetic_safe_cleaner_host_state(0), cmd_tx, evt_rx);
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let scale = TextScale::from_percent(150.0).unwrap();
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 1,
            result: Ok(scale)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let old_epoch = host.scene_epoch;
        let old = host.prepare_scene_frame();
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 2,
            result: Err(ProbeFailure::Read)
        }));
        assert!(!host.publish_scene_frame(old_epoch, old.scene, true));
        for action in [
            UiAction::RunAnalyze,
            UiAction::RefreshDrives,
            UiAction::ConfirmClean,
            UiAction::RunUndo,
        ] {
            host.handle_action(action);
        }
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host.interactive_scene().unwrap().hits.is_empty());
        host.handle_action(UiAction::RunAnalyze);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 3,
            result: Ok(scale)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
        host.handle_action(UiAction::RunAnalyze);
        host.handle_action(UiAction::ConfirmClean);
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(!paint_snapshot_headless(&mut host, &wic, false, true));
        host.handle_action(UiAction::RunAnalyze);
        assert!(!host.state.cleaner_busy);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        // Existing explicit F5 path may send exactly one inert read-only
        // scan command when its scoped measured target is established.
        // No worker exists, no native volume read or cleanup occurs.
        assert!(host
            .interactive_scene()
            .unwrap()
            .keyboard_target(&UiAction::RunAnalyze)
            .is_some());
        host.handle_action(UiAction::RunAnalyze);
        assert!(matches!(cmd_rx.try_recv(),Ok(WorkerCmd::Analyze{drive, ..}) if drive=="C"));
        assert!(host.state.cleaner_busy);
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let scene = host.interactive_scene().unwrap();
        assert!(scene.cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text=="في انتظار نتيجة فحص القرص C:")));
        assert!(scene.keyboard_target(&UiAction::RunAnalyze).is_none());
        assert!(scene.hits.iter().all(|h| !matches!(
            h.action,
            UiAction::ConfirmClean | UiAction::RunUndo | UiAction::QuarantineSelectedSmart
        )));
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        println!("ENLARGED_CLEANER_STALE_FAILED_DRAW_AND_EXPLICIT_INERT_SCAN_PASS");
    }

    #[test]
    fn enlarged_overview_host_navigation_focus_scroll_and_synthetic_completion_remain_read_only() {
        use crate::batch_scan::ScanEpoch;
        use crate::fast_overview::{OverviewEnd, OverviewEvent, OverviewUpdate};
        use crate::profile_advisory::{
            AdvisoryCompletion, AdvisoryReport, ObservationRule, ProfileObservation,
        };
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};
        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        for percent in [150.0, 225.0] {
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let (evt_tx, evt_rx) = mpsc::channel();
            let mut state = AppState::new("synthetic".into(), false, false, false);
            state.tab = ActiveTab::Overview;
            let mut host = synthetic_host(state, cmd_tx, evt_rx);
            host.width_dip = 640.0;
            host.height_dip = 460.0;
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 1,
                result: Ok(TextScale::from_percent(percent).unwrap())
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host.scaled_overview_active());
            // Scroll/focus/Tab/Shift+Tab alone has no authority to start
            // either independent read-only worker, nor open a real picker.
            host.move_cleaner_keyboard_focus(true);
            assert_eq!(host.keyboard_focus, Some(UiAction::PickAdvisoryProfile));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let content_scroll = host.state.current_scroll();
            host.scroll_sidebar_by(60.0);
            assert_eq!(host.state.current_scroll(), content_scroll);
            assert_eq!(host.keyboard_focus, Some(UiAction::PickAdvisoryProfile));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            host.move_cleaner_keyboard_focus(false);
            assert_eq!(host.keyboard_focus, Some(UiAction::RunFastOverview));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(!host.state.fast_overview.busy() && !host.state.profile_advisory.busy());
            host.activate_cleaner_keyboard_focus(true);
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            // Exactly one explicit navigation-equivalent activation creates
            // an inert command in this synthetic receiver. No worker exists.
            host.activate_cleaner_keyboard_focus(false);
            assert!(matches!(
                cmd_rx.try_recv(),
                Ok(WorkerCmd::RunFastOverview(_))
            ));
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(host.state.fast_overview.busy());
            assert_eq!(host.keyboard_focus, Some(UiAction::CancelFastOverview));
            assert!(host.interactive_scene().is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert_eq!(
                host.interactive_scene()
                    .unwrap()
                    .keyboard_activation(&UiAction::CancelFastOverview, false),
                Some(UiAction::CancelFastOverview)
            );
            host.handle_action(UiAction::CancelFastOverview);
            assert!(host.state.fast_overview.cancelling());
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            evt_tx
                .send(DesktopWorkerMessage {
                    event: WorkerEvent::FastOverview(OverviewEvent {
                        epoch: ScanEpoch(1),
                        update: OverviewUpdate::End(OverviewEnd::Cancelled),
                    }),
                    archive_written_prefix: None,
                })
                .unwrap();
            host.poll_worker();
            assert!(!host.state.fast_overview.busy());
            assert_eq!(host.keyboard_focus, Some(UiAction::RunFastOverview));
            assert!(host.interactive_scene().is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert_eq!(
                host.interactive_scene()
                    .unwrap()
                    .keyboard_activation(&UiAction::RunFastOverview, false),
                Some(UiAction::RunFastOverview)
            );

            // Synthetic reviewed path selection, not a dialog or actual
            // filesystem observation. Start only via checked explicit focus.
            assert!(host
                .state
                .profile_advisory
                .select(PathBuf::from(r"X:\Users\حساب صناعي")));
            host.retire_geometry(true, false);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let scene = host.interactive_scene().unwrap().clone();
            host.focus_cleaner_target(&scene, &UiAction::RunProfileAdvisory);
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert_eq!(
                host.interactive_scene()
                    .unwrap()
                    .keyboard_activation(&UiAction::RunProfileAdvisory, false),
                Some(UiAction::RunProfileAdvisory)
            );
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            host.activate_cleaner_keyboard_focus(false);
            let job = match cmd_rx.try_recv().unwrap() {
                WorkerCmd::RunProfileAdvisory(job) => job,
                _ => panic!("wrong explicit read-only command"),
            };
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            assert_eq!(host.keyboard_focus, Some(UiAction::CancelProfileAdvisory));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let pending = host.interactive_scene().unwrap();
            assert!(pending.follows_advisory_status());
            let report = AdvisoryReport {
                elapsed_ms: 11,
                omitted: 3,
                items: vec![
                    ProfileObservation {
                        relative: r"appdata\local\temp\مجلّد صناعي".into(),
                        rule: ObservationRule::UserTemp,
                        files: 2,
                        logical_bytes: 36_864,
                    },
                    ProfileObservation {
                        relative: r"appdata\local\mozilla\firefox\profiles\fixture.default\cache2"
                            .into(),
                        rule: ObservationRule::FirefoxCache,
                        files: 1,
                        logical_bytes: 4096,
                    },
                ],
            };
            evt_tx
                .send(DesktopWorkerMessage {
                    event: WorkerEvent::ProfileAdvisory(AdvisoryCompletion {
                        epoch: job.epoch,
                        result: Ok(report),
                    }),
                    archive_written_prefix: None,
                })
                .unwrap();
            host.poll_worker();
            assert_eq!(host.keyboard_focus, Some(UiAction::RunProfileAdvisory));
            assert!(host.interactive_scene().is_none());
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            let done = host.interactive_scene().unwrap();
            assert!(done.follows_advisory_status());
            assert!(done.cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,rect,..}
                if text.contains("المساحة المخصّصة على القرص غير مقاسة")&&done.content_viewport.intersect(*rect)==Some(*rect))));
            assert!(!done.hits.iter().any(|h| matches!(
                h.action,
                UiAction::ConfirmClean | UiAction::RunAnalyze | UiAction::ElevateAdmin
            )));
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            println!(
                "ENLARGED_OVERVIEW_HOST_EXPLICIT_ONLY_FOCUS_AND_FOLLOW_PASS percent={percent}"
            );
        }
    }

    #[test]
    fn enlarged_overview_stale_or_failed_frame_refuses_starts_but_safe_stop_remains() {
        use super::text_size_snapshot::ProbeFailure;
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};
        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Overview;
        let mut host = synthetic_host(state, cmd_tx, evt_rx);
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let scale = TextScale::from_percent(225.0).unwrap();
        let actions = [
            UiAction::RunFastOverview,
            UiAction::PickAdvisoryProfile,
            UiAction::RunProfileAdvisory,
        ];
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 1,
            result: Ok(scale)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let epoch = host.scene_epoch;
        let old = host.prepare_scene_frame();
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 2,
            result: Err(ProbeFailure::Read)
        }));
        assert!(!host.publish_scene_frame(epoch, old.scene, true));
        for action in &actions {
            host.handle_action(action.clone());
        }
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host.interactive_scene().unwrap().hits.is_empty());
        for action in &actions {
            host.handle_action(action.clone());
        }
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 3,
            result: Ok(scale)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
        for action in &actions {
            host.handle_action(action.clone());
        }
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(!paint_snapshot_headless(&mut host, &wic, false, true));
        for action in &actions {
            host.handle_action(action.clone());
        }
        assert!(!host.state.fast_overview.busy() && !host.state.profile_advisory.busy());
        assert!(host.state.profile_advisory.profile().is_none());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        // Escape's existing cancel path must still stop a synthetic in-flight
        // scan even when no measured control remains actionable. No new work.
        host.state.fast_overview.begin().unwrap();
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 4,
            result: Err(ProbeFailure::Read)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host.interactive_scene().unwrap().hits.is_empty());
        host.handle_action(UiAction::CancelFastOverview);
        assert!(host.state.fast_overview.cancelling());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        println!("ENLARGED_OVERVIEW_STALE_STOP_PRESERVED_PASS");
    }

    #[test]
    fn enlarged_home_host_keyboard_reflows_all_goals_with_no_worker_dispatch() {
        use crate::state::{
            AppSubTab as A, CleanerSubTab as C, HomeGoal as G, TransferSubTab as T,
            UndeleteSubTab as U,
        };
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum Destination {
            Cleaner(C),
            Overview,
            Undelete(U),
            Transfer(T),
            Move(A),
            Settings,
        }
        let cards = [
            (G::Clean, Destination::Cleaner(C::Safe)),
            (G::InspectDrives, Destination::Overview),
            (G::RecoverDeleted, Destination::Undelete(U::Recovery)),
            (G::ArchiveFiles, Destination::Transfer(T::BackupRestore)),
            (G::MoveApps, Destination::Move(A::Move)),
            (G::BrowseIndexedFiles, Destination::Cleaner(C::Tree)),
            (G::VerifyDuplicates, Destination::Cleaner(C::Duplicates)),
            (G::MoveFolders, Destination::Move(A::PersonalFolders)),
            (G::InspectDiskHealth, Destination::Undelete(U::DiskHealth)),
            (G::ProtectFiles, Destination::Undelete(U::Protection)),
            (G::CopyFromOfflineDisk, Destination::Transfer(T::DataRescue)),
            (G::ProductKeys, Destination::Transfer(T::ProductKeys)),
            (G::Settings, Destination::Settings),
        ];
        let mut order = cards
            .iter()
            .map(|(goal, _)| UiAction::OpenHomeGoal(*goal))
            .collect::<Vec<_>>();
        order.insert(5, UiAction::ToggleHomeTasks);
        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        for percent in [150.0, 225.0] {
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let (_evt_tx, evt_rx) = mpsc::channel();
            let mut host = synthetic_host(
                AppState::new("synthetic".into(), false, false, false),
                cmd_tx,
                evt_rx,
            );
            host.width_dip = 640.0;
            host.height_dip = 460.0;
            assert!(host.apply_text_size_receipt(ScaleReceipt {
                sequence: 1,
                result: Ok(TextScale::from_percent(percent).unwrap())
            }));
            assert!(paint_snapshot_headless(&mut host, &wic, false, false));
            assert!(host
                .interactive_scene()
                .unwrap()
                .keyboard_target(&UiAction::OpenHomeGoal(G::Settings))
                .is_none());
            // Hidden and not yet scrolled navigation identities cannot be
            // dispatched through a stale direct action path.
            host.handle_action(UiAction::OpenHomeGoal(G::Settings));
            assert_eq!(host.state.tab, ActiveTab::Home);
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            for action in &order {
                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.keyboard_focus.as_ref(), Some(action));
                // The keyboard reveal may update content geometry; before
                // republishing, it must not reuse any old action coordinates.
                if host.interactive_scene().is_none() {
                    let previous = host.state.tab;
                    host.activate_cleaner_keyboard_focus(false);
                    assert_eq!(host.state.tab, previous);
                }
                assert!(paint_snapshot_headless(&mut host, &wic, false, false));
                let scene = host.interactive_scene().unwrap();
                assert_eq!(
                    scene.keyboard_activation(action, false),
                    Some(action.clone())
                );
                assert_eq!(scene.keyboard_activation(action, true), None);
                assert!(scene
                    .keyboard_focus_overlay(action, host.state.theme)
                    .is_some());
                let content_scroll = host.state.current_scroll();
                host.scroll_sidebar_by(41.0);
                assert_eq!(host.state.current_scroll(), content_scroll);
                assert_eq!(host.keyboard_focus.as_ref(), Some(action));
                assert!(paint_snapshot_headless(&mut host, &wic, false, false));
                if *action == UiAction::ToggleHomeTasks {
                    host.activate_cleaner_keyboard_focus(true);
                    assert!(!host.state.home_more);
                    host.activate_cleaner_keyboard_focus(false);
                    assert!(host.state.home_more);
                    assert_eq!(host.keyboard_focus.as_ref(), Some(action));
                    assert!(paint_snapshot_headless(&mut host, &wic, false, false));
                }
            }
            for action in order.iter().rev().skip(1) {
                host.move_cleaner_keyboard_focus(true);
                assert_eq!(host.keyboard_focus.as_ref(), Some(action));
                assert!(paint_snapshot_headless(&mut host, &wic, false, false));
                assert_eq!(
                    host.interactive_scene()
                        .unwrap()
                        .keyboard_activation(action, false),
                    Some(action.clone())
                );
                if *action == UiAction::ToggleHomeTasks {
                    host.activate_cleaner_keyboard_focus(false);
                    assert!(!host.state.home_more);
                    assert_eq!(host.keyboard_focus.as_ref(), Some(action));
                    assert!(paint_snapshot_headless(&mut host, &wic, false, false));
                    assert!(host
                        .interactive_scene()
                        .unwrap()
                        .keyboard_target(&UiAction::OpenHomeGoal(G::Settings))
                        .is_none());
                }
            }
            // Test each original destination using a measured current row and
            // physical-action-equivalent focus path; never enqueue actual work.
            for (goal, wanted) in cards {
                let action = UiAction::OpenHomeGoal(goal);
                host.state.tab = ActiveTab::Home;
                host.state.home_more = true;
                host.state.set_current_scroll(0.0);
                host.retire_geometry(true, true);
                assert!(paint_snapshot_headless(&mut host, &wic, false, false));
                let scene = host.interactive_scene().unwrap().clone();
                host.focus_cleaner_target(&scene, &action);
                assert!(paint_snapshot_headless(&mut host, &wic, false, false));
                assert_eq!(
                    host.interactive_scene()
                        .unwrap()
                        .keyboard_activation(&action, false),
                    Some(action.clone())
                );
                host.activate_cleaner_keyboard_focus(true);
                assert_eq!(host.state.tab, ActiveTab::Home);
                host.activate_cleaner_keyboard_focus(false);
                let dest = match host.state.tab {
                    ActiveTab::Cleaner => Destination::Cleaner(host.state.cleaner_subtab),
                    ActiveTab::Overview => Destination::Overview,
                    ActiveTab::Undelete => Destination::Undelete(host.state.undelete_subtab),
                    ActiveTab::Transfer => Destination::Transfer(host.state.transfer_subtab),
                    ActiveTab::AppMove => Destination::Move(host.state.app_subtab),
                    ActiveTab::Settings => Destination::Settings,
                    ActiveTab::Home => panic!("Home route did not navigate {goal:?}"),
                };
                assert_eq!(dest, wanted);
                assert!(host.keyboard_focus.is_none());
                assert!(
                    matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)),
                    "{goal:?} enqueued unintended work"
                );
            }
            println!("ENLARGED_HOME_NAVIGATION_NO_WORK_PASS percent={percent} routes=13");
        }
    }

    #[test]
    fn enlarged_home_host_stale_and_failed_draw_do_not_dispatch_goals_or_disclosure() {
        use super::text_size_snapshot::ProbeFailure;
        use crate::state::HomeGoal;
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};
        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut host = synthetic_host(
            AppState::new("synthetic".into(), false, false, false),
            cmd_tx,
            evt_rx,
        );
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let goal = UiAction::OpenHomeGoal(HomeGoal::Clean);
        let scale = TextScale::from_percent(225.0).unwrap();
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 1,
            result: Ok(scale)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let frame_epoch = host.scene_epoch;
        let old = host.prepare_scene_frame();
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 2,
            result: Err(ProbeFailure::Read)
        }));
        assert!(!host.publish_scene_frame(frame_epoch, old.scene, true));
        assert!(host.interactive_scene().is_none());
        host.handle_action(goal.clone());
        host.handle_action(UiAction::ToggleHomeTasks);
        assert_eq!(host.state.tab, ActiveTab::Home);
        assert!(!host.state.home_more);
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(host
            .interactive_scene()
            .unwrap()
            .keyboard_target(&goal)
            .is_none());
        host.handle_action(goal.clone());
        host.handle_action(UiAction::ToggleHomeTasks);
        assert_eq!(host.state.tab, ActiveTab::Home);
        assert!(!host.state.home_more);
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 3,
            result: Ok(scale)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
        host.handle_action(goal.clone());
        host.handle_action(UiAction::ToggleHomeTasks);
        assert_eq!(host.state.tab, ActiveTab::Home);
        assert!(!host.state.home_more);
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(!paint_snapshot_headless(&mut host, &wic, false, true));
        host.handle_action(goal);
        host.handle_action(UiAction::ToggleHomeTasks);
        assert_eq!(host.state.tab, ActiveTab::Home);
        assert!(!host.state.home_more);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        println!("ENLARGED_HOME_STALE_AND_FAILED_DRAW_HOLD_PASS");
    }

    #[test]
    fn shared_sidebar_host_scroll_keeps_home_focus_stale_hits_and_content_scroll_separate() {
        use super::text_size_snapshot::ProbeFailure;
        use crate::transfer_text_flow::TextScale;
        use std::sync::mpsc::{self, TryRecvError};
        let _com = init_com();
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .unwrap();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Home;
        let mut host = synthetic_host(state, cmd_tx, evt_rx);
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let baseline = build_scene(&host.state, 640.0, 460.0, None, None);
        let original_theme = host.state.theme;
        let focus = baseline
            .next_keyboard_target(None, false)
            .unwrap()
            .action
            .clone();
        host.keyboard_focus = Some(focus.clone());
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 1,
            result: Ok(TextScale::from_percent(150.0).unwrap())
        }));
        assert!(host.scaled_scene_active());
        assert!(host.interactive_scene().is_none() && host.keyboard_scene_for_input().is_none());
        assert_eq!(host.keyboard_focus.as_ref(), Some(&focus));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let scene = host.interactive_scene().unwrap();
        let max = scene.sidebar.as_ref().unwrap().max_scroll;
        assert!(max > 0.0);
        let content_scroll = host.state.current_scroll();
        assert!(scene
            .keyboard_focus_overlay(&focus, original_theme)
            .is_some());
        host.scroll_sidebar_by(max + 100.0);
        assert!((host.sidebar_scroll - max).abs() < 0.1);
        assert_eq!(host.state.current_scroll(), content_scroll);
        assert_eq!(host.keyboard_focus.as_ref(), Some(&focus));
        assert!(host.interactive_scene().is_none() && host.keyboard_scene_for_input().is_none());
        // The previous theme coordinates no longer have authority, and no
        // OS elevation or worker command is issued by this fixture.
        host.handle_action(UiAction::ToggleTheme);
        assert_eq!(host.state.theme, original_theme);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let scene = host.interactive_scene().unwrap();
        assert!(scene
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::ToggleTheme));
        assert!(scene
            .hits
            .iter()
            .all(|hit| hit.action != UiAction::ElevateAdmin));
        assert!(scene
            .keyboard_focus_overlay(&focus, original_theme)
            .is_some());
        let epoch = host.scene_epoch;
        let frame = host.prepare_scene_frame();
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 2,
            result: Ok(TextScale::from_percent(225.0).unwrap())
        }));
        assert!(!host.publish_scene_frame(epoch, frame.scene, true));
        assert!(host.interactive_scene().is_none());
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(!paint_snapshot_headless(&mut host, &wic, true, false));
        assert!(host.interactive_scene().is_none() && host.keyboard_scene_for_input().is_none());
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        assert!(!paint_snapshot_headless(&mut host, &wic, false, true));
        assert!(host.last_scene.is_none());
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 3,
            result: Err(ProbeFailure::Read)
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let scene = host.interactive_scene().unwrap();
        let rail = scene.sidebar.as_ref().unwrap();
        assert!(scene
            .hits
            .iter()
            .all(|hit| rail.viewport.intersect(hit.rect).is_none()));
        host.handle_action(UiAction::ToggleTheme);
        host.handle_action(UiAction::ElevateAdmin);
        assert_eq!(host.state.theme, original_theme);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(host.apply_text_size_receipt(ScaleReceipt {
            sequence: 4,
            result: Ok(TextScale::from_percent(100.0).unwrap())
        }));
        assert!(paint_snapshot_headless(&mut host, &wic, false, false));
        let scene = host.last_scene.as_ref().unwrap();
        assert!(scene.sidebar.is_none() && host.sidebar_scroll == 0.0);
        assert_eq!(scene.cmds, baseline.cmds);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        println!("SHARED_RAIL_HOST_SCROLL_FOCUS_STALE_AND_EXIT_PASS");
    }

    #[test]
    fn transfer_keyboard_switches_views_without_loading_or_listening() {
        use crate::state::TransferSubTab;
        use std::sync::mpsc::{self, TryRecvError};
        use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, HWND_MESSAGE};

        struct MessageWindow(HWND);
        impl Drop for MessageWindow {
            fn drop(&mut self) {
                let _ = unsafe { DestroyWindow(self.0) };
            }
        }

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.apply_drives(
            vec![
                crate::state::archive_test_drive("C"),
                crate::state::archive_test_drive("G"),
            ],
            false,
        );
        let mut host = synthetic_host(state, cmd_tx, evt_rx);
        // InvalidateRect with a null HWND would affect other windows. Use an
        // owned message-only handle for this synthetic host instead.
        let class = to_wide("STATIC");
        let instance = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let window = MessageWindow(
            unsafe {
                CreateWindowExW(
                    Default::default(),
                    PCWSTR(class.as_ptr()),
                    PCWSTR::null(),
                    Default::default(),
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    HMENU::default(),
                    instance,
                    None,
                )
            }
            .expect("message-only Transfer test window"),
        );
        host.hwnd = window.0;
        let archive = UiAction::SetTransferSubTab(TransferSubTab::BackupRestore);
        let receive = UiAction::SetTransferSubTab(TransferSubTab::LanTransfer);

        host.move_cleaner_keyboard_focus(false);
        assert_eq!(host.keyboard_focus, Some(UiAction::RefreshTransferHub));
        host.move_cleaner_keyboard_focus(false);
        assert_eq!(host.keyboard_focus, Some(receive));
        host.activate_cleaner_keyboard_focus(true);
        assert_eq!(host.state.transfer_subtab, TransferSubTab::BackupRestore);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        host.activate_cleaner_keyboard_focus(false);
        assert_eq!(host.state.transfer_subtab, TransferSubTab::LanTransfer);
        assert_eq!(host.keyboard_focus, None);
        assert!(!host.state.transfer_loaded && !host.state.transfer_busy);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        let scene = host.cleaner_keyboard_scene();
        assert!(!scene
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::StartLanReceive));
        assert!(scene.keyboard_target(&UiAction::StartLanReceive).is_none());
        host.handle_action(UiAction::StartLanReceive);
        assert!(!host.state.transfer_busy);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        host.move_cleaner_keyboard_focus(false);
        assert_eq!(host.keyboard_focus, Some(archive));
        host.activate_cleaner_keyboard_focus(false);
        assert_eq!(host.state.transfer_subtab, TransferSubTab::BackupRestore);
        assert_eq!(host.keyboard_focus, None);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        // A real reveal action with a synthetic row, then the keyboard-only
        // Transfer route that bypasses the pointer handler's hub load.
        host.state.transfer_loaded = true;
        host.state
            .product_keys
            .push(fadda_mover::DiscoveredProductKey::new(
                "dummy",
                "Synthetic product",
                "Synthetic source",
                "SYNTHETIC-NOT-A-KEY",
            ));
        host.handle_action(UiAction::SetTransferSubTab(TransferSubTab::ProductKeys));
        host.handle_action(UiAction::ToggleRevealKey("dummy".into()));
        assert!(host.state.revealed_key_ids.contains("dummy"));
        host.keyboard_focus = Some(UiAction::SetTransferSubTab(TransferSubTab::BackupRestore));
        host.activate_cleaner_keyboard_focus(false);
        assert_eq!(host.state.transfer_subtab, TransferSubTab::BackupRestore);
        assert!(host.state.revealed_key_ids.is_empty());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_archive_destination_loss_cannot_enqueue_stale_action() {
        use crate::state::archive_test_drive;
        use std::sync::mpsc::{self, TryRecvError};
        use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, HWND_MESSAGE};

        struct OwnedArchiveWindow(HWND);
        impl Drop for OwnedArchiveWindow {
            fn drop(&mut self) {
                let _ = unsafe { DestroyWindow(self.0) };
            }
        }

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_loaded = true;
        let c = archive_test_drive("C");
        let g = archive_test_drive("G");
        let h = archive_test_drive("H");
        state.apply_drives(vec![c.clone(), g, h.clone()], false);
        let mut host = synthetic_host(state, cmd_tx, evt_rx);
        let class = to_wide("STATIC");
        let instance = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let window = OwnedArchiveWindow(
            unsafe {
                CreateWindowExW(
                    Default::default(),
                    PCWSTR(class.as_ptr()),
                    PCWSTR::null(),
                    Default::default(),
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    HMENU::default(),
                    instance,
                    None,
                )
            }
            .expect("owned message-only Archive test window"),
        );
        host.hwnd = window.0;
        let click_action = |host: &WindowHost, expect: &UiAction| {
            build_scene(&host.state, 800.0, 500.0, None, None)
                .hits
                .into_iter()
                .find(|hit| &hit.action == expect)
                .expect("expected pointer action in Transfer scene")
                .action
        };
        let confirm_g = UiAction::ConfirmArchiveTarget("G".into());
        let create_g = UiAction::CreatePersonalBackup("G".into());
        host.handle_action(click_action(&host, &confirm_g));
        let stale = click_action(&host, &create_g);
        let refresh = click_action(&host, &UiAction::RefreshTransferHub);
        host.handle_action(refresh);
        assert!(matches!(cmd_rx.try_recv(), Ok(WorkerCmd::RefreshDrives)));
        assert!(matches!(cmd_rx.try_recv(), Ok(WorkerCmd::LoadTransferHub)));
        assert!(host.state.drives_busy && host.state.transfer_busy);
        host.handle_action(stale.clone());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        evt_tx
            .send(DesktopWorkerMessage {
                event: WorkerEvent::Drives(vec![c, h]),
                archive_written_prefix: None,
            })
            .unwrap();
        host.poll_worker();
        host.handle_action(stale);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(!host.state.drives_busy && host.state.transfer_busy);
        evt_tx
            .send(DesktopWorkerMessage {
                event: WorkerEvent::TransferHubLoaded {
                    backups: vec![],
                    keys: vec![],
                },
                archive_written_prefix: None,
            })
            .unwrap();
        host.poll_worker();
        assert!(!host.state.transfer_busy);
        assert!(host.state.archive_reviewed_target().is_none());

        let confirm_h = UiAction::ConfirmArchiveTarget("H".into());
        let create_h = UiAction::CreatePersonalBackup("H".into());
        host.handle_action(click_action(&host, &confirm_h));
        host.handle_action(create_g);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        let create = click_action(&host, &create_h);
        host.handle_action(create);
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WorkerCmd::CreatePersonalBackup(target)) if target == "H"
        ));
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn duplicate_dialog_return_restores_only_eligible_keyboard_origin() {
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Duplicates;
        state.drives_busy = false;
        let mut host = synthetic_host(state, cmd_tx, evt_rx);
        let picker = UiAction::PickDuplicateFiles;
        let verify = UiAction::VerifyDuplicateFiles;
        let paths = vec![PathBuf::from("one.bin"), PathBuf::from("two.bin")];
        let outcomes = [
            Ok(Some(paths.clone())),
            Ok(None),
            Err("synthetic dialog failure".into()),
        ];

        for result in outcomes {
            host.keyboard_focus = Some(picker.clone());
            host.pick_duplicate_files_with(|host| {
                host.keyboard_focus = None; // model WM_KILLFOCUS during the modal dialog
                result
            });
            let scene = host.cleaner_keyboard_scene();
            assert_eq!(host.keyboard_focus.as_ref(), Some(&picker));
            assert_eq!(
                scene.keyboard_activation(&picker, false),
                Some(picker.clone())
            );
            assert_eq!(
                scene
                    .next_keyboard_target(Some(&picker), false)
                    .map(|target| &target.action),
                Some(&verify)
            );
            // Assert repeat suppression without ever opening a real file dialog,
            // even if the host's key routing regresses.
            assert_eq!(scene.keyboard_activation(&picker, true), None);
        }
        host.keyboard_focus = Some(verify.clone());
        host.activate_cleaner_keyboard_focus(true); // held Enter cannot verify after Tab
        assert_eq!(host.state.duplicate_review.paths(), paths.as_slice());
        assert!(host.state.duplicate_review.can_verify());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        host.keyboard_focus = None; // pointer-origin activation
        host.pick_duplicate_files_with(|_| Ok(None));
        assert_eq!(host.keyboard_focus, None);

        host.keyboard_focus = Some(picker.clone());
        host.pick_duplicate_files_with(|host| {
            host.keyboard_focus = None;
            host.state.tab = ActiveTab::Home;
            Ok(None)
        });
        assert_eq!(host.keyboard_focus, None);

        host.state.tab = ActiveTab::Cleaner;
        host.keyboard_focus = Some(picker);
        host.pick_duplicate_files_with(|host| {
            host.keyboard_focus = None;
            assert!(host.state.duplicate_review.begin().is_some());
            Ok(None)
        });
        assert_eq!(host.keyboard_focus, None);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn recovery_folder_keyboard_cancel_returns_to_the_current_picker_without_work() {
        use crate::state::UndeleteSubTab;
        use std::sync::mpsc::{self, TryRecvError};
        use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, HWND_MESSAGE};

        struct MessageWindow(HWND);
        impl Drop for MessageWindow {
            fn drop(&mut self) {
                let _ = unsafe { DestroyWindow(self.0) };
            }
        }

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::demo_preview(r"G:\Fixture".into(), false);
        state.tab = ActiveTab::Undelete;
        state.undelete_dest_dir = r"H:\Previous".into();
        let ids = state.selected_undelete_ids.clone();
        assert!(!ids.is_empty());
        let class = to_wide("STATIC");
        let instance = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let window = MessageWindow(
            unsafe {
                CreateWindowExW(
                    Default::default(),
                    PCWSTR(class.as_ptr()),
                    PCWSTR::null(),
                    Default::default(),
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    HMENU::default(),
                    instance,
                    None,
                )
            }
            .expect("owned message-only Recovery test window"),
        );
        let mut host = synthetic_host(state, cmd_tx, evt_rx);
        host.hwnd = window.0;
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let picker = UiAction::PickUndeleteFolder;
        let deep = UiAction::RunUndeleteDeep;
        let scan_top = host.cleaner_keyboard_scene();
        host.focus_cleaner_target(&scan_top, &deep);
        host.move_cleaner_keyboard_focus(false);
        assert_eq!(host.keyboard_focus.as_ref(), Some(&picker));
        assert!(host.state.current_scroll() > 0.0);

        host.mock_undelete_picker = Some(|_| panic!("held Enter must not call the picker"));
        host.activate_cleaner_keyboard_focus(true);
        host.mock_undelete_picker = Some(|host| {
            // Model focus loss and a scroll reset while the modal owns input.
            assert_eq!(
                host.keyboard_focus.as_ref(),
                Some(&UiAction::PickUndeleteFolder)
            );
            host.keyboard_focus = None;
            host.state.set_current_scroll(0.0);
            Ok(None)
        });
        host.activate_cleaner_keyboard_focus(false);
        let scene = host.cleaner_keyboard_scene();
        assert_eq!(host.keyboard_focus.as_ref(), Some(&picker));
        assert!(scene
            .keyboard_focus_overlay(&picker, host.state.theme)
            .is_some());
        let target = scene
            .keyboard_target(&picker)
            .expect("current canonical picker")
            .rect;
        assert_eq!(scene.content_viewport.intersect(target), Some(target));
        assert_eq!(host.state.undelete_dest_dir, r"H:\Previous");
        assert_eq!(host.state.selected_undelete_ids, ids);
        assert_eq!(host.state.undelete_picker_notice, None);
        assert!(!host.state.undelete_busy());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        host.mock_undelete_picker = Some(|host| {
            host.keyboard_focus = Some(UiAction::RunUndeleteDeep);
            Ok(None)
        });
        host.activate_cleaner_keyboard_focus(false);
        assert_eq!(host.keyboard_focus, Some(deep));

        host.focus_cleaner_target(&scene, &picker);
        host.mock_undelete_picker = Some(|host| {
            host.keyboard_focus = None;
            host.state.undelete_subtab = UndeleteSubTab::Protection;
            Ok(None)
        });
        host.activate_cleaner_keyboard_focus(false);
        assert_eq!(host.keyboard_focus, None);
        host.mock_undelete_picker = Some(|_| panic!("the stale action must not open a dialog"));
        host.handle_action(picker);
        assert_eq!(host.state.undelete_dest_dir, r"H:\Previous");
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn synthetic_home_keys_enter_the_production_wndproc() {
        use crate::state::{AppSubTab, HomeGoal, TransferSubTab, UndeleteSubTab};

        #[derive(Debug, PartialEq, Eq)]
        enum Destination {
            Cleaner(CleanerSubTab),
            Overview,
            Undelete(UndeleteSubTab),
            Transfer(TransferSubTab),
            Move(AppSubTab),
            Settings,
        }
        use std::sync::mpsc::{self, TryRecvError};
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardState, SetKeyboardState};
        use windows::Win32::UI::WindowsAndMessaging::{
            DestroyWindow, RegisterClassW, SendMessageW, UnregisterClassW, HWND_MESSAGE, WNDCLASSW,
        };

        struct ProbeWindow {
            name: Vec<u16>,
            instance: HINSTANCE,
            hwnd: Option<HWND>,
        }
        impl Drop for ProbeWindow {
            fn drop(&mut self) {
                unsafe {
                    if let Some(hwnd) = self.hwnd {
                        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                        let _ = DestroyWindow(hwnd);
                    }
                    let _ = UnregisterClassW(PCWSTR(self.name.as_ptr()), self.instance);
                }
            }
        }

        struct OriginalKeys([u8; 256]);
        impl Drop for OriginalKeys {
            fn drop(&mut self) {
                // A dedicated thread also ensures failed cleanup cannot leak to other tests.
                let _ = unsafe { SetKeyboardState(&self.0) };
            }
        }

        std::thread::spawn(|| {
            let _com = init_com();
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let (_evt_tx, evt_rx) = mpsc::channel();
            let mut state = AppState::new("synthetic".into(), false, false, false);
            state.drives_busy = false;
            let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
            host.width_dip = 640.0;
            host.height_dip = 460.0;

            let name = to_wide("FaddaSyntheticHomeKeysTest");
            let instance = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
            let class = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: instance,
                lpszClassName: PCWSTR(name.as_ptr()),
                ..Default::default()
            };
            assert_ne!(unsafe { RegisterClassW(&class) }, 0);
            // Declare after host so GWLP_USERDATA is cleared before host can drop.
            let mut window = ProbeWindow {
                name,
                instance,
                hwnd: None,
            };
            let hwnd = unsafe {
                CreateWindowExW(
                    Default::default(),
                    PCWSTR(window.name.as_ptr()),
                    PCWSTR::null(),
                    Default::default(),
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    HMENU::default(),
                    instance,
                    None,
                )
            }
            .expect("message-only test HWND");
            window.hwnd = Some(hwnd);
            host.hwnd = hwnd;
            let host_ptr = std::ptr::from_mut(&mut *host);
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, host_ptr as isize) };
            assert_eq!(
                unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) },
                host_ptr as isize
            );

            let mut original = [0u8; 256];
            unsafe { GetKeyboardState(&mut original) }.expect("read private keyboard table");
            let original = OriginalKeys(original);
            let set_modifier = |modifier: Option<u16>| {
                let mut synthetic = [0u8; 256];
                if let Some(vk) = modifier {
                    synthetic[usize::from(vk)] = 0x80;
                }
                unsafe { SetKeyboardState(&synthetic) }.expect("set private keyboard table");
            };
            let key_down = |vk: u16, repeat| {
                let flags = if repeat { (1 << 30) | 1 } else { 1 };
                let result = unsafe {
                    SendMessageW(hwnd, WM_KEYDOWN, WPARAM(usize::from(vk)), LPARAM(flags))
                };
                assert_eq!(result.0, 0);
            };
            // No references into host survive a synchronous dispatch to its WndProc.
            let focus = || unsafe { (*host_ptr).keyboard_focus.clone() };
            let tab = || unsafe { (*host_ptr).state.tab };

            assert_eq!(tab(), ActiveTab::Home);
            set_modifier(None);
            key_down(VK_F5.0, false);
            set_modifier(Some(VK_SHIFT.0));
            key_down(VK_TAB.0, false);
            assert_eq!(focus(), Some(UiAction::ToggleHomeTasks));

            set_modifier(None);
            key_down(VK_TAB.0, false);
            assert_eq!(focus(), Some(UiAction::OpenHomeGoal(HomeGoal::Clean)));
            key_down(VK_RETURN.0, true);
            assert_eq!(tab(), ActiveTab::Home);
            key_down(VK_RETURN.0, false);
            assert_eq!(tab(), ActiveTab::Cleaner);
            assert_eq!(focus(), None);

            key_down(0x30, false); // Bare 0 must not route to Home.
            assert_eq!(tab(), ActiveTab::Cleaner);
            set_modifier(Some(VK_CONTROL.0));
            key_down(0x30, false);
            assert_eq!(tab(), ActiveTab::Home);
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

            // Independently specify the visible order and destinations instead of
            // deriving them from the Home renderer's arrays or routing function.
            use {
                AppSubTab as A, CleanerSubTab as C, Destination as D, HomeGoal as G,
                TransferSubTab as T, UndeleteSubTab as U,
            };
            let cards = [
                (G::Clean, "فضّي مساحة", D::Cleaner(C::Safe)),
                (G::InspectDrives, "استعرض الأقراص", D::Overview),
                (
                    G::RecoverDeleted,
                    "دوّر على ملفات اتحذفت",
                    D::Undelete(U::Recovery),
                ),
                (
                    G::ArchiveFiles,
                    "اعمل نسخة أو استعد منها",
                    D::Transfer(T::BackupRestore),
                ),
                (G::MoveApps, "انقل برنامج لقرص تاني", D::Move(A::Move)),
                (
                    G::BrowseIndexedFiles,
                    "افتح شجرة الملفات",
                    D::Cleaner(C::Tree),
                ),
                (
                    G::VerifyDuplicates,
                    "تحقّق من الملفات المتكررة",
                    D::Cleaner(C::Duplicates),
                ),
                (
                    G::MoveFolders,
                    "انقل مجلد شخصي",
                    D::Move(A::PersonalFolders),
                ),
                (
                    G::InspectDiskHealth,
                    "راجع صحة الأقراص",
                    D::Undelete(U::DiskHealth),
                ),
                (
                    G::ProtectFiles,
                    "افتح أدوات الحماية",
                    D::Undelete(U::Protection),
                ),
                (
                    G::CopyFromOfflineDisk,
                    "انسخ ملفات من قرص موصّل",
                    D::Transfer(T::DataRescue),
                ),
                (
                    G::ProductKeys,
                    "افتح صفحة مفاتيح المنتجات",
                    D::Transfer(T::ProductKeys),
                ),
                (G::Settings, "افتح الإعدادات", D::Settings),
            ];
            let mut order: Vec<_> = cards
                .iter()
                .map(|&(goal, label, _)| (UiAction::OpenHomeGoal(goal), label))
                .collect();
            order.insert(5, (UiAction::ToggleHomeTasks, "مهام تانية"));
            let home_scene = || unsafe { (*host_ptr).cleaner_keyboard_scene() };
            let destination = || unsafe {
                let state = &(*host_ptr).state;
                match state.tab {
                    ActiveTab::Cleaner => D::Cleaner(state.cleaner_subtab),
                    ActiveTab::Overview => D::Overview,
                    ActiveTab::Undelete => D::Undelete(state.undelete_subtab),
                    ActiveTab::Transfer => D::Transfer(state.transfer_subtab),
                    ActiveTab::AppMove => D::Move(state.app_subtab),
                    ActiveTab::Settings => D::Settings,
                    ActiveTab::Home => panic!("Home did not open the focused task"),
                }
            };
            set_modifier(None);
            let mut last_y = -1.0;
            for (action, label) in &order {
                key_down(VK_TAB.0, false);
                assert_eq!(focus().as_ref(), Some(action), "{label}");
                let scene = home_scene();
                let rect = scene
                    .keyboard_target(action)
                    .expect("visible focus target")
                    .rect;
                let y = rect.y + scene.scroll_offset;
                assert!(y > last_y, "{label} is out of visual order");
                last_y = y;
                assert_eq!(
                    scene.keyboard_activation(action, false).as_ref(),
                    Some(action),
                    "{label} was not fully revealed"
                );
                assert!(
                    scene.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::Text { text, rtl: true, rect: text_rect, .. }
                            if text == label && rect.intersect(*text_rect) == Some(*text_rect)
                    )),
                    "painted Arabic label must match focused row: {label}"
                );
                if *action == UiAction::ToggleHomeTasks {
                    key_down(VK_SPACE.0, false);
                    assert_eq!(tab(), ActiveTab::Home);
                }
            }

            set_modifier(Some(VK_SHIFT.0));
            for (action, label) in order.iter().rev().skip(1) {
                key_down(VK_TAB.0, false);
                assert_eq!(focus().as_ref(), Some(action), "reverse: {label}");
                assert_eq!(
                    home_scene().keyboard_activation(action, false).as_ref(),
                    Some(action)
                );
            }

            for (goal, label, expected) in cards {
                set_modifier(None);
                let wanted = UiAction::OpenHomeGoal(goal);
                for _ in 0..order.len() {
                    if focus().as_ref() == Some(&wanted) {
                        break;
                    }
                    key_down(VK_TAB.0, false);
                }
                assert_eq!(focus().as_ref(), Some(&wanted), "{label}");
                key_down(VK_RETURN.0, true);
                assert_eq!(tab(), ActiveTab::Home, "held Enter routed {label}");
                key_down(VK_RETURN.0, false);
                assert_eq!(destination(), expected, "{label}");
                assert!(
                    matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)),
                    "{label} queued work"
                );
                set_modifier(Some(VK_CONTROL.0));
                key_down(0x30, false);
                assert_eq!(tab(), ActiveTab::Home);
            }

            unsafe { SetKeyboardState(&original.0) }.expect("restore private keyboard table");
            let mut restored = [0u8; 256];
            unsafe { GetKeyboardState(&mut restored) }.expect("verify restored keyboard table");
            assert_eq!(restored, original.0);
        })
        .join()
        .expect("synthetic Win32 routing probe");
    }

    #[test]
    fn native_home_startup_scene_renders_arabic_in_small_client() {
        use crate::state::HomeGoal;
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;

        const W: u32 = 640;
        const H: u32 = 560;
        let state = AppState::new("اختبار صناعي".into(), false, false, false);
        let scene = build_scene(&state, W as f32, H as f32, None, None);
        assert_eq!(state.tab, ActiveTab::Home);
        let compact = build_scene(&state, W as f32, 460.0, None, None);
        let compact_runs = [
            HomeGoal::Clean,
            HomeGoal::InspectDrives,
            HomeGoal::RecoverDeleted,
            HomeGoal::ArchiveFiles,
            HomeGoal::MoveApps,
        ]
        .into_iter()
        .flat_map(|goal| {
            let row = compact
                .keyboard_target(&UiAction::OpenHomeGoal(goal))
                .expect("compact Home task")
                .rect;
            let mut runs = compact.cmds.iter().filter(|cmd| {
                matches!(
                    cmd, DrawCmd::Text { rect, .. } if row.intersect(*rect) == Some(*rect)
                )
            });
            let title = runs.next().expect("compact card title");
            let subtitle = runs.next().expect("compact card subtitle");
            assert!(
                matches!(
                    title,
                    DrawCmd::Text {
                        rtl: true,
                        wrap: false,
                        ..
                    }
                ),
                "{goal:?}"
            );
            assert!(
                matches!(
                    subtitle,
                    DrawCmd::Text {
                        rtl: true,
                        wrap: true,
                        ..
                    }
                ),
                "{goal:?}"
            );
            assert!(runs.next().is_none(), "unexpected text inside {goal:?}");
            [title, subtitle].map(|cmd| (cmd, compact.content_viewport, true))
        });
        let original_runs = scene
            .cmds
            .iter()
            .map(|cmd| (cmd, scene.content_viewport, false));

        let _com = init_com();
        unsafe {
            let mut d2d = D2dResources::new().expect("native renderer");
            let mut measured = 0;
            let mut compact_measured = 0;
            let mut clipped = Vec::new();
            for (cmd, viewport, compact_card) in original_runs.chain(compact_runs) {
                let DrawCmd::Text {
                    text,
                    rect,
                    size,
                    weight,
                    rtl,
                    align,
                    valign,
                    wrap,
                    ..
                } = cmd
                else {
                    continue;
                };
                if !rtl || rect.right() > viewport.right() {
                    continue; // Sidebar and version are not Home content.
                }
                let format = d2d
                    .text_format(TextFormatKey {
                        size_tenths: (*size * 10.0).round() as u32,
                        weight: *weight,
                        rtl: *rtl,
                        align: *align,
                        valign: *valign,
                        wrap: *wrap,
                    })
                    .expect("Arabic text style");
                let utf16 = to_utf16(text);
                let layout = d2d
                    .dwrite_factory
                    .CreateTextLayout(&utf16, &format, rect.w, rect.h)
                    .expect("Arabic layout");
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout
                    .GetMetrics(&mut metrics)
                    .expect("Arabic text metrics");
                let overhang = layout.GetOverhangMetrics().expect("Arabic ink extents");
                let intact = if compact_card && metrics.lineCount > 0 {
                    let mut lines =
                        vec![DWRITE_LINE_METRICS::default(); metrics.lineCount as usize];
                    let mut line_count = 0;
                    layout
                        .GetLineMetrics(Some(&mut lines), &mut line_count)
                        .expect("compact card line metrics");
                    line_count == metrics.lineCount
                        && lines.iter().all(|line| !line.isTrimmed.as_bool())
                        && lines.iter().map(|line| line.length as usize).sum::<usize>()
                            == utf16.len()
                        && metrics.left >= -0.75
                        && metrics.left + metrics.width <= rect.w + 0.75
                        && metrics.top >= -0.75
                        && metrics.top + metrics.height <= rect.h + 0.75
                        && viewport.intersect(*rect) == Some(*rect)
                } else {
                    true
                };
                let fits = intact
                    && metrics.lineCount > 0
                    && metrics.height <= rect.h + 0.75
                    && metrics.width <= rect.w + 0.75
                    && [overhang.left, overhang.top, overhang.right, overhang.bottom]
                        .iter()
                        .all(|edge| *edge <= 0.75)
                    && rect.bottom() <= viewport.bottom();
                if !fits {
                    clipped.push(format!(
                        "{text} (client height {}, intact={intact}): {} lines, {}×{} in {}×{}, ink overhang [left {}, top {}, right {}, bottom {}]",
                        viewport.h,
                        metrics.lineCount, metrics.width, metrics.height, rect.w, rect.h,
                        overhang.left, overhang.top, overhang.right, overhang.bottom,
                    ));
                }
                if compact_card {
                    compact_measured += 1;
                } else {
                    measured += 1;
                }
            }
            assert_eq!(
                compact_measured, 10,
                "title and subtitle for each compact card"
            );
            assert_eq!(
                measured, 16,
                "heading, two group labels, and task/disclosure copy"
            );

            assert!(
                clipped.is_empty(),
                "clipped Home text:\n{}",
                clipped.join("\n")
            );

            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .expect("headless WIC");
            let bitmap = render_scene_to_bitmap(&mut d2d, &wic, &scene, W, H)
                .expect("render Home with the production renderer");
            let stride = W as usize * 4;
            let mut pixels = vec![0u8; stride * H as usize];
            bitmap
                .CopyPixels(core::ptr::null(), stride as u32, &mut pixels)
                .expect("read synthetic Home pixels");
            let inside_card = 139 * stride + 48 * 4;
            assert_eq!(pixels[3], 255);
            assert_ne!(&pixels[..4], &pixels[inside_card..inside_card + 4]);
        }
    }

    #[test]
    fn synthetic_duplicate_copy_fits_at_small_client_size() {
        // Native tracking sizes include window decorations. This is a conservative
        // small client area, not an assertion about the exact non-client insets.
        const WIDTH: u32 = 800;
        const HEIGHT: u32 = 500;
        const SCOPE: &str = "بنقارن البيانات الأساسية فقط";
        const MATCH: &str = "مجموعة تطابقت بياناتها الأساسية وقت التحقق";
        const EPS: f32 = 0.75;

        fn text_run<'a>(scene: &'a Scene, expected: &str) -> (&'a DrawCmd, Rect) {
            scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: true,
                        wrap: true,
                        ..
                    } if text.contains(expected) => Some((cmd, *rect)),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing wrapped Arabic text run: {expected}"))
        }

        fn measure(
            d2d: &mut D2dResources,
            run: &DrawCmd,
            probe: Option<&str>,
        ) -> (Rect, DWRITE_TEXT_METRICS, DWRITE_OVERHANG_METRICS) {
            let DrawCmd::Text {
                text,
                rect,
                size,
                weight,
                rtl,
                align,
                valign,
                wrap,
                ..
            } = run
            else {
                unreachable!("text_run returned a non-text command")
            };
            // Mirror the production renderer's font key and DirectWrite layout rectangle.
            let format = d2d
                .text_format(TextFormatKey {
                    size_tenths: (*size * 10.0).round() as u32,
                    weight: *weight,
                    rtl: *rtl,
                    align: *align,
                    valign: *valign,
                    wrap: *wrap,
                })
                .expect("production DirectWrite format");
            let utf16 = to_utf16(probe.unwrap_or(text));
            unsafe {
                let layout = d2d
                    .dwrite_factory
                    .CreateTextLayout(&utf16, &format, rect.w.max(1.0), rect.h.max(1.0))
                    .expect("DirectWrite layout");
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics).expect("measure text lines");
                (
                    *rect,
                    metrics,
                    layout
                        .GetOverhangMetrics()
                        .expect("measure visible extents"),
                )
            }
        }

        fn fits((rect, m, ink): (Rect, DWRITE_TEXT_METRICS, DWRITE_OVERHANG_METRICS)) -> bool {
            m.lineCount > 0
                && m.top >= -EPS
                && m.top + m.height <= rect.h + EPS
                && m.left >= -EPS
                && m.left + m.width <= rect.w + EPS
                && [ink.left, ink.top, ink.right, ink.bottom]
                    .iter()
                    .all(|&overhang| overhang <= EPS)
        }

        let mut state = AppState::new("اختبار صناعي".into(), false, false, false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Duplicates;
        state.drives_busy = false;
        assert!(state.duplicate_review.select(vec![
            PathBuf::from(r"X:\synthetic\first.bin"),
            PathBuf::from(r"X:\synthetic\second.bin"),
        ]));
        let request = state.duplicate_review.begin().expect("synthetic request");
        let report = DuplicateReview {
            groups: vec![MatchGroup {
                input_numbers: vec![1, 2],
                logical_bytes_per_file: 2 * 1024 * 1024,
            }],
            accepted_inputs: 2,
            ..DuplicateReview::default()
        };
        assert!(state.duplicate_review.finish(request.id, Ok(report)));

        let (width, height) = (WIDTH as f32, HEIGHT as f32);
        let top = build_scene(&state, width, height, None, None);
        let (_, top_scope) = text_run(&top, SCOPE);
        // Reveal the panel, not just the first page of drive controls.
        state.set_current_scroll((top_scope.y - 24.0).clamp(0.0, top.max_scroll));
        let scene = build_scene(&state, width, height, None, None);
        let (scope_run, scope) = text_run(&scene, SCOPE);
        let (result_run, result) = text_run(&scene, MATCH);
        let vp = scene.content_viewport;
        for rect in [scope, result] {
            assert!(vp.contains(rect.x, rect.y) && vp.contains(rect.right(), rect.bottom()));
        }
        for action in [UiAction::PickDuplicateFiles, UiAction::VerifyDuplicateFiles] {
            let button = scene
                .keyboard_target(&action)
                .expect("duplicate panel button")
                .rect;
            assert!(scope.bottom() + 6.0 <= button.y);
            assert!(button.bottom() + 6.0 <= result.y);
        }

        let _com = init_com();
        let mut d2d = D2dResources::new().expect("headless Direct2D + DirectWrite");
        for (label, run) in [("scope", scope_run), ("result", result_run)] {
            let measured = measure(&mut d2d, run, None);
            assert!(
                fits(measured),
                "{label} copy clipped at {WIDTH}x{HEIGHT} DIP: {measured:?}"
            );
        }

        // Prove the gate can see a clipped last line in the same production box.
        let two = measure(&mut d2d, scope_run, Some("سطر عربي\nسطر عربي"));
        let three = measure(&mut d2d, scope_run, Some("سطر عربي\nسطر عربي\nسطر عربي"));
        assert_eq!(two.1.lineCount, 2);
        assert!(fits(two), "two Arabic lines should fit: {two:?}");
        assert_eq!(three.1.lineCount, 3);
        assert!(
            !fits(three),
            "three Arabic lines should overflow: {three:?}"
        );

        unsafe {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .expect("headless WIC");
            render_scene_to_bitmap(&mut d2d, &wic, &scene, WIDTH, HEIGHT)
                .expect("render the same synthetic scene in memory");
        }
    }

    #[test]
    fn compact_recovery_pending_draws_complete_status_and_wrapped_path() {
        const W: f32 = 640.0;
        const H: f32 = 460.0;
        const LABEL: &str = "طلب حفظ الملفات المختارة قيد المعالجة";
        const PATH: &str =
            r"G:\Recovered Documents\Quarterly Archives\ملفات المشروع\Archive exports\Final copies";
        let mut st = AppState::new(r"G:\FaddaData".into(), false, false, true);
        st.tab = ActiveTab::Undelete;
        st.undelete_activity = Some(UndeleteActivity::Save {
            destination: PATH.into(),
        });
        let first = build_scene(&st, W, H, None, None);
        let bottom = first
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } if text == PATH => Some(rect.bottom()),
                _ => None,
            })
            .expect("pending destination");
        st.set_current_scroll((bottom + 8.0 - H).clamp(0.0, first.max_scroll));
        let scene = build_scene(&st, W, H, None, None);
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("native renderer");
        for (expected, is_rtl) in [(LABEL, true), (PATH, false)] {
            let (rect, format_key) = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        size,
                        weight,
                        rtl,
                        align,
                        valign,
                        wrap: true,
                        ..
                    } if text == expected && *rtl == is_rtl => Some((
                        *rect,
                        TextFormatKey {
                            size_tenths: (*size * 10.0).round() as u32,
                            weight: *weight,
                            rtl: *rtl,
                            align: *align,
                            valign: *valign,
                            wrap: true,
                        },
                    )),
                    _ => None,
                })
                .expect("separate wrapped pending text");
            assert!(scene.content_viewport.contains(rect.x, rect.y));
            assert!(scene.content_viewport.contains(rect.right(), rect.bottom()));
            let format = d2d
                .text_format(format_key)
                .expect("production DirectWrite format");
            unsafe {
                let layout = d2d
                    .dwrite_factory
                    .CreateTextLayout(&to_utf16(expected), &format, rect.w, rect.h)
                    .expect("pending text layout");
                let mut m = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut m).expect("pending text metrics");
                let ink = layout
                    .GetOverhangMetrics()
                    .expect("pending text ink extents");
                assert!(m.lineCount > if is_rtl { 0 } else { 1 });
                assert!(
                    m.top >= -0.75
                        && m.top + m.height <= rect.h + 0.75
                        && m.left >= -0.75
                        && m.left + m.width <= rect.w + 0.75
                        && [ink.left, ink.top, ink.right, ink.bottom]
                            .iter()
                            .all(|&value| value <= 0.75),
                    "pending text clipped: {expected}: {m:?} {ink:?}",
                );
            }
        }
    }

    #[test]
    fn compact_protection_captions_fit_their_production_clip_rectangles() {
        use crate::state::{HomeGoal, UndeleteSubTab};
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;

        const W: u32 = 640;
        const H: u32 = 460;
        const EPS: f32 = 0.75;
        let mut st = AppState::new(r"G:\FaddaData".into(), false, false, true);
        st.home_more = true;
        assert!(st.open_home_goal(HomeGoal::ProtectFiles));
        assert_eq!(st.undelete_subtab, UndeleteSubTab::Protection);
        let scene = build_scene(&st, W as f32, H as f32, None, None);
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("native DirectWrite");
        let mut clipped = Vec::new();
        let vault_button = scene
            .hits
            .iter()
            .find(|hit| hit.action == UiAction::RunVaultSnapshot)
            .expect("Vault action in the compact Protection scene")
            .rect;

        for (label, expected, expected_wrap, expected_width) in [
            (
                "vault limit",
                "حد 16 ميبيبايت للملف. مش ضمان للاستعادة.",
                true,
                320.0,
            ),
            (
                "vault scope",
                "المستندات وسطح المكتب والصور، بتحديد تلقائي.",
                false,
                320.0,
            ),
            (
                "vault action",
                "انسخ ملفات للخزنة",
                false,
                vault_button.w - 16.0,
            ),
            (
                "image limit",
                "أول 512 ميبيبايت كحد أقصى. الحرف مش دليل على قرص مختلف.",
                true,
                320.0,
            ),
        ] {
            let (rect, key) = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        size,
                        weight,
                        rtl: true,
                        align,
                        valign,
                        wrap,
                        ..
                    } if text == expected => Some((
                        *rect,
                        TextFormatKey {
                            size_tenths: (*size * 10.0).round() as u32,
                            weight: *weight,
                            rtl: true,
                            align: *align,
                            valign: *valign,
                            wrap: *wrap,
                        },
                    )),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing Arabic Protection text: {label}"));
            assert_eq!(key.wrap, expected_wrap, "{label} production wrapping");
            assert_eq!(
                scene.content_viewport.intersect(rect),
                Some(rect),
                "{label}"
            );
            assert_eq!(rect.w, expected_width, "{label} compact text width");
            if label == "vault action" {
                assert_eq!(
                    rect,
                    Rect::new(
                        vault_button.x + 8.0,
                        vault_button.y,
                        expected_width,
                        vault_button.h
                    ),
                    "measure the paint inset, not the hit rectangle"
                );
            }
            let format = d2d.text_format(key).expect("production DirectWrite format");
            let measure = |text: &str| unsafe {
                let utf16 = to_utf16(text);
                let layout = d2d
                    .dwrite_factory
                    .CreateTextLayout(&utf16, &format, rect.w.max(1.0), rect.h.max(1.0))
                    .expect("Protection text layout");
                let mut m = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut m).expect("caption layout metrics");
                assert!(m.lineCount > 0);
                let mut lines = vec![DWRITE_LINE_METRICS::default(); m.lineCount as usize];
                let mut actual_line_count = 0;
                layout
                    .GetLineMetrics(Some(&mut lines), &mut actual_line_count)
                    .expect("caption line metrics");
                assert_eq!(actual_line_count, m.lineCount);
                (
                    m,
                    layout.GetOverhangMetrics().expect("caption ink metrics"),
                    lines.iter().any(|line| line.isTrimmed.as_bool()),
                    lines.iter().map(|line| line.length as usize).sum::<usize>() == utf16.len(),
                )
            };
            let fits = |(m, ink, trimmed, complete): (
                DWRITE_TEXT_METRICS,
                DWRITE_OVERHANG_METRICS,
                bool,
                bool,
            )| {
                complete
                    && !trimmed
                    && m.top >= -EPS
                    && m.top + m.height <= rect.h + EPS
                    && m.left >= -EPS
                    && m.left + m.width <= rect.w + EPS
                    && [ink.left, ink.top, ink.right, ink.bottom]
                        .iter()
                        .all(|&extent| extent <= EPS)
            };

            let real = measure(expected);
            let fit = fits(real);
            eprintln!(
                "Protection fit: {label}, box={}x{}, lines={}, used_height={:.2}, ink_bottom={:.2}, trimmed={}, complete={}, fit={fit}",
                rect.w, rect.h, real.0.lineCount, real.0.height, real.1.bottom, real.2, real.3
            );
            if !fit {
                clipped.push((label, rect, real));
            }

            // Exercise vertical overflow for wrapped captions and horizontal
            // trimming for the production single-line formats.
            if expected_wrap {
                let overflow = measure("سطر عربي\nسطر عربي\nسطر عربي\nسطر عربي\nسطر عربي");
                assert_eq!(overflow.0.lineCount, 5, "{label} forced vertical overflow");
                assert!(!fits(overflow), "{label} accepted forced vertical overflow");
            } else {
                let overflow = measure(&"ملفات ومجلدات ".repeat(24));
                assert_eq!(
                    overflow.0.lineCount, 1,
                    "{label} forced horizontal overflow"
                );
                assert!(overflow.2, "{label} overflow was not marked trimmed");
                assert!(
                    !fits(overflow),
                    "{label} accepted forced horizontal overflow"
                );
            }
        }
        assert!(
            clipped.is_empty(),
            "{W}x{H} Protection captions clipped: {clipped:?}"
        );

        unsafe {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .expect("headless WIC");
            render_scene_to_bitmap(&mut d2d, &wic, &scene, W, H)
                .expect("render synthetic Protection scene in memory");
        }
    }

    #[test]
    fn synthetic_transfer_guidance_fits_at_small_client_size() {
        const WIDTH: u32 = 800;
        const HEIGHT: u32 = 500;
        const EPS: f32 = 0.75;
        let mut state = AppState::new(r"G:\FaddaData".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_loaded = true;
        state.appmove_target_drive = "H".into();
        state.apply_drives(
            vec![
                crate::state::archive_test_drive("C"),
                crate::state::archive_test_drive("H"),
            ],
            false,
        );
        state.confirm_archive_destination("H");
        let scene = build_scene(&state, WIDTH as f32, HEIGHT as f32, None, None);
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("headless Direct2D + DirectWrite");
        for expected in [
            "مش لنقل ويندوز أو البرامج أو الإعدادات.",
            "تحديث الأقراص",
            "اعمل نسخة من ملفاتك",
            "بيجمع الملفات اللي يقدر يقراها",
            "إنشاء نسخة ملفات",
            r"H:\FaddaData\backups",
            "استعد من نسخة موجودة",
            "مفيش نسخ ظاهرة في القائمة",
            r"G:\FaddaData\backups",
        ] {
            let (text, rect, key) = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        size,
                        weight,
                        rtl,
                        align,
                        valign,
                        wrap,
                        ..
                    } if text.contains(expected) => Some((
                        text,
                        *rect,
                        TextFormatKey {
                            size_tenths: (*size * 10.0).round() as u32,
                            weight: *weight,
                            rtl: *rtl,
                            align: *align,
                            valign: *valign,
                            wrap: *wrap,
                        },
                    )),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing Transfer text: {expected}"));
            let format = d2d.text_format(key).expect("production DirectWrite format");
            let viewport = scene.content_viewport;
            assert!(viewport.contains(rect.x, rect.y));
            assert!(viewport.contains(rect.right(), rect.bottom()));
            unsafe {
                let layout = d2d
                    .dwrite_factory
                    .CreateTextLayout(&to_utf16(text), &format, rect.w, rect.h)
                    .expect("DirectWrite layout");
                let mut m = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut m).expect("measure text lines");
                let ink = layout.GetOverhangMetrics().expect("measure glyph extents");
                assert!(
                    m.lineCount > 0
                        && m.top >= -EPS
                        && m.top + m.height <= rect.h + EPS
                        && m.left >= -EPS
                        && m.left + m.width <= rect.w + EPS
                        && [ink.left, ink.top, ink.right, ink.bottom]
                            .iter()
                            .all(|&overhang| overhang <= EPS),
                    "Transfer copy clipped at {WIDTH}x{HEIGHT}: {expected}: {m:?} {ink:?}"
                );
            }
        }
        unsafe {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .expect("headless WIC");
            render_scene_to_bitmap(&mut d2d, &wic, &scene, WIDTH, HEIGHT)
                .expect("render production Transfer scene in memory");
        }
    }

    struct ComOwned;

    impl Drop for ComOwned {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    fn init_com() -> ComOwned {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .expect("initialize COM");
        }
        ComOwned
    }

    #[test]
    fn compact_appmove_observed_size_qualifier_is_not_trimmed() {
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;

        const QUALIFIER: &str = "مرصود بالمجلد";
        let mut state = AppState::demo_preview("اختبار صناعي".into(), false);
        state.tab = ActiveTab::AppMove;
        state.app_subtab = crate::state::AppSubTab::Move;
        state.apps.truncate(1);
        state.apps[0].size_bytes = 4096;
        state.apps[0].size_origin = fadda_mover::AppSizeOrigin::ObservedFolder;
        let scene = build_scene(&state, 640.0, 720.0, None, None);
        let (rect, key) = scene
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    size,
                    weight,
                    rtl,
                    align,
                    valign,
                    wrap,
                    ..
                } if text == QUALIFIER => Some((
                    *rect,
                    TextFormatKey {
                        size_tenths: (*size * 10.0).round() as u32,
                        weight: *weight,
                        rtl: *rtl,
                        align: *align,
                        valign: *valign,
                        wrap: *wrap,
                    },
                )),
                _ => None,
            })
            .expect("observed folder size must have a qualifier");
        assert!(key.rtl && !key.wrap);
        assert!(scene.content_viewport.contains(rect.x, rect.y));
        assert!(scene.content_viewport.contains(rect.right(), rect.bottom()));

        let _com = init_com();
        let mut d2d = D2dResources::new().expect("headless renderer");
        let format = d2d.text_format(key).expect("production AppMove format");
        unsafe {
            let text = to_utf16(QUALIFIER);
            let layout = d2d
                .dwrite_factory
                .CreateTextLayout(&text, &format, rect.w, rect.h)
                .expect("AppMove qualifier text layout");
            let mut line = [DWRITE_LINE_METRICS::default()];
            let mut count = 0;
            layout
                .GetLineMetrics(Some(&mut line), &mut count)
                .expect("AppMove qualifier fits on one text line");
            assert_eq!(count, 1);
            assert!(
                !line[0].isTrimmed.as_bool(),
                "AppMove must not hide the observed-size qualifier"
            );
            assert_eq!(line[0].length as usize, text.len());
        }
    }

    #[test]
    fn compact_cleaner_unmeasured_usage_caption_fits_without_trimming() {
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;

        const CAPTION: &str = "الاستخدام غير مقاس";
        const EPS: f32 = 0.75;
        let mut state = AppState::demo_preview("اختبار صناعي".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.drives.truncate(1);
        let scene = build_scene(&state, 640.0, 460.0, None, None);
        let (rect, key) = scene
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    size,
                    weight,
                    rtl: true,
                    align,
                    valign,
                    wrap: false,
                    ..
                } if text == CAPTION => Some((
                    *rect,
                    TextFormatKey {
                        size_tenths: (*size * 10.0).round() as u32,
                        weight: *weight,
                        rtl: true,
                        align: *align,
                        valign: *valign,
                        wrap: false,
                    },
                )),
                _ => None,
            })
            .expect("static Arabic unknown-usage caption");
        assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("headless DirectWrite resources");
        let format = d2d
            .text_format(key)
            .expect("production capacity caption format");
        let utf16 = to_utf16(CAPTION);
        unsafe {
            let layout = d2d
                .dwrite_factory
                .CreateTextLayout(&utf16, &format, rect.w, rect.h)
                .expect("capacity caption text layout");
            let mut line = [DWRITE_LINE_METRICS::default()];
            let mut count = 0;
            layout.GetLineMetrics(Some(&mut line), &mut count).unwrap();
            assert_eq!(count, 1);
            assert_eq!(line[0].length as usize, utf16.len());
            assert!(!line[0].isTrimmed.as_bool());
            let ink = layout.GetOverhangMetrics().expect("capacity caption ink");
            assert!(
                [ink.left, ink.top, ink.right, ink.bottom]
                    .iter()
                    .all(|edge| *edge <= EPS),
                "640-DIP caption ink outside {rect:?}: {ink:?}"
            );
        }
    }

    #[test]
    fn compact_nested_cleaner_tree_keeps_the_not_disk_usage_qualifier() {
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;

        const SCOPE: &str = "الحجم الظاهر للملفات المفهرسة، مش استخدام القرص";
        const EPS: f32 = 0.75;
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_drive = "G".into();
        state.cleaner_subtab = CleanerSubTab::Tree;
        state.drives.retain(|drive| drive.letter == "G");
        state.inventory = Some(fadda_core::DriveInventoryReport {
            drive_letter: "G".into(),
            total_files: 2,
            total_dirs: 1,
            total_bytes: 4096,
            ..Default::default()
        });
        state.tree_stack.push((42, "ليلى".into()));

        let scope_run = |scene: &Scene| {
            scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        size,
                        weight,
                        rtl,
                        align,
                        valign,
                        wrap,
                        ..
                    } if text == SCOPE => Some((
                        *rect,
                        TextFormatKey {
                            size_tenths: (*size * 10.0).round() as u32,
                            weight: *weight,
                            rtl: *rtl,
                            align: *align,
                            valign: *valign,
                            wrap: *wrap,
                        },
                    )),
                    _ => None,
                })
                .expect("actual Tree qualifier")
        };
        let initial = build_scene(&state, 640.0, 720.0, None, None);
        let (initial_rect, _) = scope_run(&initial);
        let scroll = (initial_rect.bottom() + 8.0 - initial.content_viewport.bottom())
            .clamp(0.0, initial.max_scroll);
        state.set_current_scroll(scroll);
        let scene = build_scene(&state, 640.0, 720.0, None, None);
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, rtl: false, .. } if text == r"G:\ليلى\"
        )));
        let (rect, key) = scope_run(&scene);
        assert!(key.rtl && key.wrap);
        assert!(rect.w >= 324.0 && rect.h >= 40.0);
        assert_eq!(scene.content_viewport.intersect(rect), Some(rect));

        let _com = init_com();
        let mut d2d = D2dResources::new().expect("headless DirectWrite resources");
        let format = d2d
            .text_format(key)
            .expect("production Tree qualifier format");
        let utf16 = to_utf16(SCOPE);
        unsafe {
            let layout = d2d
                .dwrite_factory
                .CreateTextLayout(&utf16, &format, rect.w, rect.h)
                .expect("Tree qualifier text layout");
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout
                .GetMetrics(&mut metrics)
                .expect("Tree qualifier metrics");
            assert!(
                (1..=2).contains(&metrics.lineCount),
                "compact Tree qualifier should use at most two lines: {metrics:?}"
            );
            let mut lines = vec![DWRITE_LINE_METRICS::default(); metrics.lineCount as usize];
            let mut count = 0;
            layout
                .GetLineMetrics(Some(&mut lines), &mut count)
                .expect("Tree qualifier line metrics");
            assert_eq!(count, metrics.lineCount);
            assert_eq!(
                lines.iter().map(|line| line.length as usize).sum::<usize>(),
                utf16.len()
            );
            let ink = layout.GetOverhangMetrics().expect("Tree qualifier ink");
            assert!(
                lines.iter().all(|line| !line.isTrimmed.as_bool())
                    && metrics.left >= -EPS
                    && metrics.left + metrics.width <= rect.w + EPS
                    && metrics.top >= -EPS
                    && metrics.top + metrics.height <= rect.h + EPS
                    && [ink.left, ink.top, ink.right, ink.bottom]
                        .iter()
                        .all(|edge| *edge <= EPS),
                "nested Tree clipped its scope at 640 DIP, risking loss of the disk-usage caveat: \
                 {rect:?} {metrics:?} {ink:?} {lines:?}"
            );
        }
    }

    fn compact_safe_confirmation_fixture() -> AppState {
        use crate::state::CleanupSelection;

        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), false);
        state.cleaner_drive = "G".into();
        state.drives.retain(|drive| drive.letter == "G");
        state.pending_clean = Some(CleanupSelection {
            scan_id: 73,
            drive: "G".into(),
            paths: vec![r"G:\Sandbox\synthetic-sparse.bin".into()],
            estimated_bytes: 8 * 1024 * 1024 * 1024,
        });
        let initial = build_scene(&state, 640.0, 460.0, None, None);
        let confirm = initial
            .keyboard_target(&UiAction::ConfirmClean)
            .expect("explicit confirm target")
            .rect;
        state.set_current_scroll(
            (confirm.bottom() + 8.0 - initial.content_viewport.bottom())
                .clamp(0.0, initial.max_scroll),
        );
        state
    }

    #[test]
    fn compact_safe_confirmation_scope_and_caveat_fit_in_directwrite() {
        const SCOPE: &str = "1 عنصر من G للحجر فقط • الحجم المنطقي: 8.00 GB";
        const CAVEAT: &str = "يشمل محتويات المجلد. مش مساحة مضمونة.";
        let state = compact_safe_confirmation_fixture();
        let scene = build_scene(&state, 640.0, 460.0, None, None);
        assert_receipt_text_fits(
            &scene,
            "Safe Cleaner confirmation",
            &[(SCOPE, true), (CAVEAT, true)],
        );
    }

    #[test]
    fn compact_safe_confirmation_focus_ring_has_raster_contrast() {
        const W: u32 = 640;
        const H: u32 = 460;
        const STRIDE: usize = W as usize * 4;

        fn luminance(p: &[u8]) -> f64 {
            // Samples must be opaque, so premultiplied BGR values are the rendered colors.
            let linear = |v: u8| {
                let c = f64::from(v) / 255.0;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(p[2]) + 0.7152 * linear(p[1]) + 0.0722 * linear(p[0])
        }

        let _com = init_com();
        let mut d2d = D2dResources::new().expect("native Direct2D resources");
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .expect("headless WIC");
        let mut pixels = |scene: &Scene| {
            let mut bgra = vec![0; STRIDE * H as usize];
            unsafe {
                render_scene_to_bitmap(&mut d2d, &wic, scene, W, H)
                    .expect("render the production confirmation scene")
                    .CopyPixels(core::ptr::null(), STRIDE as u32, &mut bgra)
                    .expect("read synthetic confirmation pixels");
            }
            bgra
        };
        let mut state = compact_safe_confirmation_fixture();
        let action = UiAction::ConfirmClean;
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for (hovered, pressed) in [(false, false), (true, false), (true, true)] {
                let mut scene = build_scene(
                    &state,
                    W as f32,
                    H as f32,
                    hovered.then_some(&action),
                    pressed.then_some(&action),
                );
                let button = scene.keyboard_target(&action).expect("Confirm target").rect;
                assert_eq!(scene.content_viewport.intersect(button), Some(button));
                assert_eq!((button.w, button.h), (96.0, 34.0));
                let unfocused = pixels(&scene);
                let overlay = scene
                    .keyboard_focus_overlay(&action, theme)
                    .expect("Confirm focus overlay");
                scene.cmds.push(DrawCmd::PushClip(scene.content_viewport));
                scene.cmds.push(overlay);
                scene.cmds.push(DrawCmd::PopClip);
                let focused = pixels(&scene);

                // At 96 DPI the visible straight band is y+2..y+5: the 2-DIP
                // overlay inset plus the renderer's 3-DIP inward stroke.
                // Sample two whole pixel rows away from rounded corners.
                let y0 = (button.y + 2.0).ceil() as usize;
                let x0 = (button.x + button.w / 2.0).floor() as usize - 4;
                for y in y0..y0 + 2 {
                    for x in x0..x0 + 8 {
                        let offset = y * STRIDE + x * 4;
                        let before = &unfocused[offset..offset + 4];
                        let after = &focused[offset..offset + 4];
                        assert_eq!((before[3], after[3]), (255, 255));
                        assert!(
                            before[1] > before[0].max(before[2]),
                            "unfocused sample at {x},{y} must be green button fill: {before:?}"
                        );
                        let ratio = (luminance(after) + 0.05) / (luminance(before) + 0.05);
                        assert!(
                            after[..3].iter().all(|&channel| channel >= 250) && ratio >= 3.0,
                            "{theme:?} hovered={hovered} pressed={pressed} ring {x},{y}: {before:?} → {after:?}, {ratio:.2}:1"
                        );
                    }
                }
                // The paint overlay does not recolor the face of the button.
                let cy = (button.y + button.h / 2.0).floor() as usize;
                let center = cy * STRIDE + (x0 + 4) * 4;
                assert_eq!(&focused[center..center + 4], &unfocused[center..center + 4]);
            }
        }
    }

    fn assert_receipt_text_fits(scene: &Scene, receipt: &str, runs: &[(&str, bool)]) {
        assert_ordered_text_fits(scene, receipt, runs, true);
    }

    fn assert_ordered_text_fits(
        scene: &Scene,
        context: &str,
        runs: &[(&str, bool)],
        expected_wrap: bool,
    ) {
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;
        const EPS: f32 = 0.75;
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("native DirectWrite resources");
        let mut previous_bottom = 0.0f32;

        for &(expected, expected_rtl) in runs {
            let (rect, key) = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        size,
                        weight,
                        rtl,
                        align,
                        valign,
                        wrap,
                        ..
                    } if text == expected && *rtl == expected_rtl && *wrap == expected_wrap => {
                        Some((
                            *rect,
                            TextFormatKey {
                                size_tenths: (*size * 10.0).round() as u32,
                                weight: *weight,
                                rtl: *rtl,
                                align: *align,
                                valign: *valign,
                                wrap: *wrap,
                            },
                        ))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{context} missing distinct text: {expected}"));
            assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
            assert!(rect.y >= previous_bottom);
            previous_bottom = rect.bottom();
            let format = d2d.text_format(key).expect("production receipt format");
            unsafe {
                let text = to_utf16(expected);
                let layout = d2d
                    .dwrite_factory
                    .CreateTextLayout(&text, &format, rect.w, rect.h)
                    .expect("production receipt layout");
                let mut m = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut m).expect("receipt text metrics");
                assert!(m.lineCount > 0);
                if !expected_wrap {
                    assert_eq!(m.lineCount, 1, "{context}: {expected}");
                }
                let mut lines = vec![DWRITE_LINE_METRICS::default(); m.lineCount as usize];
                let mut actual_line_count = 0;
                layout
                    .GetLineMetrics(Some(&mut lines), &mut actual_line_count)
                    .expect("receipt line metrics");
                assert_eq!(actual_line_count, m.lineCount);
                assert_eq!(
                    lines.iter().map(|line| line.length as usize).sum::<usize>(),
                    text.len()
                );
                let ink = layout.GetOverhangMetrics().expect("receipt ink metrics");
                assert!(
                    lines.iter().all(|line| !line.isTrimmed.as_bool())
                        && m.top >= -EPS
                        && m.top + m.height <= rect.h + EPS
                        && m.left >= -EPS
                        && m.left + m.width <= rect.w + EPS
                        && [ink.left, ink.top, ink.right, ink.bottom]
                            .iter()
                            .all(|edge| *edge <= EPS),
                    "{context} text overflows {}×{} DIP: {expected}: {m:?} {ink:?} {lines:?}",
                    rect.w,
                    rect.h,
                );
            }
        }
    }

    #[test]
    fn compact_data_rescue_source_title_fits_one_untrimmed_rtl_line() {
        use crate::state::TransferSubTab;
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;

        const TITLE: &str = "اختار قرص موصّل وافحصه";
        const EPS: f32 = 0.75;
        let mut state = AppState::new("اختبار صناعي".into(), false, false, false);
        let template = AppState::demo_preview("اختبار صناعي".into(), false).drives[0].clone();
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::DataRescue;
        state.rescue_source_drive = "E".into();
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("native DirectWrite resources");
        let title = to_utf16(TITLE);
        for drive_count in [6, 7] {
            state.drives = ('C'..='I')
                .take(drive_count)
                .map(|letter| {
                    let mut drive = template.clone();
                    drive.letter = letter.to_string();
                    drive
                })
                .collect();
            let scene = build_scene(&state, 640.0, 460.0, None, None);
            let (rect, key) = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        size,
                        weight,
                        rtl: true,
                        align: TextAlign::Right,
                        valign,
                        wrap: false,
                        ..
                    } if text == TITLE => Some((
                        *rect,
                        TextFormatKey {
                            size_tenths: (*size * 10.0).round() as u32,
                            weight: *weight,
                            rtl: true,
                            align: TextAlign::Right,
                            valign: *valign,
                            wrap: false,
                        },
                    )),
                    _ => None,
                })
                .expect("distinct Arabic Data Rescue source title");
            assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
            assert!(scene.hits.iter().all(|hit| {
                !matches!(
                    hit.action,
                    UiAction::ScanOfflineDrive | UiAction::SelectRescueSourceDrive(_)
                ) || rect.intersect(hit.rect).is_none()
            }));

            let format = d2d
                .text_format(key)
                .expect("production source title format");
            unsafe {
                let layout = d2d
                    .dwrite_factory
                    .CreateTextLayout(&title, &format, rect.w, rect.h)
                    .expect("production source title layout");
                let mut m = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut m).expect("title metrics");
                let mut lines = [DWRITE_LINE_METRICS::default()];
                let mut count = 0;
                layout
                    .GetLineMetrics(Some(&mut lines), &mut count)
                    .expect("title fits on one line");
                assert_eq!((m.lineCount, count), (1, 1));
                assert_eq!(lines[0].length as usize, title.len());
                let ink = layout.GetOverhangMetrics().expect("title ink metrics");
                assert!(
                    !lines[0].isTrimmed.as_bool()
                        && m.top >= -EPS
                        && m.top + m.height <= rect.h + EPS
                        && m.left >= -EPS
                        && m.left + m.width <= rect.w + EPS
                        && [ink.left, ink.top, ink.right, ink.bottom]
                            .iter()
                            .all(|edge| *edge <= EPS),
                    "Data Rescue title overflows at compact size with {drive_count} drives: {rect:?} {m:?} {ink:?}"
                );
            }
        }
    }

    #[test]
    fn compact_data_rescue_receipt_and_arabic_destination_fit_separately() {
        use crate::state::TransferSubTab;

        const SUMMARY: &str = "اتنسخ المحتوى الأساسي لـ 1 ملف عادي. ممكن تكون فيه عناصر اتخطّت.";
        let destination = Path::new(fadda_mover::RESCUE_DESTINATION_ROOT)
            .join("أحمد عبد الرحمن")
            .join("Documents");
        let target = destination.to_string_lossy().into_owned();
        let mut state = AppState::new("اختبار صناعي".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::DataRescue;
        state.apply_event(WorkerEvent::RescueDone(Ok(fadda_mover::RescueOutcome {
            copied_files: 1,
            copied_bytes: 19,
            dest_path: destination,
            message_ar: format!("{SUMMARY} الحفظ: {target}"),
        })));
        let scene = build_scene(&state, 640.0, 720.0, None, None);
        assert_receipt_text_fits(
            &scene,
            "Data Rescue",
            &[(SUMMARY, true), (target.as_str(), false)],
        );
    }

    #[test]
    fn compact_archive_destination_confirmation_cta_fits_one_untrimmed_rtl_line() {
        use crate::state::archive_test_drive;

        const CTA: &str = "اعتمد قرص الأرشيف";
        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_loaded = true;
        state.appmove_target_drive = "H".into();
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("H")],
            false,
        );
        assert_eq!(state.archive_suggested_target(), Some("H"));
        assert!(state.archive_reviewed_target().is_none());

        let scene = build_scene(&state, 640.0, 460.0, None, None);
        let confirm = UiAction::ConfirmArchiveTarget("H".into());
        let button = scene
            .hits
            .iter()
            .find(|hit| hit.action == confirm)
            .expect("pre-confirmation action")
            .rect;
        assert_eq!((button.w, button.h), (160.0, 36.0));
        assert_eq!(scene.content_viewport.intersect(button), Some(button));
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::Text { text, rect, rtl: true, wrap: false, .. }
                if text == CTA && *rect == Rect::new(button.x + 8.0, button.y, 144.0, button.h)
        )));
        assert!(!scene
            .hits
            .iter()
            .any(|hit| matches!(&hit.action, UiAction::CreatePersonalBackup(_))));
        assert_ordered_text_fits(&scene, "Archive drive approval", &[(CTA, true)], false);
    }

    #[test]
    fn compact_archive_restore_actual_destination_and_unread_output_caveat_fit() {
        const DEST: &str = r"H:\Restored Files\مشروع محلي\Documents\Archive checkpoint";
        const UNREAD: &str = "الناتج ما اتقراش تاني.";
        let mut state = AppState::new(r"G:\FaddaData".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.apply_event(WorkerEvent::BackupRestored {
            outcome: fadda_mover::BackupOutcome {
                archive_path: PathBuf::from(DEST),
                files_processed: 2,
                total_bytes: 16,
                message_ar: "synthetic receipt; no filesystem activity".into(),
            },
            backups: vec![],
        });
        let scene = build_scene(&state, 640.0, 460.0, None, None);
        assert_receipt_text_fits(&scene, "Archive restore", &[(UNREAD, true), (DEST, false)]);
    }

    #[test]
    fn synthetic_small_overview_renders_offscreen_without_any_native_scan() {
        let _com = init_com();
        unsafe {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .expect("headless WIC");
            let mut d2d = D2dResources::new().expect("headless Direct2D + DirectWrite");
            let stride = OVERVIEW_DEMO_W as usize * 4;
            for (filename, scene) in synthetic_overview_scenes() {
                let offered = filename == "demo-overview-offered-small.png";
                assert!(scene.cmds.iter().any(|c| matches!(
                    c, DrawCmd::Text { text, rtl: false, .. } if text == r"C:\Users\ليلى"
                )));
                let expected = if offered {
                    "2 موضع غير مُقيّم"
                } else {
                    "لم تُرصد ملاحظات ضمن الحدود دي"
                };
                let observed_row = scene.cmds.iter().any(|cmd| {
                    matches!(
                        cmd, DrawCmd::Text { text, .. } if text.contains("حجم منطقي مرصود:")
                    )
                });
                assert_eq!(observed_row, offered);
                assert!(scene.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text, .. } if text.contains("وصلنا لحد الفحص قبل النهاية")
                )));
                let status = scene
                    .cmds
                    .iter()
                    .find_map(|c| match c {
                        DrawCmd::Text {
                            text,
                            rect,
                            rtl: true,
                            ..
                        } if text.contains(expected) => Some(rect),
                        _ => None,
                    })
                    .expect("Arabic status line");
                assert!(
                    status.y >= 0.0 && status.bottom() <= scene.content_viewport.bottom(),
                    "advisory status must fit in the small visible frame"
                );
                assert!(!scene.hits.iter().any(|h| matches!(
                    h.action,
                    UiAction::ElevateAdmin
                        | UiAction::RunAnalyze
                        | UiAction::ConfirmClean
                        | UiAction::QuarantineSelectedSmart
                        | UiAction::QuarantineTreePath(_)
                )));

                let bitmap = render_scene_to_bitmap(
                    &mut d2d,
                    &wic,
                    &scene,
                    OVERVIEW_DEMO_W,
                    OVERVIEW_DEMO_H,
                )
                .expect("render synthetic scene");
                let mut pixels = vec![0u8; stride * OVERVIEW_DEMO_H as usize];
                bitmap
                    .CopyPixels(core::ptr::null(), stride as u32, &mut pixels)
                    .expect("read memory bitmap");
                assert_eq!(pixels[3], 255);
                assert_ne!(
                    &pixels[..4],
                    &pixels[stride - 4..stride],
                    "distinct canvas and navigation rail"
                );

                // Make sure the status region was not just painted as a flat rectangle.
                // Glyph shaping is reviewed in the PNGs rather than by a brittle pixel hash.
                let x = status.x.ceil() as usize;
                let y = status.y.ceil() as usize;
                let right = status.right().floor() as usize;
                let bottom = status.bottom().floor() as usize;
                let start = y * stride + x * 4;
                assert!(
                    (y..bottom).any(|row| {
                        let line = row * stride;
                        pixels[line + x * 4..line + right * 4]
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .any(|pixel| pixel != &pixels[start..start + 4])
                    }),
                    "status area includes rendered text"
                );
            }
        }
    }
}
