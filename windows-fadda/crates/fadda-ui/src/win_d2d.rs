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
    build_scene, AppMoveEvidenceKey, Color, DrawCmd, IconKind, Rect, RescueEvidenceKey, Scene,
    SmartEvidenceKey, TextAlign, TextWeight, TreeEvidenceKey, UiAction, VAlign,
};
use crate::profile_advisory::{
    AdvisoryCompletion, AdvisoryError, AdvisoryReport, ObservationRule, ProfileObservation,
};
use crate::startup_placement::{fit_startup_window, StartupWorkArea};
use crate::state::{
    spawn_desktop_worker, ActiveTab, AppState, ArchivePathCommand, ArchivePathRow, CleanerSubTab,
    DesktopGuiBackend, DesktopWorkerMessage, RecoveryTextAction, RecoveryTextCommand, StatusBanner,
    StatusTone, ThemeMode, UndeleteActivity, WorkerCmd, WorkerEvent,
};
use std::collections::HashMap;
use std::ffi::{c_void, OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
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
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromWindow, UpdateWindow,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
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
    WM_APP, WM_CAPTURECHANGED, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO,
    WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCCREATE, WM_PAINT, WM_SETCURSOR, WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_EX_APPWINDOW,
    WS_OVERLAPPEDWINDOW,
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
    ) {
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

// Private, opt-in timing evidence only. It records no file paths, no drive names,
// and does not assert completeness or permission to remove a recommendation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReviewTraceStatus {
    Pending,
    QueueFailed,
    ReturnedRows,
    ReturnedEmpty,
    Rejected,
    WorkerDisconnected,
    RepeatedAcceptedResult,
}

struct ReviewTiming {
    // Correlation stays within WindowHost and is not exported.
    scan_id: u64,
    origin: std::time::Instant,
    ready_ns: Option<u128>,
    accepted_ns: Option<u128>,
    first_selectable_draw_ns: Option<u128>,
    last_observed_ns: Option<u128>,
    clock_valid: bool,
    retired_for_rescan: bool,
    status: ReviewTraceStatus,
}

impl ReviewTiming {
    fn new(scan_id: u64, origin: std::time::Instant, enqueued: bool) -> Self {
        Self {
            scan_id,
            origin,
            ready_ns: None,
            accepted_ns: None,
            first_selectable_draw_ns: None,
            last_observed_ns: None,
            clock_valid: true,
            retired_for_rescan: false,
            status: if enqueued {
                ReviewTraceStatus::Pending
            } else {
                ReviewTraceStatus::QueueFailed
            },
        }
    }

    fn observe(&mut self, now: std::time::Instant) -> Option<u128> {
        if !self.clock_valid {
            return None;
        }
        let elapsed = now
            .checked_duration_since(self.origin)
            .map(|d| d.as_nanos());
        let Some(ns) = elapsed else {
            self.clock_valid = false;
            return None;
        };
        if self.last_observed_ns.is_some_and(|last| ns < last) {
            self.clock_valid = false;
            return None;
        }
        self.last_observed_ns = Some(ns);
        Some(ns)
    }

    fn returned(
        &mut self,
        ready_at: Option<std::time::Instant>,
        accepted: bool,
        has_rows: bool,
        observed_at: std::time::Instant,
    ) {
        if self.status != ReviewTraceStatus::Pending {
            // A result was admitted after the diagnostic already left Pending.
            // Do not retain timings from a different accepted projection.
            if accepted {
                self.status = ReviewTraceStatus::RepeatedAcceptedResult;
                self.ready_ns = None;
                self.accepted_ns = None;
                self.first_selectable_draw_ns = None;
                self.last_observed_ns = None;
            }
            return;
        }
        self.ready_ns = ready_at.and_then(|t| self.observe(t));
        if accepted {
            self.accepted_ns = self.observe(observed_at);
            self.status = if has_rows {
                ReviewTraceStatus::ReturnedRows
            } else {
                ReviewTraceStatus::ReturnedEmpty
            };
        } else {
            self.status = ReviewTraceStatus::Rejected;
        }
    }

    fn selectable_draw(&mut self, now: std::time::Instant) {
        if self.status == ReviewTraceStatus::ReturnedRows && self.first_selectable_draw_ns.is_none()
        {
            self.first_selectable_draw_ns = self.observe(now);
        }
    }
}

// Scroll extents are inert numeric continuation data, never pointer authority.
#[derive(Debug, Clone, Copy, PartialEq)]
enum PointerScrollContinuation {
    Wheel { max_scroll: f32 },
    Drag { max_scroll: f32, travel: f32 },
}

impl PointerScrollContinuation {
    fn max_scroll(self) -> f32 {
        match self {
            Self::Wheel { max_scroll } | Self::Drag { max_scroll, .. } => max_scroll,
        }
    }
}

struct WindowHost {
    hwnd: HWND,
    dpi: u32,
    width_dip: f32,
    height_dip: f32,
    state: AppState,
    cmd_tx: Sender<WorkerCmd>,
    evt_rx: Receiver<DesktopWorkerMessage>,
    capture_review_timing: bool,
    review_timing: Option<ReviewTiming>,
    prior_review_timing: Option<ReviewTiming>,
    d2d: D2dResources,
    render_target: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    last_scene: Option<Scene>,
    hovered: Option<UiAction>,
    pressed: Option<UiAction>,
    keyboard_focus: Option<UiAction>,
    smart_evidence_focus: Option<SmartEvidenceKey>,
    tree_evidence_focus: Option<TreeEvidenceKey>,
    rescue_evidence_focus: Option<RescueEvidenceKey>,
    appmove_evidence_focus: Option<AppMoveEvidenceKey>,
    #[cfg(test)]
    mock_undelete_picker: Option<MockUndeletePicker>,
    #[cfg(test)]
    invalidation_requests: std::cell::Cell<usize>,
    tracking_mouse: bool,
    dragging_scrollbar: bool,
    scroll_continuation: Option<PointerScrollContinuation>,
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
        #[cfg(test)]
        self.invalidation_requests
            .set(self.invalidation_requests.get().saturating_add(1));
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, BOOL(0));
        }
    }

    // A scrolling gesture can retain numerical extent, never an old hit map.
    fn retire_pointer_hits(&mut self) {
        self.last_scene = None;
        self.pressed = None;
        self.hovered = None;
    }

    // A state, size, or paint change also invalidates the gesture extent.
    // Logical keyboard focus remains under its existing policy.
    fn retire_pointer_scene(&mut self) {
        self.retire_pointer_hits();
        self.dragging_scrollbar = false;
        self.scroll_continuation = None;
        // The existing button-up path releases native capture. No retired
        // pointer latch can dispatch while that release is pending.
    }

    fn retire_evidence_focus(&mut self) -> bool {
        let smart = self.smart_evidence_focus.take().is_some();
        let tree = self.tree_evidence_focus.take().is_some();
        let rescue = self.rescue_evidence_focus.take().is_some();
        let appmove = self.appmove_evidence_focus.take().is_some();
        smart || tree || rescue || appmove
    }

    fn publish_pointer_scene(&mut self, drawn: Option<Scene>) {
        if let Some(mut scene) = drawn {
            if self.dragging_scrollbar {
                if let Some(sb) = &scene.scrollbar {
                    self.scroll_continuation = Some(PointerScrollContinuation::Drag {
                        max_scroll: sb.max_scroll,
                        travel: (sb.track.h - sb.thumb.h).max(1.0),
                    });
                    self.retire_pointer_hits();
                    return;
                }
                // The newly painted page no longer has a scrollbar.
                self.retire_pointer_scene();
            }
            self.scroll_continuation = None;
            drop(std::mem::take(&mut scene.cmds));
            self.last_scene = Some(scene);
        } else {
            self.retire_evidence_focus();
            self.retire_pointer_scene();
        }
    }

    fn begin_scrollbar_drag(&mut self, y: f32, max_scroll: f32, travel: f32) {
        self.retire_evidence_focus();
        self.retire_pointer_scene();
        self.dragging_scrollbar = true;
        self.drag_start_y = y;
        self.drag_start_scroll = self.state.current_scroll();
        self.scroll_continuation = Some(PointerScrollContinuation::Drag { max_scroll, travel });
    }

    fn drag_scrollbar_to(&mut self, y: f32) {
        if let Some(PointerScrollContinuation::Drag { max_scroll, travel }) =
            self.scroll_continuation
        {
            let dy = y - self.drag_start_y;
            let next = (self.drag_start_scroll + (dy / travel) * max_scroll).clamp(0.0, max_scroll);
            self.state.set_current_scroll(next);
            self.retire_pointer_hits();
            self.invalidate();
        }
    }

    fn finish_scrollbar_drag(&mut self) {
        self.retire_pointer_scene();
        // Drag paint deliberately withheld hits. A final paint must publish
        // the current frame even if the last drag move was already drawn.
        self.invalidate();
    }

    fn pointer_capture_lost(&mut self) {
        if self.dragging_scrollbar || self.pressed.is_some() {
            self.retire_pointer_scene();
            self.invalidate();
        }
    }

    // A synthetic test can exercise the exact scene preparation without
    // opening a window or calling BeginDraw/EndDraw.
    fn prepare_paint_scene(&mut self) -> Scene {
        self.retire_stale_recovery_text_focus();
        let mut scene = build_scene(
            &self.state,
            self.width_dip,
            self.height_dip,
            self.hovered.as_ref(),
            self.pressed.as_ref(),
        );
        if self.state.current_scroll() > scene.max_scroll {
            self.state.set_current_scroll(scene.max_scroll);
            if scene.scroll_offset != self.state.current_scroll() {
                // Home/Overview already clamp in build_scene; other routes may
                // still describe the old offset after the state was clamped.
                scene = build_scene(
                    &self.state,
                    self.width_dip,
                    self.height_dip,
                    self.hovered.as_ref(),
                    self.pressed.as_ref(),
                );
            }
        }
        self.retire_missing_recovery_preview_focus(&scene);
        let overlay = if let Some(key) = self.smart_evidence_focus.as_ref() {
            let overlay = scene.smart_evidence_overlay(key, self.state.theme);
            if overlay.is_none() {
                self.smart_evidence_focus = None;
            }
            overlay
        } else if let Some(key) = self.tree_evidence_focus.as_ref() {
            let overlay = scene.tree_evidence_overlay(key, self.state.theme);
            if overlay.is_none() {
                self.tree_evidence_focus = None;
            }
            overlay
        } else if let Some(key) = self.rescue_evidence_focus.as_ref() {
            let overlay = scene.rescue_evidence_overlay(key, self.state.theme);
            if overlay.is_none() {
                self.rescue_evidence_focus = None;
            }
            overlay
        } else if let Some(key) = self.appmove_evidence_focus.as_ref() {
            let overlay = scene.appmove_evidence_overlay(key, self.state.theme);
            if overlay.is_none() {
                self.appmove_evidence_focus = None;
            }
            overlay
        } else {
            self.keyboard_focus
                .as_ref()
                .and_then(|focus| scene.keyboard_focus_overlay(focus, self.state.theme))
        };
        if let Some(overlay) = overlay {
            scene.cmds.push(DrawCmd::PushClip(scene.content_viewport));
            scene.cmds.push(overlay);
            scene.cmds.push(DrawCmd::PopClip);
        }
        scene
    }

    fn matching_pointer_release(
        &self,
        pressed: Option<UiAction>,
        x: f32,
        y: f32,
    ) -> Option<UiAction> {
        let pressed = pressed?;
        (self.last_scene.as_ref()?.hit_test(x, y) == Some(&pressed)).then_some(pressed)
    }

    fn px_to_dip(&self, px: i32) -> f32 {
        (px as f32) * 96.0 / (self.dpi.max(96) as f32)
    }

    fn on_paint(&mut self) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(self.hwnd, &mut ps);

            if self.ensure_render_target().is_ok() {
                let scene = self.prepare_paint_scene();

                let mut recreate = false;
                let mut draw_ok = false;
                if let (Some(rt), Some(brush)) = (&self.render_target, &self.brush) {
                    rt.BeginDraw();
                    self.d2d.render_scene(rt, brush, &scene);
                    match rt.EndDraw(None, None) {
                        Ok(()) => draw_ok = true,
                        Err(err) => {
                            if err.code() == D2DERR_RECREATE_TARGET {
                                recreate = true;
                            }
                        }
                    }
                }
                if draw_ok
                    && self.state.tab == ActiveTab::Cleaner
                    && self.state.cleaner_subtab == CleanerSubTab::Safe
                    && !self.state.cleaner_busy
                    && self.state.pending_clean.is_none()
                {
                    if let Some(timing) = self.review_timing.as_mut() {
                        if timing.status == ReviewTraceStatus::ReturnedRows
                            && timing.first_selectable_draw_ns.is_none()
                            && self.state.completed_clean_scan == Some(timing.scan_id)
                            && scene.hits.iter().any(|hit| {
                                let UiAction::ToggleSafeItem(idx) = &hit.action else {
                                    return false;
                                };
                                self.state.safe_page_rows().any(|(i, item)| {
                                    i == *idx && item.tier == fadda_core::VerdictTier::Safe
                                }) && scene.keyboard_target(&hit.action).is_some_and(|target| {
                                    let r = target.rect;
                                    let vp = scene.content_viewport;
                                    r.x >= vp.x
                                        && r.y >= vp.y
                                        && r.right() <= vp.right()
                                        && r.bottom() <= vp.bottom()
                                }) && scene.hit_test(
                                    hit.rect.x + hit.rect.w * 0.5,
                                    hit.rect.y + hit.rect.h * 0.5,
                                ) == Some(&hit.action)
                            })
                        {
                            timing.selectable_draw(std::time::Instant::now());
                        }
                    }
                }
                self.publish_pointer_scene(draw_ok.then_some(scene));
                if recreate {
                    self.discard_render_target();
                    self.invalidate();
                }
            } else {
                self.publish_pointer_scene(None);
            }

            let _ = EndPaint(self.hwnd, &ps);
        }
    }

    fn on_resize(&mut self, px_w: u32, px_h: u32) {
        self.retire_evidence_focus();
        self.retire_pointer_scene();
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
        self.invalidate();
    }

    fn poll_worker(&mut self) {
        let mut changed = false;
        let receive_error = loop {
            let (
                ev,
                archive_written_prefix,
                archive_stop_evidence,
                archive_preleaf_stop_evidence,
                archive_list_observation,
                archive_label_observation,
                analyze_ready_at,
            ) = match self.evt_rx.try_recv() {
                Ok(DesktopWorkerMessage::InventoryReturned(notice)) => {
                    // A phase is not an accepted result or a timing receipt.
                    changed |= self.state.apply_inventory_returned(notice);
                    continue;
                }
                Ok(DesktopWorkerMessage::Event {
                    event,
                    archive_written_prefix,
                    archive_stop_evidence,
                    analyze_ready_at,
                }) => (
                    *event,
                    archive_written_prefix,
                    archive_stop_evidence,
                    None,
                    None,
                    None,
                    analyze_ready_at,
                ),
                Ok(DesktopWorkerMessage::ArchiveListEvent {
                    event,
                    archive_written_prefix,
                    archive_stop_evidence,
                    observation,
                }) => (
                    *event,
                    archive_written_prefix,
                    archive_stop_evidence,
                    None,
                    Some(observation),
                    None,
                    None,
                ),
                Ok(DesktopWorkerMessage::ArchivePreLeafListEvent {
                    event,
                    archive_written_prefix,
                    archive_stop_evidence,
                    evidence,
                    observation,
                }) => (
                    *event,
                    archive_written_prefix,
                    archive_stop_evidence,
                    Some(evidence),
                    Some(observation),
                    None,
                    None,
                ),
                Ok(DesktopWorkerMessage::ArchiveLabelListEvent {
                    event,
                    archive_written_prefix,
                    archive_stop_evidence,
                    archive_preleaf_stop_evidence,
                    observation,
                    label_observation,
                }) => (
                    *event,
                    archive_written_prefix,
                    archive_stop_evidence,
                    archive_preleaf_stop_evidence,
                    Some(observation),
                    Some(label_observation),
                    None,
                ),
                Err(err) => break err,
            };
            // Reject ancillary terminal variants that do not belong to the
            // current native typed activity before any ordinary side effect.
            // This does not correlate separate attempts of the same type;
            // public AppState event handling remains unchanged.
            let ancillary_allowed = match &ev {
                WorkerEvent::DiskHealthLoaded(_) => {
                    matches!(
                        self.state.undelete_activity,
                        Some(UndeleteActivity::DiskHealth)
                    )
                }
                WorkerEvent::VaultSnapshotDone(_) => matches!(
                    self.state.undelete_activity,
                    Some(UndeleteActivity::VaultSnapshot)
                ),
                WorkerEvent::ByteBackupDone(_) => matches!(
                    self.state.undelete_activity,
                    Some(UndeleteActivity::ByteBackup { .. })
                ),
                _ => true,
            };
            if !ancillary_allowed {
                continue;
            }
            let timing_event = if self.review_timing.is_some() {
                match &ev {
                    WorkerEvent::Analyzed { drive, scan_id, .. } => Some((
                        *scan_id,
                        *scan_id == self.state.clean_scan_id
                            && drive.eq_ignore_ascii_case(&self.state.cleaner_drive)
                            && self
                                .state
                                .drives
                                .iter()
                                .any(|d| d.letter.eq_ignore_ascii_case(drive)),
                    )),
                    _ => None,
                }
            } else {
                None
            };
            let sync_theme = matches!(ev, WorkerEvent::Initialized { .. });
            let overview = self.state.tab == ActiveTab::Overview;
            let overview_busy = self.state.fast_overview.busy();
            let advisory_busy = self.state.profile_advisory.busy();
            let following_advisory = overview
                && advisory_busy
                && matches!(ev, WorkerEvent::ProfileAdvisory(_))
                && self.cleaner_keyboard_scene().follows_advisory_status();
            if !overview
                && self.state.tab != ActiveTab::Home
                && matches!(
                    ev,
                    WorkerEvent::Analyzed { .. }
                        | WorkerEvent::Drives(_)
                        | WorkerEvent::DeletedSafe { .. }
                )
            {
                self.keyboard_focus = None;
            }
            // A newly accepted scan may reuse a row identifier. Do not carry
            // its old Preview focus into the replacement report.
            if matches!(&ev, WorkerEvent::UndeleteScanned(_))
                && matches!(
                    self.state.undelete_activity.as_ref(),
                    Some(UndeleteActivity::Scan { .. })
                )
            {
                self.retire_recovery_preview_focus();
            }
            self.state.apply_event_with_archive_label_observation(
                ev,
                archive_written_prefix,
                archive_stop_evidence,
                archive_preleaf_stop_evidence,
                archive_list_observation,
                archive_label_observation,
            );
            if let Some((id, eligible)) = timing_event {
                if let Some(timing) = self.review_timing.as_mut().filter(|t| t.scan_id == id) {
                    let accepted = eligible && self.state.completed_clean_scan == Some(id);
                    timing.returned(
                        analyze_ready_at,
                        accepted,
                        !self.state.analyzed_items.is_empty(),
                        std::time::Instant::now(),
                    );
                }
            }
            if overview {
                if following_advisory
                    && !self.state.profile_advisory.busy()
                    && self
                        .state
                        .profile_advisory
                        .outcome()
                        .is_some_and(|result| result.as_ref().is_ok_and(|r| !r.items.is_empty()))
                {
                    if let Some(scroll) = self.cleaner_keyboard_scene().reveal_advisory_status() {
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
                            .cleaner_keyboard_scene()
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
        if receive_error == std::sync::mpsc::TryRecvError::Disconnected {
            if let Some(timing) = self.review_timing.as_mut() {
                if timing.status == ReviewTraceStatus::Pending {
                    timing.status = ReviewTraceStatus::WorkerDisconnected;
                }
            }
        }
        if receive_error == std::sync::mpsc::TryRecvError::Disconnected {
            changed |= self.state.retire_inventory_progress();
            changed |= self.state.handle_archive_refresh_disconnect();
            changed |= self.state.note_transfer_hub_disconnect();
            changed |= self.state.note_archive_source_review_disconnect();
            changed |= self.retire_evidence_focus();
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
            // A same-ID replacement report may contain different evidence.
            self.retire_evidence_focus();
            self.retire_stale_archive_reader_focus();
            self.retire_stale_recovery_text_focus();
            self.retire_stale_recovery_preview_focus();
            self.retire_pointer_scene();
            self.sync_busy_timer();
            self.invalidate();
        }
    }

    fn queue_undelete(&mut self, activity: UndeleteActivity, command: WorkerCmd) {
        debug_assert!(!self.state.undelete_busy());
        let accepted = self.cmd_tx.send(command).is_ok();
        self.state.note_undelete_enqueue(activity, accepted);
    }

    // A remembered action from a different view must not open a hidden
    // Cleaner preview or reach a current selection's mutation request.
    // This is route admission only; existing correct-route guards remain.
    fn cleaner_request_route_current(
        tab: ActiveTab,
        subtab: CleanerSubTab,
        action: &UiAction,
    ) -> bool {
        let required = match action {
            UiAction::RequestConfirmClean | UiAction::ConfirmClean => CleanerSubTab::Safe,
            UiAction::QuarantineSelectedSmart => CleanerSubTab::Smart,
            UiAction::QuarantineTreePath(_) => CleanerSubTab::Tree,
            _ => return true,
        };
        tab == ActiveTab::Cleaner && subtab == required
    }

    fn handle_action(&mut self, action: UiAction) {
        // Deny new Cleaner mutation requests while the accepted Recovery
        // request is pending, even if a stale action does not match the route.
        // This is local admission only; it cannot stop earlier queued work.
        if self.state.pending_recovery_request()
            && matches!(
                &action,
                UiAction::RequestConfirmClean
                    | UiAction::ConfirmClean
                    | UiAction::RunUndo
                    | UiAction::QuarantineSelectedSmart
                    | UiAction::QuarantineTreePath(_)
            )
        {
            return;
        }
        if !Self::cleaner_request_route_current(self.state.tab, self.state.cleaner_subtab, &action)
        {
            return;
        }
        // Retired direct Tree hits are inert even on the correct route. Refuse
        // before evidence/pointer retirement or any dispatcher side effect.
        if matches!(&action, UiAction::QuarantineTreePath(_)) {
            return;
        }
        if let UiAction::RecoveryRecordedText(reader_action) = &action {
            let retired = self.retire_stale_recovery_text_focus();
            if !self.state.can_recovery_text_action(reader_action)
                || !self
                    .cleaner_keyboard_scene()
                    .hits
                    .iter()
                    .any(|hit| hit.action == action)
            {
                if retired {
                    self.invalidate();
                }
                return;
            }
        }
        self.retire_evidence_focus();
        self.retire_pointer_scene();
        match action {
            UiAction::OpenHomeGoal(goal) => {
                // Unlike SwitchTab, opening a Home goal cannot send work.
                if self.state.open_home_goal(goal) {
                    self.keyboard_focus = None;
                    if self.state.tab == ActiveTab::Cleaner
                        && self.state.cleaner_subtab == crate::state::CleanerSubTab::Duplicates
                    {
                        let scroll = self
                            .cleaner_keyboard_scene()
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
                    self.state
                        .set_navigation_view(tab, self.state.transfer_subtab);
                    if tab == ActiveTab::AppMove && !self.state.apps_loaded && !self.state.apps_busy
                    {
                        self.state.apps_busy = true;
                        let _ = self.cmd_tx.send(WorkerCmd::DiscoverApps);
                    } else if tab == ActiveTab::Transfer
                        && !self.state.transfer_loaded
                        && !self.state.transfer_busy
                    {
                        self.state.transfer_busy = true;
                        let accepted = self.cmd_tx.send(WorkerCmd::LoadTransferHub).is_ok();
                        self.state.note_transfer_hub_send(accepted);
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
                            let scene = self.cleaner_keyboard_scene();
                            self.focus_cleaner_target(&scene, &UiAction::CancelFastOverview);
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
                        let scene = self.cleaner_keyboard_scene();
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
                        let scene = self.cleaner_keyboard_scene();
                        if started
                            && self.keyboard_focus.as_ref() == Some(&UiAction::RunProfileAdvisory)
                        {
                            self.focus_cleaner_target(&scene, &UiAction::CancelProfileAdvisory);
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
                    self.state.cleaner_drive = drv;
                    self.state.summary = None;
                    self.state.analyzed_items.clear();
                    self.state.inventory = None;
                    self.state.tree_stack.clear();
                    self.state.clear_tree_projection();
                    self.state.selected_smart_ids.clear();
                    self.state.reset_safe_selection();
                    self.state.duplicate_review.invalidate();
                    self.state.cleaner_status = None;
                }
            }
            UiAction::SetCleanerSubTab(sub) => {
                if self.state.cleaner_subtab != sub {
                    self.state.cancel_safe_preview();
                    if self.state.cleaner_subtab == crate::state::CleanerSubTab::Duplicates {
                        self.state.duplicate_review.retire_retention_intent();
                    }
                    self.state.cleaner_subtab = sub;
                    let offset = if sub == CleanerSubTab::Duplicates {
                        self.cleaner_keyboard_scene()
                            .reveal_duplicate_entry()
                            .unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    self.state.set_current_scroll(offset);
                }
            }
            UiAction::ToggleSmartFinding(id) => {
                let selectable = self
                    .state
                    .smart_display_rows()
                    .any(|finding| finding.id == id && finding.offers_manual_quarantine());
                if !self.state.selected_smart_ids.remove(&id) && selectable {
                    self.state.selected_smart_ids.insert(id);
                }
            }
            UiAction::ToggleSmartSelectAll => {
                if self.state.inventory.is_some() {
                    let eligible: Vec<_> = self
                        .state
                        .smart_display_rows()
                        .filter(|finding| finding.offers_manual_quarantine())
                        .collect();
                    let all_sel = eligible
                        .iter()
                        .all(|finding| self.state.selected_smart_ids.contains(&finding.id));
                    if all_sel {
                        self.state.selected_smart_ids.clear();
                    } else {
                        let selection = eligible
                            .into_iter()
                            .map(|finding| finding.id.clone())
                            .collect();
                        self.state.selected_smart_ids = selection;
                    }
                }
            }
            UiAction::QuarantineSelectedSmart => {
                use crate::state::SmartSelectionProjection;
                let selection = self.state.smart_selection_projection();
                if !self.state.can_submit_smart_selection(&selection) {
                    return;
                }
                let SmartSelectionProjection::Current { rows, .. } = selection else {
                    return;
                };
                let paths = rows
                    .into_iter()
                    .map(|finding| finding.path.clone())
                    .collect();
                self.state.cleaner_busy = true;
                let _ = self.cmd_tx.send(WorkerCmd::QuarantinePaths {
                    paths,
                    drive: self.state.cleaner_drive.clone(),
                });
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
            // Retire the direct Tree action, including a stale formerly
            // visible hit. Browsing remains read-only until reviewed row consent.
            UiAction::QuarantineTreePath(_) => return,
            UiAction::RunAnalyze => {
                if !self.state.cleaner_busy && !self.state.drives.is_empty() {
                    self.keyboard_focus = None;
                    let origin = self.capture_review_timing.then(std::time::Instant::now);
                    self.state.submit_clean_scan(&self.cmd_tx);
                    if let Some(origin) = origin {
                        let mut prior = self.review_timing.take();
                        if let Some(prior) = prior.as_mut() {
                            prior.retired_for_rescan = true;
                        }
                        self.prior_review_timing = prior;
                        self.review_timing = Some(ReviewTiming::new(
                            self.state.clean_scan_id,
                            origin,
                            self.state.pending_clean_scan_drive().is_some(),
                        ));
                    }
                }
            }
            UiAction::PickDuplicateFiles => {
                self.pick_duplicate_files_with(|host| pick_duplicate_files(host.hwnd));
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
            action @ UiAction::SetDuplicateRetentionIntent { .. } => {
                // Local review intent only. No worker sender, file operation or cleanup
                // selection. A newly scoped revision keeps keyboard focus on the same
                // input; the previous key cannot activate on the updated report view.
                // Rebuild current geometry rather than trusting a hit from
                // before a manual scroll. No action with a clipped identifying row.
                let visible = self
                    .cleaner_keyboard_scene()
                    .keyboard_activation(&action, false)
                    .is_some();
                if visible {
                    if let Some(next) =
                        crate::layout::apply_duplicate_retention_local(&mut self.state, &action)
                    {
                        if self.keyboard_focus.as_ref() == Some(&action) {
                            self.keyboard_focus = Some(next);
                        }
                    }
                }
            }
            UiAction::ToggleSafeItem(idx) => self.state.toggle_safe_item(idx),
            page_action @ (UiAction::SafePagePrevious | UiAction::SafePageNext) => {
                let forward = page_action == UiAction::SafePageNext;
                self.state.safe_page = if forward {
                    (self.state.safe_page + 1).min(self.state.safe_page_count() - 1)
                } else {
                    self.state.safe_page.saturating_sub(1)
                };
                self.state.expanded_item_idx = None;
                if self.keyboard_focus.as_ref() == Some(&page_action) {
                    let scene = self.cleaner_keyboard_scene();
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
                    let scene = self.cleaner_keyboard_scene();
                    self.focus_cleaner_target(&scene, &UiAction::CancelConfirmClean);
                }
            }
            UiAction::CancelConfirmClean => {
                self.state.cancel_safe_preview();
                let scene = self.cleaner_keyboard_scene();
                self.focus_cleaner_target(&scene, &UiAction::RequestConfirmClean);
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
            }
            UiAction::SetAppSubTab(sub) => {
                self.state.app_subtab = sub;
                self.state.pending_move_idx = None;
                self.state.set_current_scroll(0.0);
                if !self.state.apps_loaded && !self.state.apps_busy {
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
                if let Some(offset) = self
                    .cleaner_keyboard_scene()
                    .reveal_appmove_confirmation(idx)
                {
                    self.state.set_current_scroll(offset);
                }
            }
            UiAction::CancelMoveApp => {
                if self.state.pending_move_idx.take().is_some() {
                    self.clamp_appmove_review_scroll_after_close();
                }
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
                    let accepted = self.cmd_tx.send(WorkerCmd::LoadTransferHub).is_ok();
                    self.state.note_transfer_hub_send(accepted);
                }
            }
            UiAction::RefreshTransferHub => {
                self.state.request_transfer_hub_refresh(&self.cmd_tx);
            }
            UiAction::ReviewArchiveSourcePaths => {
                self.state.request_archive_source_paths(&self.cmd_tx);
            }
            UiAction::ArchiveSourcePathReader {
                request_id,
                row,
                page,
                command,
            } => {
                self.handle_archive_path_reader(request_id, row, page, command);
            }
            UiAction::ReviewListedArchive {
                generation,
                ordinal,
                open,
            } => {
                let action = UiAction::ReviewListedArchive {
                    generation,
                    ordinal,
                    open,
                };
                let keyboard_origin = self.keyboard_focus.as_ref() == Some(&action);
                if self
                    .state
                    .archive_list_detail_action(generation, ordinal, open)
                {
                    let replacement = UiAction::ReviewListedArchive {
                        generation,
                        ordinal,
                        open: !open,
                    };
                    let scene = self.cleaner_keyboard_scene();
                    if keyboard_origin {
                        self.focus_cleaner_target(&scene, &replacement);
                    } else if let Some(scroll) = scene.reveal_keyboard_target(&replacement) {
                        self.state.set_current_scroll(scroll);
                    }
                }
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
                if sub != self.state.undelete_subtab {
                    self.retire_recovery_preview_focus();
                    self.state.clear_undelete_preview();
                }
                self.state.undelete_subtab = sub;
                self.state.set_current_scroll(0.0);
                if sub == crate::state::UndeleteSubTab::DiskHealth
                    && !self.state.disk_health_loaded
                    && !self.state.undelete_busy()
                {
                    self.queue_undelete(UndeleteActivity::DiskHealth, WorkerCmd::RefreshDiskHealth);
                }
            }
            UiAction::SetUndeleteFilter(f) => {
                if f != self.state.undelete_filter {
                    self.retire_recovery_preview_focus();
                }
                self.state.set_undelete_filter(f);
            }
            UiAction::ToggleUndeletePreview(id) => self.toggle_recovery_preview(id),
            UiAction::RecoveryRecordedText(action) => self.handle_recovery_recorded_text(action),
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
                if !drv.eq_ignore_ascii_case(&self.state.undelete_source_drive) {
                    self.retire_recovery_preview_focus();
                }
                self.state.set_undelete_source_drive(drv);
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
                        UndeleteActivity::save_request(
                            dest_dir.clone(),
                            &self.state.undelete_source_drive,
                        ),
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
            // Retain the public action for source compatibility; no service is available.
            UiAction::ToggleLiveQuery => {}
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
        // Modal actions can pump paint messages before returning their result.
        self.retire_stale_archive_reader_focus();
        self.retire_stale_recovery_text_focus();
        self.retire_stale_recovery_preview_focus();
        self.retire_pointer_scene();
        self.sync_busy_timer();
        self.invalidate();
    }

    fn retire_stale_archive_reader_focus(&mut self) {
        if let Some(
            action @ (UiAction::ArchiveSourcePathReader { .. }
            | UiAction::ReviewListedArchive { .. }),
        ) = self.keyboard_focus.as_ref()
        {
            if !crate::layout::first_screen_read_only_key(&self.state, action) {
                self.keyboard_focus = None;
            }
        }
    }

    fn retire_recovery_preview_focus(&mut self) {
        if matches!(
            self.keyboard_focus.as_ref(),
            Some(UiAction::ToggleUndeletePreview(_))
        ) {
            self.keyboard_focus = None;
        }
    }

    fn retire_missing_recovery_preview_focus(&mut self, scene: &Scene) -> bool {
        let missing = matches!(
            self.keyboard_focus.as_ref(),
            Some(action @ UiAction::ToggleUndeletePreview(_))
                if scene.keyboard_target(action).is_none()
        );
        if missing {
            self.retire_recovery_preview_focus();
        }
        missing
    }

    fn retire_stale_recovery_preview_focus(&mut self) {
        let stale = matches!(
            self.keyboard_focus.as_ref(),
            Some(action @ UiAction::ToggleUndeletePreview(_))
                if !crate::layout::first_screen_read_only_key(&self.state, action)
        );
        if stale {
            self.retire_recovery_preview_focus();
        }
    }

    fn retire_stale_recovery_text_focus(&mut self) -> bool {
        let retired = self.state.retire_stale_recovery_text();
        let stale_focus = matches!(
            self.keyboard_focus.as_ref(),
            Some(UiAction::RecoveryRecordedText(action)) if !self.state.can_recovery_text_action(action)
        );
        if stale_focus {
            self.keyboard_focus = None;
        }
        if retired || stale_focus {
            self.retire_pointer_scene();
        }
        retired || stale_focus
    }

    fn handle_recovery_recorded_text(&mut self, action: RecoveryTextAction) {
        let keyboard_origin = matches!(
            self.keyboard_focus.as_ref(),
            Some(UiAction::RecoveryRecordedText(focus)) if self.state.can_recovery_text_action(focus)
        );
        if !self.state.apply_recovery_text_action(&action) {
            return;
        }
        let scene = self.cleaner_keyboard_scene();
        if let Some(scroll) = scene.reveal_recovery_preview_card() {
            self.state.set_current_scroll(scroll);
        }
        if keyboard_origin {
            let scene = self.cleaner_keyboard_scene();
            use RecoveryTextCommand::*;
            // At a page boundary, stay within the reading controls. Back is
            // only a fallback when no current paging control is available.
            let candidates: &[RecoveryTextCommand] = match action.command {
                Open => &[Back],
                Back => &[Open],
                Next => &[Next, Previous, First, Last, Back],
                Last => &[Last, Previous, First, Next, Back],
                Previous => &[Previous, Next, Last, First, Back],
                First => &[First, Next, Last, Previous, Back],
            };
            let target = candidates
                .iter()
                .copied()
                .filter_map(|command| {
                    self.state
                        .recovery_text_action(command)
                        .map(UiAction::RecoveryRecordedText)
                })
                .find(|target| scene.keyboard_target(target).is_some());
            if let Some(target) = target {
                self.focus_cleaner_target(&scene, &target);
            } else {
                self.keyboard_focus = None;
            }
        }
    }

    fn recovery_text_escape_action(&self) -> Option<RecoveryTextAction> {
        let Some(UiAction::RecoveryRecordedText(focus)) = self.keyboard_focus.as_ref() else {
            return None;
        };
        self.state
            .can_recovery_text_action(focus)
            .then(|| self.state.recovery_text_action(RecoveryTextCommand::Back))
            .flatten()
    }

    fn handle_archive_path_reader(
        &mut self,
        request_id: u64,
        row: ArchivePathRow,
        page: Option<usize>,
        command: ArchivePathCommand,
    ) {
        let action = UiAction::ArchiveSourcePathReader {
            request_id,
            row,
            page,
            command,
        };
        let keyboard_origin = self.keyboard_focus.as_ref() == Some(&action);
        if !self
            .state
            .archive_path_reader_action(request_id, row, page, command)
        {
            return;
        }
        let opened = command != ArchivePathCommand::Close;
        let scene = self.cleaner_keyboard_scene();
        if let Some(scroll) = scene.reveal_archive_path_reader(request_id, row, opened) {
            self.state.set_current_scroll(scroll);
        }
        if keyboard_origin {
            let scene = self.cleaner_keyboard_scene();
            let current_page = self
                .state
                .archive_path_viewer()
                .map(|viewer| viewer.reader.current());
            let preferred = UiAction::ArchiveSourcePathReader {
                request_id,
                row,
                page: current_page,
                command: match command {
                    ArchivePathCommand::Open => ArchivePathCommand::Close,
                    ArchivePathCommand::Close => ArchivePathCommand::Open,
                    other => other,
                },
            };
            let target = if scene.keyboard_target(&preferred).is_some() {
                preferred
            } else {
                UiAction::ArchiveSourcePathReader {
                    request_id,
                    row,
                    page: current_page,
                    command: ArchivePathCommand::Close,
                }
            };
            if scene.keyboard_target(&target).is_some() {
                self.focus_cleaner_target(&scene, &target);
            } else {
                self.keyboard_focus = None;
            }
        }
    }

    fn toggle_recovery_preview(&mut self, id: String) {
        if self.state.tab != ActiveTab::Undelete
            || self.state.undelete_subtab != crate::state::UndeleteSubTab::Recovery
            || self.state.undelete_busy()
        {
            return;
        }
        let current = self.cleaner_keyboard_scene();
        let action = UiAction::ToggleUndeletePreview(id.clone());
        if !current.hits.iter().any(|hit| hit.action == action) {
            return;
        }

        if self.state.undelete_preview_id.as_deref() == Some(id.as_str()) {
            let anchor = self.state.undelete_preview_return.clone();
            if !self.state.toggle_undelete_preview(id.clone()) {
                return;
            }
            let closed = self.cleaner_keyboard_scene();
            let offset = anchor
                .filter(|(row_id, _)| row_id == &id)
                .and_then(|(row_id, y)| closed.restore_recovery_preview_row(&row_id, y))
                .unwrap_or_else(|| self.state.current_scroll().clamp(0.0, closed.max_scroll));
            self.state.set_current_scroll(offset);
        } else {
            let Some(origin_y) = current.recovery_preview_origin_y(&id) else {
                return;
            };
            if !self.state.toggle_undelete_preview(id.clone()) {
                return;
            }
            self.state.undelete_preview_return = Some((id, origin_y));
            if let Some(offset) = self.cleaner_keyboard_scene().reveal_recovery_preview_card() {
                self.state.set_current_scroll(offset);
            }
        }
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
                .cleaner_keyboard_scene()
                .reveal_keyboard_target(&picker)
            {
                self.keyboard_focus = Some(picker);
                self.state.set_current_scroll(scroll);
            }
        }
    }

    fn clamp_appmove_review_scroll_after_close(&mut self) {
        if self.state.tab == ActiveTab::AppMove
            && self.state.app_subtab == crate::state::AppSubTab::Move
        {
            let max_scroll = self.cleaner_keyboard_scene().max_scroll;
            if self.state.current_scroll() > max_scroll {
                self.state.set_current_scroll(max_scroll);
            }
        }
    }

    fn cleaner_keyboard_scene(&self) -> Scene {
        // Rebuild from current state; old hit regions can outlive a page, scan or pending preview.
        build_scene(&self.state, self.width_dip, self.height_dip, None, None)
    }

    fn restore_overview_focus(&mut self, previous: &UiAction) {
        if self.state.tab != ActiveTab::Overview {
            return;
        }
        let scene = self.cleaner_keyboard_scene();
        if let Some(action) = scene.overview_replacement_focus(previous) {
            self.focus_cleaner_target(&scene, &action);
        }
    }

    fn focus_cleaner_target(&mut self, scene: &Scene, action: &UiAction) {
        let Some(next) = scene.reveal_keyboard_target(action) else {
            return;
        };
        if next != self.state.current_scroll() {
            self.retire_pointer_scene();
        }
        self.retire_evidence_focus();
        self.keyboard_focus = Some(action.clone());
        self.state.set_current_scroll(next);
        self.invalidate();
    }

    fn focus_smart_evidence(&mut self, scene: &Scene, key: &SmartEvidenceKey) {
        let Some(next) = scene.reveal_smart_evidence(key) else {
            return;
        };
        if next != self.state.current_scroll() || self.smart_evidence_focus.is_none() {
            self.retire_pointer_scene();
        }
        self.keyboard_focus = None;
        self.tree_evidence_focus = None;
        self.rescue_evidence_focus = None;
        self.appmove_evidence_focus = None;
        self.smart_evidence_focus = Some(key.clone());
        self.state.set_current_scroll(next);
        self.invalidate();
    }

    // Up/down remain ordinary scroll keys outside this reading position.
    // Even an edge or retired position consumes the key without dispatch.
    fn step_smart_evidence_focus(&mut self, backward: bool) -> bool {
        let Some(current) = self.smart_evidence_focus.clone() else {
            return false;
        };
        let scene = self.cleaner_keyboard_scene();
        if let Some(next) = scene.step_smart_evidence(&current, backward) {
            if next != &current {
                self.focus_smart_evidence(&scene, next);
            }
        } else {
            self.smart_evidence_focus = None;
            self.invalidate();
        }
        true
    }

    fn focus_tree_evidence(&mut self, scene: &Scene, key: &TreeEvidenceKey) {
        let Some(next) = scene.reveal_tree_evidence(key) else {
            return;
        };
        if next != self.state.current_scroll() || self.tree_evidence_focus.is_none() {
            self.retire_pointer_scene();
        }
        self.keyboard_focus = None;
        self.smart_evidence_focus = None;
        self.rescue_evidence_focus = None;
        self.appmove_evidence_focus = None;
        self.tree_evidence_focus = Some(key.clone());
        self.state.set_current_scroll(next);
        self.invalidate();
    }

    // Up/down remain ordinary scroll keys outside this reading position.
    // Even an edge or retired position consumes the key without dispatch.
    fn step_tree_evidence_focus(&mut self, backward: bool) -> bool {
        let Some(current) = self.tree_evidence_focus.clone() else {
            return false;
        };
        let scene = self.cleaner_keyboard_scene();
        if let Some(next) = scene.step_tree_evidence(&current, backward) {
            if next != &current {
                self.focus_tree_evidence(&scene, next);
            }
        } else {
            self.tree_evidence_focus = None;
            self.invalidate();
        }
        true
    }

    fn focus_rescue_evidence(&mut self, scene: &Scene, key: &RescueEvidenceKey) {
        let Some(next) = scene.reveal_rescue_evidence(key) else {
            return;
        };
        if next != self.state.current_scroll() || self.rescue_evidence_focus.is_none() {
            self.retire_pointer_scene();
        }
        self.keyboard_focus = None;
        self.smart_evidence_focus = None;
        self.tree_evidence_focus = None;
        self.appmove_evidence_focus = None;
        self.rescue_evidence_focus = Some(key.clone());
        self.state.set_current_scroll(next);
        self.invalidate();
    }

    // Up/down remain ordinary scroll keys outside this reading position.
    // Even an edge or retired position consumes the key without dispatch.
    fn step_rescue_evidence_focus(&mut self, backward: bool) -> bool {
        let Some(current) = self.rescue_evidence_focus.clone() else {
            return false;
        };
        let scene = self.cleaner_keyboard_scene();
        if let Some(next) = scene.step_rescue_evidence(&current, backward) {
            if next != &current {
                self.focus_rescue_evidence(&scene, next);
            }
        } else {
            self.rescue_evidence_focus = None;
            self.invalidate();
        }
        true
    }

    fn focus_appmove_evidence(&mut self, scene: &Scene, key: &AppMoveEvidenceKey) {
        let Some(next) = scene.reveal_appmove_evidence(key) else {
            return;
        };
        if next != self.state.current_scroll() || self.appmove_evidence_focus.is_none() {
            self.retire_pointer_scene();
        }
        self.keyboard_focus = None;
        self.retire_evidence_focus();
        self.appmove_evidence_focus = Some(key.clone());
        self.state.set_current_scroll(next);
        self.invalidate();
    }

    // AppMove has no ordinary keyboard action targets. Tab enters or exits
    // this single reading group; it never requests a review or refresh.
    fn move_appmove_evidence_focus(&mut self, backward: bool) {
        if self.appmove_evidence_focus.take().is_some() {
            self.invalidate();
            return;
        }
        if self.state.app_subtab != crate::state::AppSubTab::Move
            || !self.state.apps_loaded
            || self.state.apps_busy
            || self.state.pending_move_idx.is_some()
        {
            return;
        }
        let scene = self.cleaner_keyboard_scene();
        if let Some(key) = scene.appmove_evidence_edge(backward) {
            self.focus_appmove_evidence(&scene, key);
        }
    }

    fn step_appmove_evidence_focus(&mut self, backward: bool) -> bool {
        let Some(current) = self.appmove_evidence_focus.as_ref() else {
            return false;
        };
        let scene = self.cleaner_keyboard_scene();
        if let Some(next) = scene.step_appmove_evidence(current, backward) {
            if next != current {
                self.focus_appmove_evidence(&scene, next);
            }
        } else {
            self.appmove_evidence_focus = None;
            self.invalidate();
        }
        true
    }

    fn keep_appmove_evidence_inert(&mut self) {
        if let Some(key) = self.appmove_evidence_focus.as_ref() {
            let scene = self.cleaner_keyboard_scene();
            if scene.appmove_evidence_rect(key).is_none() {
                self.appmove_evidence_focus = None;
                self.invalidate();
            }
        }
    }

    // Up/down and page movement keep this local reading position, never
    // checkbox selection or preview activation.
    fn step_recovery_preview_focus(&mut self, backward: bool) -> bool {
        self.move_recovery_preview_focus(backward, false)
    }

    fn page_recovery_preview_focus(&mut self, backward: bool) -> bool {
        self.move_recovery_preview_focus(backward, true)
    }

    fn move_recovery_preview_focus(&mut self, backward: bool, page: bool) -> bool {
        let Some(current @ UiAction::ToggleUndeletePreview(_)) = self.keyboard_focus.clone() else {
            return false;
        };
        let scene = self.cleaner_keyboard_scene();
        let next = if page {
            scene.page_recovery_preview_target(&current, backward)
        } else {
            scene.step_recovery_preview_target(&current, backward)
        };
        if let Some(next) = next {
            if next.action != current
                || scene.reveal_keyboard_target(&current) != Some(self.state.current_scroll())
            {
                self.focus_cleaner_target(&scene, &next.action);
            }
        } else {
            self.retire_recovery_preview_focus();
            self.invalidate();
        }
        true
    }

    fn move_cleaner_keyboard_focus(&mut self, backward: bool) {
        let scene = self.cleaner_keyboard_scene();
        self.retire_missing_recovery_preview_focus(&scene);
        if self.retire_evidence_focus() {
            // A single Tab leaves the whole reading group, even if stale.
            if let Some(target) = scene.next_keyboard_target(None, backward) {
                self.focus_cleaner_target(&scene, &target.action);
            } else {
                self.invalidate();
            }
            return;
        }
        // Only insert the group at the existing ordinary cycle's wrap.
        let at_wrap = self.keyboard_focus.as_ref().is_some_and(|current| {
            scene
                .next_keyboard_target(None, !backward)
                .is_some_and(|edge| &edge.action == current)
        });
        if let Some(key) = scene.smart_evidence_edge(backward).filter(|_| at_wrap) {
            self.focus_smart_evidence(&scene, key);
            return;
        }
        if let Some(key) = scene.tree_evidence_edge(backward).filter(|_| at_wrap) {
            self.focus_tree_evidence(&scene, key);
            return;
        }
        if let Some(key) = scene.rescue_evidence_edge(backward).filter(|_| at_wrap) {
            self.focus_rescue_evidence(&scene, key);
            return;
        }
        // A pointer-opened preview already revealed its local recorded-text
        // card. First forward Tab can enter its current visible Open control
        // instead of scrolling back to the first scan control. This is focus
        // only; an offscreen, stale or already-open reader keeps the old cycle.
        let preview_handoff = if !backward && self.keyboard_focus.is_none() {
            self.state
                .recovery_text_action(RecoveryTextCommand::Open)
                .map(UiAction::RecoveryRecordedText)
                .filter(|action| {
                    let visible = scene.keyboard_target(action).is_some_and(|target| {
                        target.rect.intersect(scene.content_viewport) == Some(target.rect)
                    });
                    let same_scroll =
                        scene.reveal_keyboard_target(action) == Some(self.state.current_scroll());
                    visible && same_scroll
                })
        } else {
            None
        };
        if let Some(action) = preview_handoff {
            self.focus_cleaner_target(&scene, &action);
            return;
        }
        if let Some(target) =
            scene.recovery_preview_tab_target(self.keyboard_focus.as_ref(), backward)
        {
            self.focus_cleaner_target(&scene, &target.action);
            return;
        }
        if let Some(target) = scene.next_keyboard_target(self.keyboard_focus.as_ref(), backward) {
            self.focus_cleaner_target(&scene, &target.action);
        }
    }

    fn activate_cleaner_keyboard_focus(&mut self, repeat: bool) {
        if self.appmove_evidence_focus.is_some() {
            self.keep_appmove_evidence_inert();
            return;
        }
        if let Some(key) = self.smart_evidence_focus.as_ref() {
            let scene = self.cleaner_keyboard_scene();
            if scene.smart_evidence_rect(key).is_none() {
                self.smart_evidence_focus = None;
                self.invalidate();
            }
            // Reading focus never becomes an action, even on repeated keys.
            return;
        }
        if let Some(key) = self.tree_evidence_focus.as_ref() {
            let scene = self.cleaner_keyboard_scene();
            if scene.tree_evidence_rect(key).is_none() {
                self.tree_evidence_focus = None;
                self.invalidate();
            }
            return;
        }
        if let Some(key) = self.rescue_evidence_focus.as_ref() {
            let scene = self.cleaner_keyboard_scene();
            if scene.rescue_evidence_rect(key).is_none() {
                self.rescue_evidence_focus = None;
                self.invalidate();
            }
            return;
        }
        if repeat {
            return;
        }
        let Some(focus) = self.keyboard_focus.clone() else {
            return;
        };
        let scene = self.cleaner_keyboard_scene();
        if self.retire_missing_recovery_preview_focus(&scene) {
            self.invalidate();
            return;
        }
        if let Some(action) = scene.keyboard_activation(&focus, repeat) {
            if matches!(self.state.tab, ActiveTab::Undelete | ActiveTab::Transfer) {
                if !crate::layout::first_screen_read_only_key(&self.state, &action) {
                    return;
                }
                if let UiAction::SetTransferSubTab(sub) = action {
                    // The allowlisted archive/receive selectors only change the view.
                    // Bypass the pointer handler's implicit hub load; no Start action.
                    self.retire_pointer_scene();
                    self.state.set_navigation_view(self.state.tab, sub);
                    self.state.set_current_scroll(0.0);
                    self.keyboard_focus = None;
                    self.invalidate();
                    return;
                }
            }
            let reveal_after = match &action {
                UiAction::ToggleUndeletePreview(_) => Some(action.clone()),
                UiAction::SetCleanerSubTab(sub)
                    if self.state.tab == ActiveTab::Cleaner
                        && self.state.cleaner_subtab != *sub
                        && matches!(*sub, CleanerSubTab::Smart | CleanerSubTab::Tree) =>
                {
                    Some(action.clone())
                }
                _ => None,
            };
            self.handle_action(action);
            // The new read-only keyboard selectors use the existing local
            // navigation, then reveal their current focus after its scroll reset.
            if let Some(nav) = reveal_after {
                let current = self.cleaner_keyboard_scene();
                if matches!(&nav, UiAction::ToggleUndeletePreview(_))
                    && current.keyboard_target(&nav).is_none()
                {
                    self.retire_recovery_preview_focus();
                    self.invalidate();
                } else {
                    self.focus_cleaner_target(&current, &nav);
                }
            }
        } else {
            // A manual scroll may have moved the focus off screen. First reveal it;
            // a separate press is required to activate it.
            self.focus_cleaner_target(&scene, &focus);
        }
    }

    fn scroll_by(&mut self, delta_dip: f32) {
        let Some(max_scroll) = self.last_scene.as_ref().map(|s| s.max_scroll).or_else(|| {
            self.scroll_continuation
                .map(PointerScrollContinuation::max_scroll)
        }) else {
            return;
        };
        let next = (self.state.current_scroll() + delta_dip).clamp(0.0, max_scroll);
        if (next - self.state.current_scroll()).abs() > 0.1 {
            self.retire_evidence_focus();
            self.state.set_current_scroll(next);
            self.retire_pointer_hits();
            if !self.dragging_scrollbar {
                self.scroll_continuation = Some(PointerScrollContinuation::Wheel { max_scroll });
            }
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
            host.retire_evidence_focus();
            host.retire_pointer_scene();
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            host.dpi = new_dpi.max(96);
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
                // Overview has no animated draw commands. Keep polling as a
                // fallback for missed notifications and worker disconnection.
                if host.state.tab != ActiveTab::Overview {
                    host.invalidate();
                }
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
                host.drag_scrollbar_to(y);
                return LRESULT(0);
            }

            let next_hover = host
                .last_scene
                .as_ref()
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
            if host.retire_evidence_focus() {
                host.invalidate();
            }
            if host.last_scene.is_none() {
                return LRESULT(0);
            }
            if host.keyboard_focus.take().is_some() {
                host.invalidate();
            }
            let x = host.px_to_dip(loword_i16(lparam));
            let y = host.px_to_dip(hiword_i16(lparam));
            if let Some(ref sb) = host.last_scene.as_ref().and_then(|s| s.scrollbar.clone()) {
                let hit_bar = Rect::new(sb.track.x - 4.0, sb.track.y, sb.track.w + 8.0, sb.track.h);
                if hit_bar.contains(x, y) {
                    host.begin_scrollbar_drag(y, sb.max_scroll, (sb.track.h - sb.thumb.h).max(1.0));
                    SetCapture(hwnd);
                    return LRESULT(0);
                }
            }
            host.pressed = host
                .last_scene
                .as_ref()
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
                host.finish_scrollbar_drag();
                let _ = ReleaseCapture();
                return LRESULT(0);
            }
            let pressed = host.pressed.take();
            let had_press = pressed.is_some();
            let _ = ReleaseCapture();
            if let Some(act) = host.matching_pointer_release(pressed, x, y) {
                host.handle_action(act);
            } else if had_press {
                host.invalidate();
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            // Our ordinary release takes/finishes the latch before the native
            // ReleaseCapture call. Only an unfinished gesture is retired here.
            host.pointer_capture_lost();
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16 as i16) as f32;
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
            } else if host.state.tab == ActiveTab::AppMove
                && [VK_TAB.0, VK_RETURN.0, VK_SPACE.0].contains(&vk)
            {
                if vk == VK_TAB.0 {
                    let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                    host.move_appmove_evidence_focus(shift);
                } else {
                    host.keep_appmove_evidence_inert();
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
                if let Some(back) = host.recovery_text_escape_action() {
                    host.handle_action(UiAction::RecoveryRecordedText(back));
                    return LRESULT(0);
                }
                if host.state.tab == ActiveTab::Overview {
                    if host.state.profile_advisory.busy() {
                        host.handle_action(UiAction::CancelProfileAdvisory);
                    } else {
                        host.handle_action(UiAction::CancelFastOverview);
                    }
                } else if host.state.pending_clean.is_some() {
                    host.handle_action(UiAction::CancelConfirmClean);
                }
                if host.state.pending_move_idx.take().is_some() {
                    host.clamp_appmove_review_scroll_after_close();
                    host.retire_pointer_scene();
                }
                host.invalidate();
            } else if vk == VK_DOWN.0 {
                if !host.step_recovery_preview_focus(false)
                    && !host.step_smart_evidence_focus(false)
                    && !host.step_tree_evidence_focus(false)
                    && !host.step_rescue_evidence_focus(false)
                    && !host.step_appmove_evidence_focus(false)
                {
                    host.scroll_by(48.0);
                }
            } else if vk == VK_UP.0 {
                if !host.step_recovery_preview_focus(true)
                    && !host.step_smart_evidence_focus(true)
                    && !host.step_tree_evidence_focus(true)
                    && !host.step_rescue_evidence_focus(true)
                    && !host.step_appmove_evidence_focus(true)
                {
                    host.scroll_by(-48.0);
                }
            } else if vk == VK_NEXT.0 {
                if !host.page_recovery_preview_focus(false) {
                    host.scroll_by(240.0);
                }
            } else if vk == VK_PRIOR.0 && !host.page_recovery_preview_focus(true) {
                host.scroll_by(-240.0);
            }
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            host.retire_evidence_focus();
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
    let capture_review_timing =
        std::env::var_os("FADDA_DIAGNOSTIC_REVIEW_TIMING").as_deref() == Some(OsStr::new("1"));
    let (cmd_tx, evt_rx) = spawn_desktop_worker(backend, capture_review_timing, move || {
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
        capture_review_timing,
        review_timing: None,
        prior_review_timing: None,
        d2d,
        render_target: None,
        brush: None,
        last_scene: None,
        hovered: None,
        pressed: None,
        keyboard_focus: None,
        smart_evidence_focus: None,
        tree_evidence_focus: None,
        rescue_evidence_focus: None,
        appmove_evidence_focus: None,
        #[cfg(test)]
        mock_undelete_picker: None,
        #[cfg(test)]
        invalidation_requests: std::cell::Cell::new(0),
        tracking_mouse: false,
        dragging_scrollbar: false,
        scroll_continuation: None,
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
    d2d.render_scene(&rt, &brush, scene);
    rt.EndDraw(None, None)
        .map_err(|e| format!("Direct2D EndDraw failed: {e}"))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleaner_request_route_matrix_keeps_only_four_current_route_actions() {
        let cases = [
            (UiAction::RequestConfirmClean, CleanerSubTab::Safe),
            (UiAction::ConfirmClean, CleanerSubTab::Safe),
            (UiAction::QuarantineSelectedSmart, CleanerSubTab::Smart),
            (
                UiAction::QuarantineTreePath(PathBuf::from("synthetic-row")),
                CleanerSubTab::Tree,
            ),
        ];
        let unaffected = [
            UiAction::RunUndo,
            UiAction::CancelConfirmClean,
            UiAction::ToggleSafeItem(0),
            UiAction::ToggleSmartSelectAll,
            UiAction::DrillTreeNode(1, "synthetic".into()),
            UiAction::TreeGoUp,
            UiAction::SwitchTab(ActiveTab::Home),
            UiAction::RunAnalyze,
        ];
        let mut current = 0;
        let mut stale = 0;
        let mut other = 0;
        for tab in ActiveTab::ALL {
            for subtab in CleanerSubTab::ALL {
                for (action, required) in &cases {
                    let expected = tab == ActiveTab::Cleaner && subtab == *required;
                    assert_eq!(
                        WindowHost::cleaner_request_route_current(tab, subtab, action),
                        expected
                    );
                    if expected {
                        current += 1;
                    } else {
                        stale += 1;
                    }
                }
                for action in &unaffected {
                    assert!(WindowHost::cleaner_request_route_current(
                        tab, subtab, action
                    ));
                    other += 1;
                }
            }
        }
        assert_eq!((current, stale, other), (4, 108, 224));
        println!(
            "CLEANER_ROUTE_MATRIX current={current}/4 stale={stale}/108 unaffected={other}/224"
        );
    }

    #[test]
    fn native_wrong_route_cleaner_requests_preserve_state_and_empty_inbox() {
        use fadda_core::{
            AnalyzedItem, DriveInventoryReport, FileCandidateCoverage, SmartFileCategory,
            SmartFinding, TreeNodeSummary, VerdictTier,
        };
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let safe = PathBuf::from("synthetic-safe-review");
        let tree = PathBuf::from("synthetic-tree-row");
        assert!(fadda_core::tree_path_offers_manual_quarantine(&tree));
        let actions = [
            (UiAction::RequestConfirmClean, CleanerSubTab::Safe),
            (UiAction::ConfirmClean, CleanerSubTab::Safe),
            (UiAction::QuarantineSelectedSmart, CleanerSubTab::Smart),
            (
                UiAction::QuarantineTreePath(tree.clone()),
                CleanerSubTab::Tree,
            ),
        ];
        let mut refused = 0usize;
        for tab in ActiveTab::ALL {
            for subtab in CleanerSubTab::ALL {
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (_evt_tx, evt_rx) = mpsc::channel();
                let mut state = AppState::new("synthetic".into(), false, false, false);
                state.tab = tab;
                state.cleaner_subtab = subtab;
                state.cleaner_drive = "G".into();
                state.cleaner_busy = false;
                state.completed_clean_scan = Some(73);
                state.analyzed_items = vec![AnalyzedItem {
                    path: safe.clone(),
                    size_bytes: 8192,
                    file_count: 1,
                    tier: VerdictTier::Safe,
                    rule_id: None,
                    owner_app: None,
                    reason_ar: "synthetic".into(),
                    reason_en: "synthetic".into(),
                    ai: None,
                    netref: Default::default(),
                    selected: false,
                }];
                state.selected_safe_paths.insert(safe.clone());
                let smart = SmartFinding {
                    id: "eligible-review".into(),
                    path: PathBuf::from("synthetic-smart-review"),
                    name: "synthetic-smart-review".into(),
                    size_bytes: 2 * 1024 * 1024,
                    file_count: 1,
                    age_days: 1,
                    category: SmartFileCategory::OldInstaller,
                    reason_ar: "مراجعة".into(),
                    is_dir: false,
                    review_origin: fadda_core::SmartReviewOrigin::Unavailable,
                    selected: false,
                };
                assert!(smart.offers_manual_quarantine());
                state.selected_smart_ids.insert(smart.id.clone());
                state.inventory = Some(DriveInventoryReport {
                    drive_letter: "G".into(),
                    total_files: 1,
                    total_dirs: 1,
                    total_bytes: 4 * 1024 * 1024,
                    file_candidate_coverage: FileCandidateCoverage::RecordedBounded { retained: 1 },
                    smart_findings: vec![smart],
                    ..Default::default()
                });
                state.tree_nodes = vec![TreeNodeSummary {
                    frn: 10,
                    parent_frn: 5,
                    name: "synthetic-folder".into(),
                    full_path: tree.clone(),
                    size_bytes: 8192,
                    pct_of_drive: None,
                    file_count: 1,
                    is_dir: true,
                    mtime_secs: 0,
                }];
                assert!(!state.pending_recovery_request());
                let mut host = synthetic_host(state, cmd_tx, evt_rx);

                for (action, required) in &actions {
                    if tab == ActiveTab::Cleaner && subtab == *required {
                        // The pure matrix covers current routes; never invoke a
                        // current mutation request, even on this inert channel.
                        continue;
                    }
                    host.state.pending_clean = None;
                    if *action == UiAction::ConfirmClean {
                        // Deliberately leave a formerly valid review snapshot
                        // behind in this stale direct-action fixture. Normal
                        // navigation already cancels the current preview.
                        host.state.tab = ActiveTab::Cleaner;
                        host.state.cleaner_subtab = CleanerSubTab::Safe;
                        host.state.begin_safe_preview();
                        assert!(host.state.pending_clean.is_some());
                        host.state.tab = tab;
                        host.state.cleaner_subtab = subtab;
                    }
                    host.keyboard_focus = Some(UiAction::RunAnalyze);
                    host.last_scene = Some(host.cleaner_keyboard_scene());
                    let pending = host.state.pending_clean.clone();
                    let safe_selection = host.state.selected_safe_paths.clone();
                    let smart_selection = host.state.selected_smart_ids.clone();
                    let rows = host.state.tree_nodes.clone();
                    let findings = host
                        .state
                        .inventory
                        .as_ref()
                        .unwrap()
                        .smart_findings
                        .clone();
                    let status = host.state.cleaner_status.clone();
                    let focus = host.keyboard_focus.clone();
                    let scroll = host.state.current_scroll();
                    let invalidations = host.invalidation_requests.get();
                    let scene_counts = host
                        .last_scene
                        .as_ref()
                        .map(|scene| (scene.cmds.len(), scene.hits.len()));

                    host.handle_action(action.clone());
                    assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
                    assert!(!host.state.cleaner_busy);
                    assert_eq!(host.state.tab, tab);
                    assert_eq!(host.state.cleaner_subtab, subtab);
                    assert_eq!(host.state.completed_clean_scan, Some(73));
                    assert_eq!(host.state.cleaner_drive, "G");
                    assert_eq!(host.state.pending_clean, pending);
                    assert_eq!(host.state.selected_safe_paths, safe_selection);
                    assert_eq!(host.state.selected_smart_ids, smart_selection);
                    assert_eq!(host.state.tree_nodes, rows);
                    assert_eq!(
                        host.state.inventory.as_ref().unwrap().smart_findings,
                        findings
                    );
                    assert_eq!(host.state.analyzed_items.len(), 1);
                    assert_eq!(host.state.analyzed_items[0].path, safe);
                    assert_eq!(host.state.cleaner_status, status);
                    assert_eq!(host.keyboard_focus, focus);
                    assert_eq!(host.state.current_scroll(), scroll);
                    assert_eq!(host.invalidation_requests.get(), invalidations);
                    assert_eq!(
                        host.last_scene
                            .as_ref()
                            .map(|scene| (scene.cmds.len(), scene.hits.len())),
                        scene_counts
                    );
                    assert!(!host.state.pending_recovery_request());
                    refused += 1;
                }
            }
        }
        assert_eq!(refused, 108);
        println!(
            "CLEANER_WRONG_ROUTE_GATE refused={refused}/108 worker_messages=0 exact_selection_focus=true no_worker"
        );
    }

    // Direct quarantine used to be a pointer action on an indexed Tree row.
    // Stage44 c0af4eb6 preserves that historical behavior; current Tree is
    // intentionally read-only, with the stale enum retained only to refuse it.
    #[test]
    fn native_retired_tree_action_is_inert_even_for_current_eligible_rows() {
        use fadda_core::{DriveInventoryReport, FileCandidateCoverage, TreeNodeSummary};
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let mut refused = 0;
        for known in [false, true] {
            for is_dir in [false, true] {
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (_evt_tx, evt_rx) = mpsc::channel();
                let mut state = AppState::new("synthetic".into(), false, false, false);
                state.tab = ActiveTab::Cleaner;
                state.cleaner_subtab = CleanerSubTab::Tree;
                state.cleaner_drive = "G".into();
                state.cleaner_busy = false;
                state.completed_clean_scan = Some(73);
                state.drives = vec![crate::state::archive_test_drive("G")];
                state.drives_loaded = true;
                state.drives_busy = false;
                state.summary = Some(crate::UiSummary::from_items(
                    &[],
                    11,
                    true,
                    None,
                    None,
                    None,
                ));
                state.inventory = Some(DriveInventoryReport {
                    drive_letter: "G".into(),
                    file_candidate_coverage: if known {
                        FileCandidateCoverage::RecordedBounded { retained: 1 }
                    } else {
                        FileCandidateCoverage::RequiresFullAnalysis
                    },
                    ..Default::default()
                });
                assert_eq!(state.file_candidates_require_full_analysis(), !known);
                state.tree_stack.push((5, "synthetic-parent".into()));
                let path = PathBuf::from("synthetic-tree-row");
                assert!(fadda_core::tree_path_offers_manual_quarantine(&path));
                state.tree_nodes = vec![TreeNodeSummary {
                    frn: if is_dir { 10 } else { 0 },
                    parent_frn: 5,
                    name: "synthetic-row".into(),
                    full_path: path.clone(),
                    size_bytes: 8192,
                    pct_of_drive: None,
                    file_count: 1,
                    is_dir,
                    mtime_secs: 0,
                }];
                state.tree_tracked_count = known.then_some(1);
                state
                    .selected_safe_paths
                    .insert(PathBuf::from("synthetic-safe"));
                state.selected_smart_ids.insert("synthetic-smart".into());
                assert!(!state.pending_recovery_request());

                let mut host = synthetic_host(state, cmd_tx, evt_rx);
                host.height_dip = 2000.0;
                host.keyboard_focus = Some(UiAction::TreeGoUp);
                host.last_scene = Some(host.cleaner_keyboard_scene());
                let initial = host.last_scene.as_ref().unwrap();
                assert!(initial.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text, .. }
                        if text == "للعرض فقط • الحجم المفهرس، مش استخدام القرص"
                )));
                assert_eq!(
                    initial.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::Text { text, .. } if text == "synthetic-row"
                    )),
                    known || is_dir
                );
                assert!(!host
                    .last_scene
                    .as_ref()
                    .unwrap()
                    .hits
                    .iter()
                    .any(|hit| matches!(&hit.action, UiAction::QuarantineTreePath(_))));
                let rows = host.state.tree_nodes.clone();
                let row_capacity = host.state.tree_nodes.capacity();
                let row_ptr = host.state.tree_nodes.as_ptr();
                let count = host.state.tree_tracked_count;
                let stack = host.state.tree_stack.clone();
                let safe = host.state.selected_safe_paths.clone();
                let smart = host.state.selected_smart_ids.clone();
                let focus = host.keyboard_focus.clone();
                let status = host.state.cleaner_status.clone();
                let scroll = host.state.current_scroll();
                let invalidations = host.invalidation_requests.get();
                let scene_counts = host
                    .last_scene
                    .as_ref()
                    .map(|scene| (scene.cmds.len(), scene.hits.len()));

                // Only a retired native action on an inert channel; no worker
                // or backend is created and no current mutation is authorized.
                host.handle_action(UiAction::QuarantineTreePath(path));
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
                assert!(!host.state.cleaner_busy);
                assert_eq!(host.state.tab, ActiveTab::Cleaner);
                assert_eq!(host.state.cleaner_subtab, CleanerSubTab::Tree);
                assert_eq!(host.state.completed_clean_scan, Some(73));
                assert_eq!(host.state.tree_nodes, rows);
                assert_eq!(host.state.tree_nodes.capacity(), row_capacity);
                assert_eq!(host.state.tree_nodes.as_ptr(), row_ptr);
                assert_eq!(host.state.tree_tracked_count, count);
                assert_eq!(host.state.tree_stack, stack);
                assert_eq!(host.state.selected_safe_paths, safe);
                assert_eq!(host.state.selected_smart_ids, smart);
                assert_eq!(host.state.cleaner_status, status);
                assert_eq!(host.keyboard_focus, focus);
                assert_eq!(host.state.current_scroll(), scroll);
                assert_eq!(host.invalidation_requests.get(), invalidations);
                assert_eq!(
                    host.last_scene
                        .as_ref()
                        .map(|scene| (scene.cmds.len(), scene.hits.len())),
                    scene_counts
                );
                refused += 1;
            }
        }
        assert_eq!(refused, 4);
        println!(
            "TREE_DIRECT_RETIRED_GATE refused={refused}/4 rows_capacity_path_focus_preserved=true worker_messages=0 no_worker"
        );
    }

    #[test]
    fn native_smart_selection_guard_refuses_stale_and_keeps_exact_inert_request_order() {
        use crate::state::{smart_selection_fixture, smart_selection_fixture_finding};
        use std::sync::mpsc::{self, TryRecvError};
        let _com = init_com();
        let fixture = || {
            let mut state = smart_selection_fixture(vec![
                smart_selection_fixture_finding("third", 7),
                smart_selection_fixture_finding("first", 11),
                smart_selection_fixture_finding("second", 13),
            ]);
            state
                .selected_smart_ids
                .extend(["second".into(), "third".into()]);
            state
        };
        for case in 0..10 {
            let mut state = fixture();
            match case {
                0 => state.completed_clean_scan = None,
                1 => {
                    state.selected_smart_ids.insert("stale".into());
                }
                2 => {
                    state.inventory.as_mut().unwrap().smart_findings[1].id = "third".into();
                }
                3 => {
                    state.inventory.as_mut().unwrap().smart_findings[2].path =
                        PathBuf::from("synthetic-third");
                }
                4 => {
                    state.inventory.as_mut().unwrap().smart_findings[0].category =
                        fadda_core::SmartFileCategory::ObservationOnly;
                }
                5 => state.inventory.as_mut().unwrap().smart_findings[0].size_bytes = u64::MAX,
                6 => state.cleaner_busy = true,
                7 => {
                    state.undelete_activity = Some(UndeleteActivity::Scan {
                        source_drive: "C".into(),
                    });
                }
                8 => state.cleaner_subtab = CleanerSubTab::Safe,
                _ => state.drives.clear(),
            }
            let selected = state.selected_smart_ids.clone();
            let busy = state.cleaner_busy;
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let (_evt_tx, evt_rx) = mpsc::channel();
            let mut host = synthetic_host(state, cmd_tx, evt_rx);
            host.handle_action(UiAction::QuarantineSelectedSmart);
            assert!(
                matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)),
                "{case}"
            );
            assert_eq!(host.state.selected_smart_ids, selected);
            assert_eq!(host.state.cleaner_busy, busy);
        }

        // A positive case reaches only the inert inbox, never a worker/backend.
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut host = synthetic_host(fixture(), cmd_tx, evt_rx);
        host.handle_action(UiAction::QuarantineSelectedSmart);
        match cmd_rx.try_recv().expect("one inert request") {
            WorkerCmd::QuarantinePaths { paths, drive } => {
                assert_eq!(drive, "G");
                assert_eq!(
                    paths,
                    [
                        PathBuf::from("synthetic-third"),
                        PathBuf::from("synthetic-second")
                    ]
                );
            }
            _ => panic!("unchanged quarantine message expected"),
        }
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        let state = smart_selection_fixture(
            (0..151)
                .map(|i| smart_selection_fixture_finding(&format!("row-{i}"), 1))
                .collect(),
        );
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut host = synthetic_host(state, cmd_tx, evt_rx);
        host.handle_action(UiAction::ToggleSmartSelectAll);
        assert_eq!(host.state.selected_smart_ids.len(), 150);
        assert!(host.state.selected_smart_ids.contains("row-149"));
        assert!(!host.state.selected_smart_ids.contains("row-150"));
        host.handle_action(UiAction::ToggleSmartFinding("row-150".into()));
        assert!(!host.state.selected_smart_ids.contains("row-150"));
        host.state.selected_smart_ids.insert("row-150".into());
        host.handle_action(UiAction::QuarantineSelectedSmart);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(!host.state.cleaner_busy);
        println!("SMART_SELECTION_INERT denied=11 exact_existing_request=1 hidden_select_all=false no_worker=true");
    }

    #[test]
    fn warm_unknown_candidate_dispatch_never_enqueues_stale_file_quarantine() {
        use fadda_core::{
            DriveInventoryReport, FileCandidateCoverage, SmartFileCategory, SmartFinding,
            TreeNodeSummary,
        };
        use std::sync::mpsc::{self, TryRecvError};
        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Smart;
        state.cleaner_drive = "G".into();
        let stale = PathBuf::from("stale-file.log");
        let finding = |id: &str, is_dir: bool, path: PathBuf| SmartFinding {
            id: id.into(),
            path,
            name: id.into(),
            size_bytes: 2 * 1024 * 1024,
            file_count: 1,
            age_days: 1,
            category: SmartFileCategory::LogOrDump,
            reason_ar: "مراجعة".into(),
            is_dir,
            review_origin: fadda_core::SmartReviewOrigin::Unavailable,
            selected: false,
        };
        state.inventory = Some(DriveInventoryReport {
            drive_letter: "G".into(),
            file_candidate_coverage: FileCandidateCoverage::RequiresFullAnalysis,
            smart_findings: vec![
                finding("stale", false, stale.clone()),
                finding("folder", true, PathBuf::from("folder")),
            ],
            ..Default::default()
        });
        state.tree_nodes = vec![TreeNodeSummary {
            frn: 0,
            parent_frn: 5,
            name: "stale".into(),
            full_path: stale.clone(),
            size_bytes: 50,
            pct_of_drive: None,
            file_count: 1,
            is_dir: false,
            mtime_secs: 0,
        }];
        let mut host = synthetic_host(state, cmd_tx, evt_rx);
        host.handle_action(UiAction::ToggleSmartFinding("stale".into()));
        assert!(!host.state.selected_smart_ids.contains("stale"));
        host.state.selected_smart_ids.insert("stale".into());
        host.handle_action(UiAction::QuarantineSelectedSmart);
        host.handle_action(UiAction::QuarantineTreePath(stale));
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(!host.state.cleaner_busy);
        host.handle_action(UiAction::ToggleSmartSelectAll);
        assert_eq!(host.state.selected_smart_ids.len(), 1);
        assert!(host.state.selected_smart_ids.contains("folder"));
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    use crate::duplicate_review::{DuplicateReview, MatchGroup};
    use crate::state::CleanerSubTab;
    use windows::Win32::Graphics::DirectWrite::{DWRITE_OVERHANG_METRICS, DWRITE_TEXT_METRICS};

    #[test]
    fn first_review_timing_private_trace_boundaries() {
        use std::time::{Duration, Instant};

        let origin = Instant::now();
        let at = |ms| origin + Duration::from_millis(ms);
        let mut timing = ReviewTiming::new(7, origin, true);
        timing.returned(Some(at(140)), true, true, at(150));
        timing.selectable_draw(at(175));
        timing.selectable_draw(at(190));
        assert!(timing.status == ReviewTraceStatus::ReturnedRows);
        assert_eq!(timing.ready_ns, Some(140_000_000));
        assert_eq!(timing.accepted_ns, Some(150_000_000));
        assert_eq!(timing.first_selectable_draw_ns, Some(175_000_000));

        // A rejected repeat must not invalidate the admitted result.
        timing.returned(Some(at(200)), false, false, at(201));
        assert_eq!(timing.first_selectable_draw_ns, Some(175_000_000));

        // An admitted repeat can change the product's accepted projection.
        timing.returned(Some(at(210)), true, true, at(211));
        timing.selectable_draw(at(220));
        assert!(timing.status == ReviewTraceStatus::RepeatedAcceptedResult);
        assert!(timing.clock_valid);
        assert_eq!(
            (
                timing.ready_ns,
                timing.accepted_ns,
                timing.first_selectable_draw_ns
            ),
            (None, None, None)
        );
        assert_eq!(timing.last_observed_ns, None);

        let mut empty = ReviewTiming::new(8, origin, true);
        empty.returned(Some(at(1)), true, false, at(2));
        empty.selectable_draw(at(3));
        assert!(empty.status == ReviewTraceStatus::ReturnedEmpty);
        assert_eq!(empty.first_selectable_draw_ns, None);
        empty.returned(Some(at(4)), true, true, at(5));
        empty.selectable_draw(at(6));
        assert!(empty.status == ReviewTraceStatus::RepeatedAcceptedResult);
        assert_eq!(
            (
                empty.ready_ns,
                empty.accepted_ns,
                empty.first_selectable_draw_ns
            ),
            (None, None, None)
        );

        let mut missing = ReviewTiming::new(9, origin, true);
        missing.returned(None, true, true, at(0));
        missing.selectable_draw(at(0));
        assert_eq!(missing.ready_ns, None);
        assert_eq!(
            (missing.accepted_ns, missing.first_selectable_draw_ns),
            (Some(0), Some(0))
        );
        let mut regressing = ReviewTiming::new(10, origin, true);
        regressing.returned(Some(at(2)), true, true, at(1));
        regressing.selectable_draw(at(3));
        assert!(!regressing.clock_valid);
        assert_eq!(
            (regressing.accepted_ns, regressing.first_selectable_draw_ns),
            (None, None)
        );

        let mut failed = ReviewTiming::new(11, origin, false);
        failed.selectable_draw(at(1));
        assert!(failed.status == ReviewTraceStatus::QueueFailed);
        assert_eq!(failed.first_selectable_draw_ns, None);
    }

    #[test]
    fn first_review_timing_native_duplicate_association() {
        use std::sync::mpsc;
        use std::time::Instant;

        for first_empty in [false, true] {
            let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
            let row_a = state.analyzed_items[0].clone();
            let row_b = state.analyzed_items[1].clone();
            state.analyzed_items.clear();
            state.summary = None;
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let (evt_tx, evt_rx) = mpsc::channel();
            let mut host = synthetic_host(state, cmd_tx, evt_rx);
            host.capture_review_timing = true;
            host.handle_action(UiAction::RunAnalyze);
            let (scan_id, drive) = match cmd_rx.try_recv().expect("queued synthetic scan") {
                WorkerCmd::Analyze { drive, scan_id } => (scan_id, drive),
                _ => panic!("unexpected command"),
            };
            let origin = host.review_timing.as_ref().expect("timing trace").origin;
            let message = |items: Vec<fadda_core::AnalyzedItem>, result_drive: String| {
                DesktopWorkerMessage::Event {
                    event: Box::new(WorkerEvent::Analyzed {
                        drive: result_drive,
                        scan_id,
                        summary: crate::UiSummary::from_items(&items, 1, false, None, None, None),
                        items,
                        inventory: None,
                        has_quarantine: false,
                    }),
                    archive_written_prefix: None,
                    archive_stop_evidence: None,
                    analyze_ready_at: Some(origin),
                }
            };
            let first_rows = if first_empty {
                vec![]
            } else {
                vec![row_a.clone()]
            };
            evt_tx.send(message(first_rows, drive.clone())).unwrap();
            host.poll_worker();
            {
                let timing = host.review_timing.as_ref().unwrap();
                assert!(
                    timing.status
                        == if first_empty {
                            ReviewTraceStatus::ReturnedEmpty
                        } else {
                            ReviewTraceStatus::ReturnedRows
                        }
                );
                assert_eq!(timing.ready_ns, Some(0));
                assert!(timing.accepted_ns.is_some());
                assert_eq!(timing.first_selectable_draw_ns, None);
            }
            // A wrong-drive result is rejected by the existing AppState admission.
            evt_tx
                .send(message(vec![row_b.clone()], "Z".into()))
                .unwrap();
            host.poll_worker();
            assert_eq!(
                host.state.analyzed_items.len(),
                if first_empty { 0 } else { 1 }
            );
            assert!(host.review_timing.as_ref().unwrap().accepted_ns.is_some());

            // Same-ID matching-drive result is still admitted by the product.
            // Only diagnostics are invalidated, never the current projection.
            evt_tx.send(message(vec![row_b.clone()], drive)).unwrap();
            host.poll_worker();
            assert_eq!(host.state.analyzed_items.len(), 1);
            assert_eq!(host.state.analyzed_items[0].path, row_b.path);
            let timing = host.review_timing.as_mut().unwrap();
            timing.selectable_draw(Instant::now());
            assert!(timing.status == ReviewTraceStatus::RepeatedAcceptedResult);
            assert!(timing.clock_valid);
            assert_eq!(
                (
                    timing.ready_ns,
                    timing.accepted_ns,
                    timing.first_selectable_draw_ns
                ),
                (None, None, None)
            );
            assert!(cmd_rx.try_recv().is_err());

            host.handle_action(UiAction::RunAnalyze);
            assert!(
                host.prior_review_timing
                    .as_ref()
                    .unwrap()
                    .retired_for_rescan
            );
            assert!(host.review_timing.as_ref().unwrap().status == ReviewTraceStatus::Pending);
        }
    }

    #[test]
    fn netref_unavailable_stale_action_preserves_saved_flag() {
        use std::sync::mpsc::{self, TryRecvError};
        for old_live in [false, true] {
            let mut state = AppState::new(r"G:\FaddaData".into(), true, old_live, false);
            state.tab = ActiveTab::Settings;
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let (_evt_tx, evt_rx) = mpsc::channel();
            let mut host = synthetic_host(state, cmd_tx, evt_rx);
            host.handle_action(UiAction::ToggleLiveQuery);
            assert_eq!(host.state.live_query_opt_in, old_live);
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

            for action in [
                UiAction::ToggleRefpack,
                UiAction::ToggleTheme,
                UiAction::SetQuarantineDays(14),
            ] {
                host.handle_action(action);
                match cmd_rx.try_recv().expect("existing local settings command") {
                    WorkerCmd::UpdateSettings {
                        live_query_opt_in, ..
                    } => {
                        assert_eq!(live_query_opt_in, old_live);
                    }
                    _ => panic!("unexpected settings command"),
                }
                assert_eq!(host.state.live_query_opt_in, old_live);
            }
            assert!(!host.state.refpack_enabled);
            assert!(host.state.theme.is_dark());
            assert_eq!(host.state.quarantine_days, 14);
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        }
    }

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
            capture_review_timing: false,
            review_timing: None,
            prior_review_timing: None,
            d2d: D2dResources::new().expect("synthetic native resources"),
            render_target: None,
            brush: None,
            last_scene: None,
            hovered: None,
            pressed: None,
            keyboard_focus: None,
            smart_evidence_focus: None,
            tree_evidence_focus: None,
            rescue_evidence_focus: None,
            appmove_evidence_focus: None,
            mock_undelete_picker: None,
            invalidation_requests: std::cell::Cell::new(0),
            tracking_mouse: false,
            dragging_scrollbar: false,
            scroll_continuation: None,
            drag_start_y: 0.0,
            drag_start_scroll: 0.0,
            timer_running: false,
            cursor_arrow: HCURSOR::default(),
            cursor_hand: HCURSOR::default(),
        }
    }

    #[test]
    fn native_ancillary_terminal_gate_preserves_other_pending_recovery_contexts() {
        use crate::state::ProtectionNoticeDetail;
        use fadda_undelete::{
            ByteBackupOutcome, DiskHealthInfo, DiskHealthStatus, VaultSnapshotSummary,
        };
        use std::sync::mpsc::{self, TryRecvError};

        fn health(index: u32, status: DiskHealthStatus) -> DiskHealthInfo {
            DiskHealthInfo {
                index,
                status,
                device_path: format!("synthetic-{index}"),
                model: "Synthetic disk".into(),
                size_bytes: 1,
            }
        }

        fn event(kind: usize) -> WorkerEvent {
            match kind {
                0 => WorkerEvent::DiskHealthLoaded(vec![health(1, DiskHealthStatus::Warning)]),
                1 => WorkerEvent::VaultSnapshotDone(Ok(VaultSnapshotSummary {
                    copied_files: 1,
                    copied_bytes: 8,
                    same_length_unverified_entries: 0,
                    vault_dir: PathBuf::from("synthetic-vault"),
                    message_ar: "synthetic vault receipt".into(),
                })),
                2 => WorkerEvent::ByteBackupDone(Ok(ByteBackupOutcome {
                    output_path: PathBuf::from("synthetic-image"),
                    bytes_imaged: 37,
                    sha256: String::new(),
                    message_ar: "synthetic image receipt".into(),
                })),
                _ => unreachable!(),
            }
        }

        fn fixture(activity: Option<UndeleteActivity>) -> AppState {
            let mut state = AppState::demo_preview("synthetic".into(), false);
            state.tab = ActiveTab::Cleaner;
            state.undelete_activity = None;
            // The public event interface intentionally still supports the
            // legacy direct health display receipt. Seed historical data only.
            state.apply_event(WorkerEvent::DiskHealthLoaded(vec![health(
                0,
                DiskHealthStatus::NoWarning,
            )]));
            state.note_undelete_enqueue(UndeleteActivity::VaultSnapshot, true);
            state.apply_event(WorkerEvent::VaultSnapshotDone(Err(
                "prior vault error".into()
            )));
            state.note_undelete_enqueue(
                UndeleteActivity::Save {
                    destination: PathBuf::from("prior-synthetic-destination"),
                    selected_source_letter: None,
                },
                true,
            );
            state.apply_event(WorkerEvent::UndeleteRecovered {
                ok_cnt: 0,
                uncertain_cnt: 0,
                fail_cnt: 1,
                first_error: Some("prior synthetic save error".into()),
                single_saved_name: None,
            });
            let image_pending = matches!(&activity, Some(UndeleteActivity::ByteBackup { .. }));
            if let Some(activity) = activity {
                state.note_undelete_enqueue(activity, true);
            }
            if image_pending {
                // Original accepted image source remains frozen by the existing
                // typed activity, even though the displayed source changed.
                state.set_undelete_source_drive("H".into());
            }
            state.can_undo = true;
            state.completed_clean_scan = Some(73);
            state
                .selected_safe_paths
                .insert(state.analyzed_items[0].path.clone());
            state.set_current_scroll(15.0);
            state
        }

        let snapshot = |state: &AppState| {
            (
                state.undelete_activity.clone(),
                state.undelete_status.clone(),
                (
                    state.disk_health_loaded,
                    state.disk_health_status.clone(),
                    state
                        .disk_health
                        .iter()
                        .map(|row| {
                            (
                                row.index,
                                row.status,
                                row.device_path.clone(),
                                row.model.clone(),
                                row.size_bytes,
                            )
                        })
                        .collect::<Vec<_>>(),
                ),
                state.protection_notice.as_ref().map(|notice| {
                    (
                        notice.status.clone(),
                        notice.detail.as_ref().map(|detail| match detail {
                            ProtectionNoticeDetail::ImageOutput(path) => (Some(path.clone()), None),
                            ProtectionNoticeDetail::ImageError(error) => {
                                (None, Some(error.clone()))
                            }
                        }),
                    )
                }),
                state.visible_recovery_save_details().map(|details| {
                    (
                        details.destination.clone(),
                        details.single_saved_name.clone(),
                        details.first_error.clone(),
                    )
                }),
                state.undelete_report.as_ref().map(|report| {
                    (
                        report.drive_letter.clone(),
                        report
                            .files
                            .iter()
                            .map(|entry| {
                                (
                                    entry.id.clone(),
                                    entry.original_path.clone(),
                                    entry.source_drive.clone(),
                                    entry.size_bytes,
                                )
                            })
                            .collect::<Vec<_>>(),
                    )
                }),
                (
                    state.selected_undelete_ids.clone(),
                    state.selected_safe_paths.clone(),
                    state.selected_smart_ids.clone(),
                    state.pending_clean.clone(),
                    state.cleaner_busy,
                ),
            )
        };

        let _com = init_com();
        let contexts = [
            None,
            Some(UndeleteActivity::Scan {
                source_drive: "C".into(),
            }),
            Some(UndeleteActivity::Save {
                destination: PathBuf::from("current-synthetic-destination"),
                selected_source_letter: None,
            }),
            Some(UndeleteActivity::DiskHealth),
            Some(UndeleteActivity::VaultSnapshot),
            Some(UndeleteActivity::ByteBackup {
                source_drive: "E".into(),
            }),
        ];
        let mut admitted = 0;
        let mut rejected = 0;
        for (index, context) in contexts.into_iter().enumerate() {
            for kind in 0..3 {
                // Open inert inbox only. No command is processed or worker started.
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (evt_tx, evt_rx) = mpsc::channel();
                let state = fixture(context.clone());
                let mut expected = fixture(context.clone());
                let matches = matches!((index, kind), (3, 0) | (4, 1) | (5, 2));
                if matches {
                    expected.apply_event(event(kind));
                    admitted += 1;
                } else {
                    rejected += 1;
                }
                let mut host = synthetic_host(state, cmd_tx, evt_rx);
                host.last_scene = Some(build_scene(
                    &host.state,
                    host.width_dip,
                    host.height_dip,
                    None,
                    None,
                ));
                let prior_cmds = host.last_scene.as_ref().unwrap().cmds.clone();
                host.keyboard_focus = Some(UiAction::RunAnalyze);
                host.pressed = Some(UiAction::RunUndo);
                host.hovered = Some(UiAction::ToggleTheme);
                host.scroll_continuation =
                    Some(PointerScrollContinuation::Wheel { max_scroll: 50.0 });
                let prior_scroll = host.state.current_scroll();
                let invalidations = host.invalidation_requests.get();

                evt_tx
                    .send(DesktopWorkerMessage::Event {
                        event: Box::new(event(kind)),
                        archive_written_prefix: None,
                        archive_stop_evidence: None,
                        analyze_ready_at: None,
                    })
                    .unwrap();
                host.poll_worker();
                assert_eq!(
                    snapshot(&host.state),
                    snapshot(&expected),
                    "context {index}, terminal {kind}"
                );
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
                if matches {
                    assert!(!host.state.undelete_busy());
                    assert!(host.last_scene.is_none());
                } else {
                    assert_eq!(host.last_scene.as_ref().unwrap().cmds, prior_cmds);
                    assert_eq!(host.keyboard_focus, Some(UiAction::RunAnalyze));
                    assert_eq!(host.pressed, Some(UiAction::RunUndo));
                    assert_eq!(host.hovered, Some(UiAction::ToggleTheme));
                    assert!(host.scroll_continuation.is_some());
                    assert_eq!(host.state.current_scroll(), prior_scroll);
                    assert_eq!(host.invalidation_requests.get(), invalidations);
                    if matches!(index, 1 | 2) {
                        assert!(host.state.pending_recovery_request());
                        for action in [
                            UiAction::RequestConfirmClean,
                            UiAction::ConfirmClean,
                            UiAction::RunUndo,
                            UiAction::QuarantineSelectedSmart,
                            UiAction::QuarantineTreePath(PathBuf::from("synthetic")),
                        ] {
                            host.handle_action(action);
                            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
                        }
                        assert_eq!(snapshot(&host.state), snapshot(&expected));
                    }
                }
            }
        }
        assert_eq!((admitted, rejected), (3, 15));
    }

    #[test]
    fn native_pending_recovery_denies_stale_cleaner_mutations_before_dispatch() {
        use crate::state::{UndeleteCategoryFilter, UndeleteSubTab};
        use fadda_core::{
            DriveInventoryReport, FileCandidateCoverage, SmartFileCategory, SmartFinding,
            TreeNodeSummary,
        };
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        for save in [false, true] {
            for switch_source in [false, true] {
                // Only an inert channel: no WorkerCmd is processed and no worker
                // or backend exists. Exercise the existing native enqueue path.
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (evt_tx, evt_rx) = mpsc::channel();
                let mut state = AppState::demo_preview("synthetic".into(), false);
                state.tab = ActiveTab::Undelete;
                state.undelete_subtab = UndeleteSubTab::Recovery;
                state.undelete_filter = UndeleteCategoryFilter::All;
                state.undelete_source_drive = state
                    .undelete_report
                    .as_ref()
                    .expect("synthetic report")
                    .drive_letter
                    .clone();
                state.undelete_dest_dir = r"G:\SyntheticRecovered".into();
                state.selected_undelete_ids.clear();
                state.toggle_visible_undelete_entries();
                let selected_recovery = state.selected_undelete_ids.clone();
                let expected_ids: Vec<_> = state
                    .undelete_entries_to_recover()
                    .iter()
                    .map(|entry| entry.id.clone())
                    .collect();
                assert!(!expected_ids.is_empty());
                let frozen_source = state.undelete_source_drive.clone();
                let frozen_destination = PathBuf::from(&state.undelete_dest_dir);
                let mut host = synthetic_host(state, cmd_tx, evt_rx);
                host.handle_action(if save {
                    UiAction::RunUndeleteRecover
                } else {
                    UiAction::RunUndeleteQuick
                });
                match cmd_rx.try_recv().expect("existing Recovery enqueue") {
                    WorkerCmd::UndeleteQuick(source) if !save => {
                        assert_eq!(source, frozen_source);
                    }
                    WorkerCmd::UndeleteRecover { entries, dest_dir } if save => {
                        assert_eq!(
                            entries
                                .iter()
                                .map(|entry| entry.id.clone())
                                .collect::<Vec<_>>(),
                            expected_ids
                        );
                        assert_eq!(dest_dir, frozen_destination);
                    }
                    _ => panic!("unexpected inert Recovery request"),
                }
                assert_eq!(host.state.selected_undelete_ids, selected_recovery);
                assert!(host.state.pending_recovery_request());
                if save {
                    assert!(matches!(
                        host.state.undelete_activity,
                        Some(UndeleteActivity::Save {
                            selected_source_letter: Some('C'),
                            ..
                        })
                    ));
                }
                if switch_source {
                    host.handle_action(UiAction::SelectUndeleteSource("Z".into()));
                    assert!(host.state.undelete_report.is_none());
                    assert!(host.state.pending_recovery_request());
                }
                host.handle_action(UiAction::SwitchTab(ActiveTab::Cleaner));
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

                host.state.cleaner_subtab = CleanerSubTab::Safe;
                host.state.cleaner_drive = "G".into();
                host.state.completed_clean_scan = Some(73);
                let safe = PathBuf::from(r"G:\Fixture\safe-review");
                host.state.analyzed_items[0].path = safe.clone();
                host.state.selected_safe_paths.clear();
                host.state.selected_safe_paths.insert(safe);
                host.state.can_undo = true;
                let smart = SmartFinding {
                    id: "eligible-review".into(),
                    path: PathBuf::from(r"G:\Fixture\eligible-review"),
                    name: "eligible-review".into(),
                    size_bytes: 2 * 1024 * 1024,
                    file_count: 1,
                    age_days: 1,
                    category: SmartFileCategory::OldInstaller,
                    reason_ar: "مراجعة".into(),
                    is_dir: false,
                    review_origin: fadda_core::SmartReviewOrigin::Unavailable,
                    selected: false,
                };
                assert!(smart.offers_manual_quarantine());
                host.state.selected_smart_ids.insert(smart.id.clone());
                host.state.inventory = Some(DriveInventoryReport {
                    drive_letter: "G".into(),
                    total_files: 1,
                    total_dirs: 1,
                    total_bytes: 4 * 1024 * 1024,
                    file_candidate_coverage: FileCandidateCoverage::RecordedBounded { retained: 1 },
                    smart_findings: vec![smart],
                    ..Default::default()
                });
                let tree = PathBuf::from("fixture-cleaner-tree-review");
                assert!(fadda_core::tree_path_offers_manual_quarantine(&tree));
                host.state.tree_nodes = vec![TreeNodeSummary {
                    frn: 10,
                    parent_frn: 5,
                    name: "fixture-folder".into(),
                    full_path: tree.clone(),
                    size_bytes: 8192,
                    pct_of_drive: None,
                    file_count: 1,
                    is_dir: true,
                    mtime_secs: 0,
                }];

                assert!(host.state.pending_clean.is_none());
                host.handle_action(UiAction::RequestConfirmClean);
                assert!(host.state.pending_clean.is_none());
                // Fabricate a stale previously presented confirmation using
                // the existing state helper, not a new native request.
                host.state.begin_safe_preview();
                let pending = host
                    .state
                    .pending_clean
                    .clone()
                    .expect("stale confirmation fixture");
                let selected_safe = host.state.selected_safe_paths.clone();
                let selected_smart = host.state.selected_smart_ids.clone();
                let selected_undelete = host.state.selected_undelete_ids.clone();
                let activity = host.state.undelete_activity.clone();
                let status = host.state.undelete_status.clone();
                for route in [ActiveTab::Cleaner, ActiveTab::Settings] {
                    host.state.tab = route; // Additional stale direct-action route fixture.
                    for action in [
                        UiAction::RequestConfirmClean,
                        UiAction::ConfirmClean,
                        UiAction::RunUndo,
                        UiAction::QuarantineSelectedSmart,
                        UiAction::QuarantineTreePath(tree.clone()),
                    ] {
                        host.handle_action(action);
                        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
                        assert_eq!(host.state.pending_clean.as_ref(), Some(&pending));
                        assert_eq!(host.state.selected_safe_paths, selected_safe);
                        assert_eq!(host.state.selected_smart_ids, selected_smart);
                        assert_eq!(host.state.selected_undelete_ids, selected_undelete);
                        assert_eq!(host.state.undelete_activity, activity);
                        assert_eq!(host.state.undelete_status, status);
                        assert!(!host.state.cleaner_busy);
                    }
                }

                // Local Cancel and selection retain their existing behavior.
                host.state.tab = ActiveTab::Cleaner;
                host.handle_action(UiAction::CancelConfirmClean);
                assert!(host.state.pending_clean.is_none());
                host.handle_action(UiAction::ToggleSafeItem(0));
                assert!(host.state.selected_safe_paths.is_empty());
                host.handle_action(UiAction::ToggleSafeItem(0));
                assert_eq!(host.state.selected_safe_paths, selected_safe);
                assert!(host.state.pending_recovery_request());
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

                // Consume only the corresponding existing synthetic terminal
                // event. Existing Save/Scan settlement owns the transition.
                let event = if save {
                    WorkerEvent::UndeleteRecovered {
                        ok_cnt: 0,
                        uncertain_cnt: 0,
                        fail_cnt: 1,
                        first_error: Some("synthetic save failure".into()),
                        single_saved_name: None,
                    }
                } else {
                    WorkerEvent::UndeleteScanned(Err("synthetic scan failure".into()))
                };
                evt_tx
                    .send(DesktopWorkerMessage::Event {
                        event: Box::new(event),
                        archive_written_prefix: None,
                        archive_stop_evidence: None,
                        analyze_ready_at: None,
                    })
                    .unwrap();
                host.poll_worker();
                assert!(!host.state.pending_recovery_request());
                assert!(!host.state.undelete_busy());
                if save {
                    let receipt = host
                        .state
                        .visible_recovery_save_details()
                        .expect("bound error receipt");
                    assert_eq!(receipt.destination.as_ref(), Some(&frozen_destination));
                    assert_eq!(receipt.selected_source_letter, Some('C'));
                    assert_eq!(host.state.selected_undelete_ids, selected_undelete);
                    assert_eq!(host.state.undelete_report.is_some(), !switch_source);
                }
                // An idle command remains subject to its original guard, even
                // if a held report survives. It is only sent to the inert inbox.
                host.handle_action(UiAction::RunUndo);
                assert!(matches!(cmd_rx.try_recv(), Ok(WorkerCmd::Undo)));
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            }
        }
    }

    #[test]
    fn recovery_preview_reveals_card_restores_latest_row_and_retires_scope() {
        use crate::state::{UndeleteCategoryFilter, UndeleteSubTab};
        use fadda_undelete::{PayloadLocation, Recoverability};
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
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_filter = UndeleteCategoryFilter::All;
        let report = state.undelete_report.as_mut().expect("synthetic report");
        let seed = report.files[0].clone();
        report.files = (0..40)
            .map(|i| {
                let mut row = seed.clone();
                row.id = format!("review-{i:02}");
                row.name = format!("ملف-{i:02}.{}", if i % 2 == 0 { "png" } else { "txt" });
                row.extension = if i % 2 == 0 { "png" } else { "txt" }.into();
                row.category = if i % 2 == 0 { "image" } else { "document" }.into();
                row.recoverability = Recoverability::Recoverable;
                row.payload = PayloadLocation::Missing;
                row.original_path = None;
                row
            })
            .collect();
        state.selected_undelete_ids.clear();
        state.selected_undelete_ids.insert("review-01".into());
        let selected = state.selected_undelete_ids.clone();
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

        let position = |host: &mut WindowHost, id: &str, y: f32| {
            let scene = host.cleaner_keyboard_scene();
            let offset = scene
                .restore_recovery_preview_row(id, y)
                .expect("uncut synthetic row geometry");
            host.state.set_current_scroll(offset);
        };
        let visible_action = |scene: &Scene, id: &str| {
            let action = UiAction::ToggleUndeletePreview(id.into());
            let hit = scene
                .hits
                .iter()
                .find(|hit| hit.action == action)
                .expect("visible Preview or Close");
            assert_eq!(
                scene.hit_test(hit.rect.x + hit.rect.w / 2.0, hit.rect.y + hit.rect.h / 2.0),
                Some(&action)
            );
            (action, hit.rect)
        };
        let click = |host: &mut WindowHost, id: &str| {
            let scene = host.cleaner_keyboard_scene();
            let (action, rect) = visible_action(&scene, id);
            host.handle_action(action);
            rect
        };
        let card_visible = |host: &WindowHost, id: &str, name: &str| {
            let scene = host.cleaner_keyboard_scene();
            let title = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: true,
                        ..
                    } if text == "معاينة دليل الفحص" => Some(*rect),
                    _ => None,
                })
                .expect("evidence heading");
            let shown_name = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. }
                        if text == name
                            && rect.y >= title.bottom()
                            && rect.y <= title.bottom() + 32.0 =>
                    {
                        Some(*rect)
                    }
                    _ => None,
                })
                .expect("name in evidence card");
            let (_, close) = visible_action(&scene, id);
            for rect in [title, shown_name, close] {
                assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
            }
            assert_eq!(host.state.undelete_preview_id.as_deref(), Some(id));
            assert_eq!(host.state.selected_undelete_ids, selected);
            assert!(scene
                .reveal_recovery_preview_card()
                .is_some_and(|offset| (offset - host.state.current_scroll()).abs() < 0.5));
        };

        let late = "review-35";
        let second = "review-20";
        position(&mut host, late, 120.0);
        let original_scroll = host.state.current_scroll();
        let original_y = click(&mut host, late).y;
        assert!((original_y - 120.0).abs() < 0.5);
        card_visible(&host, late, "ملف-35.txt");
        assert!(host.state.current_scroll() < original_scroll);
        click(&mut host, late); // Close, with the original opener far below the card.
        assert!(host.state.undelete_preview_id.is_none());
        assert!(host.state.undelete_preview_return.is_none());
        assert!((host.state.current_scroll() - original_scroll).abs() < 0.5);
        assert!(
            (visible_action(&host.cleaner_keyboard_scene(), late).1.y - original_y).abs() < 0.5
        );
        assert_eq!(host.state.selected_undelete_ids, selected);

        // Switch to a different row while the earlier card exists. Close must
        // restore the latest opener, not the first row or the card's scroll.
        click(&mut host, late);
        position(&mut host, second, 180.0);
        assert!((click(&mut host, second).y - 180.0).abs() < 0.5);
        card_visible(&host, second, "ملف-20.png");
        assert_eq!(
            host.state
                .undelete_preview_return
                .as_ref()
                .map(|a| a.0.as_str()),
            Some(second)
        );
        click(&mut host, second);
        assert!((visible_action(&host.cleaner_keyboard_scene(), second).1.y - 180.0).abs() < 0.5);
        assert_eq!(host.state.selected_undelete_ids, selected);

        // A partially clipped opener still restores a fully reachable button.
        // Use a middle row: a late row can be clamped before reaching y=8.
        position(&mut host, second, 8.0);
        assert!((visible_action(&host.cleaner_keyboard_scene(), second).1.y - 8.0).abs() < 0.5);
        host.state
            .set_current_scroll(host.state.current_scroll() + 18.0);
        let clipped = click(&mut host, second);
        assert_eq!(clipped.y, 0.0);
        assert!(clipped.h < 28.0);
        card_visible(&host, second, "ملف-20.png");
        click(&mut host, second);
        assert!((visible_action(&host.cleaner_keyboard_scene(), second).1.y - 8.0).abs() < 0.5);

        // Navigating away clears the page-local card and return anchor. A stale
        // click cannot alter the other page or revive the former selection.
        position(&mut host, late, 120.0);
        click(&mut host, late);
        host.handle_action(UiAction::SwitchTab(ActiveTab::Settings));
        let away_scroll = host.state.current_scroll();
        host.handle_action(UiAction::ToggleUndeletePreview(late.into()));
        assert_eq!(host.state.current_scroll(), away_scroll);
        assert!(
            host.state.undelete_preview_id.is_none()
                && host.state.undelete_preview_return.is_none()
        );
        host.handle_action(UiAction::SwitchTab(ActiveTab::Undelete));
        assert!(host
            .cleaner_keyboard_scene()
            .reveal_recovery_preview_card()
            .is_none());
        position(&mut host, late, 120.0);
        click(&mut host, late);
        host.handle_action(UiAction::SetUndeleteSubTab(UndeleteSubTab::Protection));
        host.handle_action(UiAction::ToggleUndeletePreview(late.into()));
        assert!(
            host.state.undelete_preview_id.is_none()
                && host.state.undelete_preview_return.is_none()
        );
        host.handle_action(UiAction::SetUndeleteSubTab(UndeleteSubTab::Recovery));
        assert_eq!(host.state.selected_undelete_ids, selected);

        // Simulate an accepted pending event without dispatching any actual
        // Scan/Save or opening a file. Old report and stale clicks cannot show a card.
        position(&mut host, late, 120.0);
        click(&mut host, late);
        let replacement = host.state.undelete_report.as_ref().unwrap().clone();
        host.state.note_undelete_enqueue(
            UndeleteActivity::Scan {
                source_drive: "C".into(),
            },
            true,
        );
        assert!(
            host.state.undelete_preview_id.is_none()
                && host.state.undelete_preview_return.is_none()
        );
        host.handle_action(UiAction::ToggleUndeletePreview(late.into()));
        assert!(host.state.undelete_preview_id.is_none());
        host.state.undelete_preview_id = Some(late.into()); // Independently test the busy render guard.
        assert!(host
            .cleaner_keyboard_scene()
            .reveal_recovery_preview_card()
            .is_none());
        host.state
            .apply_event(WorkerEvent::UndeleteScanned(Ok(replacement)));
        assert!(
            host.state.undelete_preview_id.is_none()
                && host.state.undelete_preview_return.is_none()
        );
        assert!(host
            .cleaner_keyboard_scene()
            .reveal_recovery_preview_card()
            .is_none());

        position(&mut host, late, 120.0);
        click(&mut host, late);
        host.handle_action(UiAction::SetUndeleteFilter(UndeleteCategoryFilter::Images));
        assert!(
            host.state.undelete_preview_id.is_none()
                && host.state.undelete_preview_return.is_none()
        );
        assert!(host
            .cleaner_keyboard_scene()
            .reveal_recovery_preview_card()
            .is_none());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    // Test-only message endpoint: no visible window, worker thread or disk
    // access. Avoid calling InvalidateRect with a null HWND. The host is boxed
    // by each caller and all direct dispatches use its stable address.
    struct SyntheticFocusWindow(HWND);

    impl Drop for SyntheticFocusWindow {
        fn drop(&mut self) {
            unsafe {
                SetWindowLongPtrW(self.0, GWLP_USERDATA, 0);
                let _ = KillTimer(self.0, ANIM_TIMER_ID);
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.0);
            }
        }
    }

    fn attach_synthetic_focus_window(
        host: &mut WindowHost,
    ) -> (SyntheticFocusWindow, *mut WindowHost) {
        use windows::Win32::UI::WindowsAndMessaging::HWND_MESSAGE;

        let class = to_wide("STATIC");
        let instance = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let hwnd = unsafe {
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
        .expect("owned message-only synthetic endpoint");
        host.hwnd = hwnd;
        let ptr = std::ptr::from_mut(host);
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize) };
        assert_eq!(
            unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) },
            ptr as isize
        );
        (SyntheticFocusWindow(hwnd), ptr)
    }

    fn stale_pointer_fixture_hit(host: &mut WindowHost, action: &UiAction) -> (f32, f32) {
        let scene = host.prepare_paint_scene();
        let hit = scene
            .hits
            .iter()
            .find(|hit| &hit.action == action)
            .expect("current synthetic pointer action");
        let x = hit.rect.x + hit.rect.w * 0.5;
        let y = hit.rect.y + hit.rect.h * 0.5;
        assert_eq!(scene.hit_test(x, y), Some(action));
        // Inject successful publication, not an actual HWND render or EndDraw.
        host.publish_pointer_scene(Some(scene));
        (x, y)
    }

    fn stale_pointer_selected_cleaner_state() -> AppState {
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Safe;
        let drive = state.cleaner_drive.clone();
        let items = state.analyzed_items.clone();
        let summary = crate::UiSummary::from_items(&items, 1, false, None, None, None);
        let scan_id = state.begin_clean_scan();
        state.apply_event(WorkerEvent::Analyzed {
            drive,
            scan_id,
            summary,
            items,
            inventory: None,
            has_quarantine: false,
        });
        state.toggle_safe_item(0);
        assert_eq!(state.completed_clean_scan, Some(scan_id));
        assert_eq!(state.selected_safe_paths.len(), 1);
        state
    }

    #[test]
    fn native_pointer_frame_retires_resize_async_and_failed_publication() {
        use crate::state::{archive_test_drive, HomeGoal};
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.apply_drives(vec![archive_test_drive("C")], false);
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let (window, _ptr) = attach_synthetic_focus_window(&mut host);
        let action = UiAction::OpenHomeGoal(HomeGoal::RecoverDeleted);
        let focus = UiAction::OpenHomeGoal(HomeGoal::ArchiveFiles);
        let scene = host.cleaner_keyboard_scene();
        let scroll = scene.reveal_keyboard_target(&action).unwrap();
        host.state.set_current_scroll(scroll);
        host.keyboard_focus = Some(focus.clone());
        let (old_x, old_y) = stale_pointer_fixture_hit(&mut host, &action);
        host.hovered = Some(action.clone());
        host.pressed = Some(action.clone());

        // Real existing resize handler with no HWND render target. The owned
        // message-only endpoint receives invalidation; no device/worker runs.
        let before = host.invalidation_requests.get();
        host.on_resize(820, 560);
        assert!(host.last_scene.is_none());
        assert!(host.pressed.is_none() && host.hovered.is_none());
        assert!(!host.dragging_scrollbar);
        assert_eq!(host.keyboard_focus, Some(focus.clone()));
        assert_eq!(host.invalidation_requests.get(), before + 1);
        assert_eq!(
            host.matching_pointer_release(Some(action.clone()), old_x, old_y),
            None
        );

        // An input received before a new frame is painted cannot retire the
        // logical keyboard focus or reset an existing scroll to zero.
        host.state.set_current_scroll(31.0);
        let before = host.invalidation_requests.get();
        host.scroll_by(48.0);
        assert_eq!(host.state.current_scroll(), 31.0);
        assert_eq!(host.invalidation_requests.get(), before);
        assert_eq!(
            unsafe { wnd_proc(window.0, WM_LBUTTONDOWN, WPARAM(0), LPARAM(0)) }.0,
            0
        );
        assert!(host.pressed.is_none() && !host.dragging_scrollbar);
        assert_eq!(host.keyboard_focus, Some(focus.clone()));
        assert_eq!(host.invalidation_requests.get(), before);

        // A fresh successful publication admits only a fresh matching latch.
        let scene = host.cleaner_keyboard_scene();
        host.state
            .set_current_scroll(scene.reveal_keyboard_target(&action).unwrap());
        let (x, y) = stale_pointer_fixture_hit(&mut host, &action);
        let retired_press = host.pressed.take();
        assert_eq!(host.matching_pointer_release(retired_press, x, y), None);
        assert_eq!(
            host.matching_pointer_release(Some(action.clone()), x, y),
            Some(action.clone())
        );
        assert_eq!(
            host.matching_pointer_release(Some(focus.clone()), x, y),
            None
        );
        assert_eq!(
            host.matching_pointer_release(Some(action.clone()), -1.0, -1.0),
            None
        );

        // An empty worker poll retains the ordinary current pointer frame.
        host.pressed = Some(action.clone());
        host.hovered = Some(action.clone());
        let before = host.invalidation_requests.get();
        host.poll_worker();
        assert!(host.last_scene.is_some());
        assert_eq!(host.pressed, Some(action.clone()));
        assert_eq!(host.hovered, Some(action.clone()));
        assert_eq!(host.invalidation_requests.get(), before);

        // A real typed synthetic async completion passes through the existing
        // poll path. Home's logical focus policy must stay as before.
        evt_tx
            .send(DesktopWorkerMessage::Event {
                event: Box::new(WorkerEvent::Drives(vec![
                    archive_test_drive("C"),
                    archive_test_drive("G"),
                ])),
                archive_written_prefix: None,
                archive_stop_evidence: None,
                analyze_ready_at: None,
            })
            .unwrap();
        let before = host.invalidation_requests.get();
        host.poll_worker();
        assert_eq!(host.state.drives.len(), 2);
        assert_eq!(host.keyboard_focus, Some(focus.clone()));
        assert!(host.last_scene.is_none());
        assert!(host.pressed.is_none() && host.hovered.is_none());
        assert_eq!(host.invalidation_requests.get(), before + 1);
        assert_eq!(
            host.matching_pointer_release(Some(action.clone()), x, y),
            None
        );

        // Failure of acquisition or EndDraw uses this same publication gate.
        // Inject None, not a pretend D2D error or actual failed draw.
        let scene = host.cleaner_keyboard_scene();
        host.state
            .set_current_scroll(scene.reveal_keyboard_target(&action).unwrap());
        let (x, y) = stale_pointer_fixture_hit(&mut host, &action);
        host.hovered = Some(action.clone());
        host.dragging_scrollbar = true;
        host.publish_pointer_scene(None);
        assert!(!host.dragging_scrollbar && host.hovered.is_none());
        assert!(host.last_scene.is_none() && host.pressed.is_none());
        assert_eq!(host.keyboard_focus, Some(focus));
        assert_eq!(host.matching_pointer_release(Some(action), x, y), None);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_pointer_frame_retires_old_cleanup_request_after_typed_analyze() {
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let state = stale_pointer_selected_cleaner_state();
        let scan_id = state.clean_scan_id;
        let drive = state.cleaner_drive.clone();
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        host.width_dip = 1200.0;
        host.height_dip = 800.0;
        let (_window, _ptr) = attach_synthetic_focus_window(&mut host);
        let action = UiAction::RequestConfirmClean;
        let (x, y) = stale_pointer_fixture_hit(&mut host, &action);
        host.pressed = Some(action.clone());
        host.hovered = Some(action.clone());
        host.keyboard_focus = Some(action.clone());

        evt_tx
            .send(DesktopWorkerMessage::Event {
                event: Box::new(WorkerEvent::Analyzed {
                    drive,
                    scan_id,
                    summary: crate::UiSummary::from_items(&[], 1, false, None, None, None),
                    items: vec![],
                    inventory: None,
                    has_quarantine: false,
                }),
                archive_written_prefix: None,
                archive_stop_evidence: None,
                analyze_ready_at: None,
            })
            .unwrap();
        host.poll_worker();
        assert_eq!(host.state.completed_clean_scan, Some(scan_id));
        assert!(host.state.analyzed_items.is_empty());
        assert!(host.state.selected_safe_paths.is_empty());
        assert!(host.state.pending_clean.is_none());
        // Existing non-Home analyze focus retirement policy remains intact.
        assert!(host.keyboard_focus.is_none());
        assert!(host.last_scene.is_none());
        assert!(host.pressed.is_none() && host.hovered.is_none());
        assert_eq!(
            host.matching_pointer_release(Some(action.clone()), x, y),
            None
        );
        let frame = host.prepare_paint_scene();
        assert!(!frame.hits.iter().any(|hit| hit.action == action));
        host.publish_pointer_scene(Some(frame));
        assert_eq!(host.matching_pointer_release(Some(action), x, y), None);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_pointer_paint_scene_rebuilds_after_scroll_clamp_before_focus_overlay() {
        use std::sync::mpsc;

        let _com = init_com();
        let (cmd_tx, _cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut host = synthetic_host(stale_pointer_selected_cleaner_state(), cmd_tx, evt_rx);
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let stale_scroll = 100_000.0;
        host.state.set_current_scroll(stale_scroll);
        let old = host.cleaner_keyboard_scene();
        // Cleaner now clamps in shared layout before the host commits the
        // offset; merely preparing the logical scene does not mutate state.
        assert!(stale_scroll > old.max_scroll);
        assert_eq!(old.scroll_offset, old.max_scroll);
        assert_eq!(host.state.current_scroll(), stale_scroll);
        let clamped = old.max_scroll;
        host.state.set_current_scroll(clamped);
        let mut expected = host.cleaner_keyboard_scene();
        let (focus, overlay) = expected
            .hits
            .iter()
            .find_map(|hit| {
                expected
                    .keyboard_focus_overlay(&hit.action, host.state.theme)
                    .map(|overlay| (hit.action.clone(), overlay))
            })
            .expect("visible focus target in clamped fixture");
        host.keyboard_focus = Some(focus.clone());
        expected
            .cmds
            .push(DrawCmd::PushClip(expected.content_viewport));
        expected.cmds.push(overlay);
        expected.cmds.push(DrawCmd::PopClip);

        host.state.set_current_scroll(stale_scroll);
        let current = host.prepare_paint_scene();
        assert_eq!(host.state.current_scroll(), clamped);
        assert_eq!(current.scroll_offset, clamped);
        assert_eq!(current.max_scroll, expected.max_scroll);
        assert_eq!(current.content_height, expected.content_height);
        assert_eq!(current.cmds, expected.cmds);
        let hit_geometry = |scene: &Scene| {
            scene
                .hits
                .iter()
                .map(|hit| (hit.action.clone(), hit.rect))
                .collect::<Vec<_>>()
        };
        assert_eq!(hit_geometry(&current), hit_geometry(&expected));
        assert_eq!(host.keyboard_focus, Some(focus));
        host.publish_pointer_scene(Some(current));
        assert_eq!(host.last_scene.as_ref().unwrap().scroll_offset, clamped);
        // Headless scene preparation only; no paint, actual display or input.
        assert!(host.render_target.is_none());
    }

    #[test]
    fn native_pointer_sync_home_navigation_and_focus_scroll_retire_only_old_geometry() {
        use crate::state::{archive_test_drive, HomeGoal, UndeleteSubTab};
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.apply_drives(vec![archive_test_drive("C")], false);
        state.home_more = true;
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let (_window, _ptr) = attach_synthetic_focus_window(&mut host);
        let scene = host.cleaner_keyboard_scene();
        let mut actions = Vec::new();
        while let Some(target) = scene.next_keyboard_target(actions.last(), false) {
            if actions.contains(&target.action) {
                break;
            }
            actions.push(target.action.clone());
            assert!(actions.len() < 64);
        }
        let same = actions
            .iter()
            .find(|action| {
                scene.reveal_keyboard_target(action) == Some(host.state.current_scroll())
                    && scene.hits.iter().any(|hit| hit.action == **action)
            })
            .expect("visible same-scroll Home focus")
            .clone();
        let far = actions
            .iter()
            .find(|action| {
                scene
                    .reveal_keyboard_target(action)
                    .is_some_and(|offset| offset > host.state.current_scroll())
            })
            .expect("offscreen optional Home focus")
            .clone();
        let (old_x, old_y) = stale_pointer_fixture_hit(&mut host, &same);
        host.pressed = Some(same.clone());
        host.hovered = Some(same.clone());
        host.focus_cleaner_target(&scene, &same);
        assert_eq!(host.keyboard_focus, Some(same.clone()));
        assert!(host.last_scene.is_some());
        assert_eq!(host.pressed, Some(same.clone()));
        let next = scene.reveal_keyboard_target(&far).unwrap();
        host.focus_cleaner_target(&scene, &far);
        assert_eq!(host.state.current_scroll(), next);
        assert_eq!(host.keyboard_focus, Some(far));
        assert!(host.last_scene.is_none());
        assert!(host.pressed.is_none() && host.hovered.is_none());
        assert!(host.scroll_continuation.is_none());
        assert_eq!(
            host.matching_pointer_release(Some(same), old_x, old_y),
            None
        );

        // Existing safe Home entry is navigation only, never a scan or action.
        let action = UiAction::OpenHomeGoal(HomeGoal::RecoverDeleted);
        let scene = host.cleaner_keyboard_scene();
        host.state
            .set_current_scroll(scene.reveal_keyboard_target(&action).unwrap());
        let (x, y) = stale_pointer_fixture_hit(&mut host, &action);
        host.pressed = Some(action.clone());
        host.handle_action(action.clone());
        assert_eq!(host.state.tab, ActiveTab::Undelete);
        assert_eq!(host.state.undelete_subtab, UndeleteSubTab::Recovery);
        assert!(host.last_scene.is_none() && host.pressed.is_none());
        assert_eq!(host.matching_pointer_release(Some(action), x, y), None);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_pointer_sync_mock_modal_republication_is_retired_after_action() {
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::demo_preview(r"G:\Fixture".into(), false);
        state.tab = ActiveTab::Undelete;
        state.undelete_dest_dir = r"H:\Previous".into();
        let ids = state.selected_undelete_ids.clone();
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let (_window, _ptr) = attach_synthetic_focus_window(&mut host);
        let picker = UiAction::PickUndeleteFolder;
        let scene = host.cleaner_keyboard_scene();
        host.focus_cleaner_target(&scene, &picker);
        let (x, y) = stale_pointer_fixture_hit(&mut host, &picker);
        host.pressed = Some(picker.clone());
        host.mock_undelete_picker = Some(|host| {
            // Inert mock of an intermediate paint during an existing dialog
            // callback. No actual picker, window render, or OS reentry here.
            assert!(host.last_scene.is_none() && host.pressed.is_none());
            let intermediate = host.prepare_paint_scene();
            host.publish_pointer_scene(Some(intermediate));
            assert!(host.last_scene.is_some());
            Ok(None)
        });
        host.handle_action(picker.clone());
        assert_eq!(host.state.undelete_dest_dir, r"H:\Previous");
        assert_eq!(host.state.selected_undelete_ids, ids);
        assert_eq!(host.state.undelete_picker_notice, None);
        assert_eq!(host.keyboard_focus, Some(picker.clone()));
        assert!(host.last_scene.is_none() && host.pressed.is_none());
        assert_eq!(host.matching_pointer_release(Some(picker), x, y), None);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_pointer_sync_transfer_keyboard_bypass_retires_old_view() {
        use crate::state::{archive_test_drive, TransferSubTab};
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("G")],
            false,
        );
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        let (_window, _ptr) = attach_synthetic_focus_window(&mut host);
        let refresh = UiAction::RefreshTransferHub;
        let archive = UiAction::SetTransferSubTab(TransferSubTab::BackupRestore);
        let receive = UiAction::SetTransferSubTab(TransferSubTab::LanTransfer);
        let (x, y) = stale_pointer_fixture_hit(&mut host, &refresh);
        host.pressed = Some(refresh.clone());
        host.keyboard_focus = Some(receive.clone());
        host.activate_cleaner_keyboard_focus(true);
        assert!(host.last_scene.is_some());
        assert_eq!(host.state.transfer_subtab, TransferSubTab::BackupRestore);
        host.activate_cleaner_keyboard_focus(false);
        assert_eq!(host.state.transfer_subtab, TransferSubTab::LanTransfer);
        assert!(host.last_scene.is_none() && host.pressed.is_none());
        assert!(host.keyboard_focus.is_none());
        assert!(!host.state.transfer_loaded && !host.state.transfer_busy);
        assert_eq!(host.matching_pointer_release(Some(refresh), x, y), None);

        let (x, y) = stale_pointer_fixture_hit(&mut host, &receive);
        host.pressed = Some(receive.clone());
        host.keyboard_focus = Some(archive);
        host.activate_cleaner_keyboard_focus(false);
        assert_eq!(host.state.transfer_subtab, TransferSubTab::BackupRestore);
        assert!(host.last_scene.is_none() && host.pressed.is_none());
        assert!(host.keyboard_focus.is_none());
        assert!(!host.state.transfer_loaded && !host.state.transfer_busy);
        assert_eq!(host.matching_pointer_release(Some(receive), x, y), None);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_archive_preview_first_retires_moved_destination_hit_and_preserves_review_focus() {
        use crate::state::{
            archive_test_drive, ArchiveSourcePathIssue, ArchiveSourcePathObservation,
        };
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("G")],
            false,
        );
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        host.width_dip = 820.0;
        host.height_dip = 560.0;
        let (_window, _ptr) = attach_synthetic_focus_window(&mut host);
        let review = UiAction::ReviewArchiveSourcePaths;
        let confirm = UiAction::ConfirmArchiveTarget("G".into());
        let (old_x, old_y) = stale_pointer_fixture_hit(&mut host, &confirm);
        host.keyboard_focus = Some(review.clone());
        host.pressed = Some(confirm.clone());
        host.hovered = Some(confirm.clone());
        host.activate_cleaner_keyboard_focus(false);
        let Ok(WorkerCmd::ReviewArchiveSourcePaths { request_id }) = cmd_rx.try_recv() else {
            panic!("expected one read-only preview request");
        };
        assert!(host.last_scene.is_none() && host.pressed.is_none() && host.hovered.is_none());
        assert_eq!(host.keyboard_focus, Some(review.clone()));
        assert_eq!(
            host.matching_pointer_release(Some(confirm.clone()), old_x, old_y),
            None
        );

        // The optional disclaimer is fully visible and untrimmed at compact
        // scene size. DirectWrite text metrics only; no native window painting.
        let compact = build_scene(&host.state, 640.0, 460.0, None, None);
        assert_ordered_text_fits(
            &compact,
            "explicit read-only optional Archive source preview",
            &[
                ("المراجعة بتعرض مسارات ويندوز المسجلة فقط، مش قائمة الملفات اللي هتدخل النسخة ولا موافقة على النسخ.", true),
                ("معاينة اختيارية؛ وجود المجلدات وإمكانية القراءة مش متحقق منهم.", true),
            ],
            true,
        );

        let (pending_x, pending_y) = stale_pointer_fixture_hit(&mut host, &confirm);
        assert!(pending_y > old_y);
        host.pressed = Some(confirm.clone());
        host.hovered = Some(confirm.clone());
        // Only a fabricated receipt through the native worker channel.
        let long = format!(r"D:\Synthetic\{}مستندات", "nested\\".repeat(160));
        evt_tx
            .send(DesktopWorkerMessage::Event {
                event: Box::new(WorkerEvent::ArchiveSourcePathsReviewed {
                    request_id,
                    rows: [
                        ArchiveSourcePathObservation::ResolvedPathOnly(long),
                        ArchiveSourcePathObservation::Unresolved(
                            ArchiveSourcePathIssue::LookupFailed,
                        ),
                        ArchiveSourcePathObservation::ResolvedPathOnly(r"E:\Synthetic\صور".into()),
                    ],
                }),
                archive_written_prefix: None,
                archive_stop_evidence: None,
                analyze_ready_at: None,
            })
            .unwrap();
        host.poll_worker();
        assert!(host.last_scene.is_none() && host.pressed.is_none() && host.hovered.is_none());
        assert!(host.scroll_continuation.is_none());
        assert_eq!(host.keyboard_focus, Some(review.clone()));
        assert_eq!(
            host.matching_pointer_release(Some(confirm.clone()), pending_x, pending_y),
            None
        );

        // The long row has a bounded, explicitly local full-path reader.
        let row = ArchivePathRow::Documents;
        let open = UiAction::ArchiveSourcePathReader {
            request_id,
            row,
            page: None,
            command: ArchivePathCommand::Open,
        };
        let current = host.cleaner_keyboard_scene();
        assert!(current.keyboard_target(&open).is_some());
        host.focus_cleaner_target(&current, &open);
        let (open_x, open_y) = stale_pointer_fixture_hit(&mut host, &open);
        host.pressed = Some(open.clone());
        host.activate_cleaner_keyboard_focus(false);
        assert!(host.last_scene.is_none() && host.pressed.is_none());
        assert_eq!(
            host.matching_pointer_release(Some(open.clone()), open_x, open_y),
            None
        );
        assert_eq!(
            host.state.archive_path_viewer().unwrap().reader.current(),
            0
        );
        let close_first = UiAction::ArchiveSourcePathReader {
            request_id,
            row,
            page: Some(0),
            command: ArchivePathCommand::Close,
        };
        assert_eq!(host.keyboard_focus, Some(close_first));
        let next = UiAction::ArchiveSourcePathReader {
            request_id,
            row,
            page: Some(0),
            command: ArchivePathCommand::Next,
        };
        let scene = host.cleaner_keyboard_scene();
        assert!(!scene.hits.iter().any(|hit| matches!(
            hit.action,
            UiAction::ArchiveSourcePathReader {
                command: ArchivePathCommand::Previous | ArchivePathCommand::First,
                ..
            }
        )));
        host.focus_cleaner_target(&scene, &next);
        let (next_x, next_y) = stale_pointer_fixture_hit(&mut host, &next);
        host.pressed = Some(next.clone());
        host.activate_cleaner_keyboard_focus(false);
        assert!(host.last_scene.is_none() && host.pressed.is_none());
        assert_eq!(
            host.matching_pointer_release(Some(next), next_x, next_y),
            None
        );
        assert_eq!(
            host.state.archive_path_viewer().unwrap().reader.current(),
            1
        );
        assert!(!host.state.can_archive_path_reader_action(
            request_id,
            row,
            Some(0),
            ArchivePathCommand::Next
        ));
        let next_page = UiAction::ArchiveSourcePathReader {
            request_id,
            row,
            page: Some(1),
            command: ArchivePathCommand::Next,
        };
        assert_eq!(host.keyboard_focus, Some(next_page));
        let close = UiAction::ArchiveSourcePathReader {
            request_id,
            row,
            page: Some(1),
            command: ArchivePathCommand::Close,
        };
        let scene = host.cleaner_keyboard_scene();
        host.focus_cleaner_target(&scene, &close);
        host.activate_cleaner_keyboard_focus(false);
        assert!(host.state.archive_path_viewer().is_none());
        assert_eq!(host.keyboard_focus, Some(open));
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        // Return to the original top-of-preview geometry for destination checks.
        host.state.set_current_scroll(0.0);
        host.retire_pointer_scene();
        host.keyboard_focus = Some(review.clone());
        let received = host.prepare_paint_scene();
        assert!(received.keyboard_target(&review).is_some());
        assert!(received.keyboard_target(&confirm).is_none());
        assert!(received.hits.iter().all(|hit| hit.action != confirm));
        let max_scroll = received.max_scroll;
        assert!(max_scroll > 0.0);
        let button_text = received
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } if text == "اعتمد قرص الحفظ" => {
                    Some(*rect)
                }
                _ => None,
            })
            .expect("destination action drawn below preview");
        let scroll = (button_text.bottom() + 8.0 - received.content_viewport.bottom())
            .clamp(0.0, max_scroll);
        host.publish_pointer_scene(Some(received));
        assert_eq!(
            host.matching_pointer_release(Some(confirm.clone()), pending_x, pending_y),
            None
        );
        host.scroll_by(scroll);
        assert!(host.last_scene.is_none() && host.scroll_continuation.is_some());
        let (current_x, current_y) = stale_pointer_fixture_hit(&mut host, &confirm);
        assert_eq!(
            host.matching_pointer_release(Some(confirm.clone()), current_x, current_y),
            Some(confirm)
        );
        assert_eq!(host.state.archive_reviewed_target(), None);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        // Model a shorter preview replacing a stale large numerical extent.
        // No Create or destination confirmation is dispatched.
        let tx = host.cmd_tx.clone();
        host.state.request_archive_source_paths(&tx);
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WorkerCmd::ReviewArchiveSourcePaths { .. })
        ));
        host.retire_pointer_scene();
        let old_scroll = host.state.current_scroll();
        let shorter = host.prepare_paint_scene();
        assert!(old_scroll > shorter.max_scroll);
        assert_eq!(host.state.current_scroll(), shorter.max_scroll);
        assert_eq!(shorter.scroll_offset, shorter.max_scroll);
        assert!(shorter.keyboard_target(&review).is_none());
        assert_eq!(host.keyboard_focus, Some(review));
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_pointer_sync_scroll_burst_keeps_only_inert_extent_until_paint() {
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut host = Box::new(synthetic_host(
            stale_pointer_selected_cleaner_state(),
            cmd_tx,
            evt_rx,
        ));
        host.width_dip = 820.0;
        host.height_dip = 460.0;
        let (_window, _ptr) = attach_synthetic_focus_window(&mut host);
        let action = UiAction::RunAnalyze;
        let (x, y) = stale_pointer_fixture_hit(&mut host, &action);
        let max_scroll = host.last_scene.as_ref().unwrap().max_scroll;
        assert!(max_scroll > 48.0);
        host.pressed = Some(action.clone());
        host.hovered = Some(action.clone());
        let mut expected = host.state.current_scroll();
        for delta in [48.0_f32, 48.0, 2048.0, -48.0] {
            let next = (expected + delta).clamp(0.0, max_scroll);
            let changed = (next - expected).abs() > 0.1;
            let before = host.invalidation_requests.get();
            host.scroll_by(delta);
            if changed {
                expected = next;
            }
            assert_eq!(host.state.current_scroll(), expected);
            assert_eq!(
                host.invalidation_requests.get(),
                before + usize::from(changed)
            );
            assert!(host.last_scene.is_none() && host.pressed.is_none());
            assert!(host.hovered.is_none());
            assert_eq!(
                host.scroll_continuation,
                Some(PointerScrollContinuation::Wheel { max_scroll })
            );
            assert_eq!(
                host.matching_pointer_release(Some(action.clone()), x, y),
                None
            );
        }
        let current = host.prepare_paint_scene();
        assert_eq!(current.scroll_offset, expected);
        host.publish_pointer_scene(Some(current));
        assert_eq!(host.last_scene.as_ref().unwrap().scroll_offset, expected);
        assert!(host.scroll_continuation.is_none());

        // A new wheel burst has an extent. Unrelated resize cancels that
        // extent; Phase A's no-frame/no-context early return still holds.
        host.scroll_by(-48.0);
        assert!(host.scroll_continuation.is_some());
        host.on_resize(820, 560);
        let old = host.state.current_scroll();
        let before = host.invalidation_requests.get();
        host.scroll_by(48.0);
        assert_eq!(host.state.current_scroll(), old);
        assert_eq!(host.invalidation_requests.get(), before);
        assert!(host.last_scene.is_none() && host.scroll_continuation.is_none());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_pointer_sync_drag_metrics_and_capture_loss_never_publish_hits_mid_drag() {
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut host = Box::new(synthetic_host(
            stale_pointer_selected_cleaner_state(),
            cmd_tx,
            evt_rx,
        ));
        host.width_dip = 820.0;
        host.height_dip = 460.0;
        let (window, _ptr) = attach_synthetic_focus_window(&mut host);
        let action = UiAction::RunAnalyze;
        let (x, y) = stale_pointer_fixture_hit(&mut host, &action);
        let sb = host.last_scene.as_ref().unwrap().scrollbar.clone().unwrap();
        let start_y = sb.thumb.y + sb.thumb.h * 0.5;
        let start_scroll = host.state.current_scroll();
        let travel = (sb.track.h - sb.thumb.h).max(1.0);
        host.pressed = Some(action.clone());
        host.hovered = Some(action.clone());
        // Pure gesture transition: no SetCapture call in this test.
        host.begin_scrollbar_drag(start_y, sb.max_scroll, travel);
        assert!(host.dragging_scrollbar && host.last_scene.is_none());
        assert!(host.pressed.is_none() && host.hovered.is_none());
        assert_eq!(
            host.matching_pointer_release(Some(action.clone()), x, y),
            None
        );
        let y1 = start_y + travel * 0.25;
        host.drag_scrollbar_to(y1);
        let expected =
            (start_scroll + ((y1 - start_y) / travel) * sb.max_scroll).clamp(0.0, sb.max_scroll);
        assert_eq!(host.state.current_scroll(), expected);
        assert!(host.last_scene.is_none());

        // Actual scene geometry, injected successful draw. Its scroll
        // dimensions are inert continuation, not published pointer authority.
        let drawn = host.prepare_paint_scene();
        let latest = drawn.scrollbar.clone().unwrap();
        let latest_travel = (latest.track.h - latest.thumb.h).max(1.0);
        host.publish_pointer_scene(Some(drawn));
        assert!(host.last_scene.is_none() && host.dragging_scrollbar);
        assert_eq!(
            host.scroll_continuation,
            Some(PointerScrollContinuation::Drag {
                max_scroll: latest.max_scroll,
                travel: latest_travel,
            })
        );
        let y2 = start_y + latest_travel * 0.5;
        host.drag_scrollbar_to(y2);
        let expected = (start_scroll + ((y2 - start_y) / latest_travel) * latest.max_scroll)
            .clamp(0.0, latest.max_scroll);
        assert_eq!(host.state.current_scroll(), expected);
        let expected_wheel = (expected + 20.0).clamp(0.0, latest.max_scroll);
        host.scroll_by(20.0);
        assert_eq!(host.state.current_scroll(), expected_wheel);
        assert!(host.last_scene.is_none() && host.dragging_scrollbar);

        // Normal release clears the latch BEFORE the existing native release
        // would send capture-changed. Pure finish and message simulation only.
        let before = host.invalidation_requests.get();
        host.finish_scrollbar_drag();
        assert_eq!(host.invalidation_requests.get(), before + 1);
        assert!(!host.dragging_scrollbar && host.scroll_continuation.is_none());
        assert!(host.last_scene.is_none());
        let before = host.invalidation_requests.get();
        assert_eq!(
            unsafe { wnd_proc(window.0, WM_CAPTURECHANGED, WPARAM(0), LPARAM(0)) }.0,
            0
        );
        assert_eq!(host.invalidation_requests.get(), before);
        let frame = host.prepare_paint_scene();
        let sb = frame.scrollbar.clone().unwrap();
        host.publish_pointer_scene(Some(frame));
        assert!(host.last_scene.is_some());

        // Unfinished capture loss retires the gesture and requests a frame.
        host.begin_scrollbar_drag(start_y, sb.max_scroll, (sb.track.h - sb.thumb.h).max(1.0));
        let before = host.invalidation_requests.get();
        assert_eq!(
            unsafe { wnd_proc(window.0, WM_CAPTURECHANGED, WPARAM(0), LPARAM(0)) }.0,
            0
        );
        assert_eq!(host.invalidation_requests.get(), before + 1);
        assert!(!host.dragging_scrollbar && host.scroll_continuation.is_none());
        assert!(host.last_scene.is_none());
        host.state.set_current_scroll(0.0);
        let (x, y) = stale_pointer_fixture_hit(&mut host, &action);
        host.pressed = Some(action.clone());
        let before = host.invalidation_requests.get();
        assert_eq!(
            unsafe { wnd_proc(window.0, WM_CAPTURECHANGED, WPARAM(0), LPARAM(0)) }.0,
            0
        );
        assert_eq!(host.invalidation_requests.get(), before + 1);
        assert!(host.last_scene.is_none() && host.pressed.is_none());
        assert_eq!(host.matching_pointer_release(Some(action), x, y), None);

        // Failed draw and no-scrollbar draw are inert publication outcomes.
        let frame = host.prepare_paint_scene();
        let sb = frame.scrollbar.clone().unwrap();
        host.publish_pointer_scene(Some(frame));
        host.begin_scrollbar_drag(start_y, sb.max_scroll, (sb.track.h - sb.thumb.h).max(1.0));
        host.publish_pointer_scene(None);
        assert!(!host.dragging_scrollbar && host.scroll_continuation.is_none());
        assert!(host.last_scene.is_none());
        let frame = host.prepare_paint_scene();
        let sb = frame.scrollbar.clone().unwrap();
        host.publish_pointer_scene(Some(frame));
        host.begin_scrollbar_drag(start_y, sb.max_scroll, (sb.track.h - sb.thumb.h).max(1.0));
        // A synthetic larger current viewport provides actual no-scrollbar
        // geometry to exercise the defensive publication branch, not WM_SIZE.
        host.height_dip = 5000.0;
        let no_bar = host.prepare_paint_scene();
        assert!(no_bar.scrollbar.is_none());
        host.publish_pointer_scene(Some(no_bar));
        assert!(!host.dragging_scrollbar && host.scroll_continuation.is_none());
        assert!(host.last_scene.is_some());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_appmove_recorded_reading_focus_is_inert_and_retires_scope() {
        use crate::state::{archive_test_drive, AppSubTab};
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        for (width, height) in [
            (640.0, 460.0),
            (787.0, 460.0),
            (788.0, 560.0),
            (1060.0, 720.0),
        ] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (evt_tx, evt_rx) = mpsc::channel();
                let mut state = AppState::demo_preview("synthetic".into(), false);
                state.tab = ActiveTab::AppMove;
                state.app_subtab = AppSubTab::Move;
                state.theme = theme;
                state.appmove_target_drive = "G".into();
                state.drives = ["C", "G", "H"]
                    .into_iter()
                    .map(archive_test_drive)
                    .collect();
                let template = state.apps[0].clone();
                state.apps = (0..201)
                    .map(|idx| fadda_mover::DetectedApp {
                        id: format!("fixture-{idx}"),
                        name: format!("برنامج {idx}"),
                        drive_letter: "C".into(),
                        install_path: PathBuf::from(format!(r"C:\Fixture\Tool{idx}")),
                        is_moved: false,
                        ..template.clone()
                    })
                    .collect();
                state.apps[1] = state.apps[0].clone();
                state.apps[2].drive_letter = "G".into();
                state.apps[3].is_moved = true;
                let snapshot = |state: &AppState| {
                    state
                        .apps
                        .iter()
                        .map(|a| {
                            (
                                a.id.clone(),
                                a.name.clone(),
                                a.install_path.as_os_str().to_os_string(),
                                a.drive_letter.clone(),
                                a.size_bytes,
                                a.is_moved,
                            )
                        })
                        .collect::<Vec<_>>()
                };
                let original = snapshot(&state);
                let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
                host.width_dip = width;
                host.height_dip = height;
                let (window, _ptr) = attach_synthetic_focus_window(&mut host);
                let key_down = |vk: u16, repeat: isize| unsafe {
                    wnd_proc(window.0, WM_KEYDOWN, WPARAM(vk as usize), LPARAM(repeat))
                };

                let initial = host.cleaner_keyboard_scene();
                let first = initial.appmove_evidence_edge(false).unwrap().clone();
                let last = initial.appmove_evidence_edge(true).unwrap().clone();
                let second = initial
                    .step_appmove_evidence(&first, false)
                    .unwrap()
                    .clone();
                assert_ne!(first, second);
                assert!(initial.next_keyboard_target(None, false).is_none());
                for action in [
                    UiAction::RequestMoveApp(0),
                    UiAction::RestoreApp(host.state.apps[3].id.clone()),
                    UiAction::ConfirmMoveApp(0),
                    UiAction::RefreshApps,
                    UiAction::SelectAppMoveTarget("H".into()),
                    UiAction::SetAppSubTab(AppSubTab::UnusedAndManage),
                ] {
                    assert!(initial.keyboard_target(&action).is_none());
                    assert_eq!(initial.keyboard_activation(&action, false), None);
                }
                assert_eq!(scene_virtual_key(ActiveTab::AppMove, VK_TAB.0), None);
                assert_eq!(scene_virtual_key(ActiveTab::AppMove, VK_RETURN.0), None);
                // The actual native Tab branch is separate from ordinary
                // action eligibility; Shift state picks an edge only.
                assert_eq!(key_down(VK_TAB.0, 0).0, 0);
                assert!(matches!(
                    host.appmove_evidence_focus.as_ref(),
                    Some(k) if k == &first || k == &last
                ));
                assert_eq!(key_down(VK_TAB.0, 0).0, 0);
                assert!(host.appmove_evidence_focus.is_none());
                host.move_appmove_evidence_focus(false);
                assert_eq!(host.appmove_evidence_focus.as_ref(), Some(&first));
                assert!(host.keyboard_focus.is_none());
                let plain = host.cleaner_keyboard_scene();
                let row = plain.appmove_evidence_rect(&first).unwrap();
                assert_eq!(row.h, 62.0);
                assert_eq!(row.intersect(plain.content_viewport), Some(row));
                let hit = plain
                    .hits
                    .iter()
                    .find(|hit| hit.action == UiAction::RequestMoveApp(0))
                    .unwrap();
                assert_eq!(
                    plain.hit_test(hit.rect.x + 2.0, hit.rect.y + 2.0),
                    Some(&hit.action)
                );
                let painted = host.prepare_paint_scene();
                let hit_map = |scene: &Scene| {
                    scene
                        .hits
                        .iter()
                        .map(|hit| (hit.action.clone(), hit.rect))
                        .collect::<Vec<_>>()
                };
                assert_eq!(hit_map(&plain), hit_map(&painted));
                assert_eq!(plain.content_height, painted.content_height);
                assert_eq!(painted.cmds.len(), plain.cmds.len() + 3);
                assert_eq!(&painted.cmds[..plain.cmds.len()], plain.cmds.as_slice());
                assert!(matches!(
                    painted.cmds.get(painted.cmds.len() - 2),
                    Some(DrawCmd::StrokeRoundedRect { rect, width, .. })
                        if *rect == Rect::new(row.x + 1.0, row.y + 1.0, row.w - 2.0, row.h - 2.0)
                            && *width == 2.0
                ));
                for vk in [VK_RETURN.0, VK_SPACE.0] {
                    for repeat in [0, 1 << 30] {
                        assert_eq!(key_down(vk, repeat).0, 0);
                    }
                }
                assert_eq!(host.appmove_evidence_focus.as_ref(), Some(&first));
                assert_eq!(key_down(VK_UP.0, 0).0, 0);
                assert_eq!(host.appmove_evidence_focus.as_ref(), Some(&first));
                assert_eq!(key_down(VK_DOWN.0, 0).0, 0);
                assert_eq!(host.appmove_evidence_focus.as_ref(), Some(&second));
                assert!(host.state.pending_move_idx.is_none());
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
                host.move_appmove_evidence_focus(false);
                assert!(host.appmove_evidence_focus.is_none());
                host.move_appmove_evidence_focus(true);
                assert_eq!(host.appmove_evidence_focus.as_ref(), Some(&last));
                assert!(host.step_appmove_evidence_focus(false));
                let bottom = host.cleaner_keyboard_scene();
                let row = bottom.appmove_evidence_rect(&last).unwrap();
                assert_eq!(row.intersect(bottom.content_viewport), Some(row));
                host.move_appmove_evidence_focus(true);
                assert!(host.appmove_evidence_focus.is_none());

                // No destination admission is implied by the reading group.
                let drives = host.state.drives.clone();
                host.state.drives.retain(|drive| drive.letter != "G");
                host.move_appmove_evidence_focus(false);
                assert_eq!(host.appmove_evidence_focus.as_ref(), Some(&first));
                key_down(VK_RETURN.0, 0);
                assert!(host.state.pending_move_idx.is_none());
                host.state.drives = drives;
                host.retire_evidence_focus();

                // A raw replacement at the same ordinal is not the same key.
                host.move_appmove_evidence_focus(false);
                let raw_path = host.state.apps[0].install_path.clone();
                host.state.apps[0].install_path =
                    PathBuf::from(OsString::from_wide(&[67, 58, 92, 0xd800]));
                key_down(VK_RETURN.0, 0);
                assert!(host.appmove_evidence_focus.is_none());
                host.state.apps[0].install_path = raw_path;
                host.move_appmove_evidence_focus(false);
                host.state.appmove_target_drive = "H".into();
                key_down(VK_SPACE.0, 1 << 30);
                assert!(host.appmove_evidence_focus.is_none());
                host.state.appmove_target_drive = "G".into();
                host.move_appmove_evidence_focus(false);
                host.state.pending_move_idx = Some(usize::MAX);
                key_down(VK_RETURN.0, 0);
                assert!(host.appmove_evidence_focus.is_none());
                assert_eq!(host.state.pending_move_idx, Some(usize::MAX));
                host.state.pending_move_idx = None;
                host.move_appmove_evidence_focus(false);
                host.state.apps_busy = true;
                assert!(host.step_appmove_evidence_focus(false));
                assert!(host.appmove_evidence_focus.is_none());
                host.state.apps_busy = false;
                host.move_appmove_evidence_focus(false);
                host.state.apps_loaded = false;
                key_down(VK_SPACE.0, 0);
                assert!(host.appmove_evidence_focus.is_none());
                host.state.apps_loaded = true;
                host.move_appmove_evidence_focus(false);
                host.handle_action(UiAction::SetAppSubTab(AppSubTab::UnusedAndManage));
                assert!(host.appmove_evidence_focus.is_none());
                host.move_appmove_evidence_focus(false);
                assert!(host.appmove_evidence_focus.is_none());
                host.handle_action(UiAction::SetAppSubTab(AppSubTab::Move));

                host.move_appmove_evidence_focus(false);
                evt_tx
                    .send(DesktopWorkerMessage::Event {
                        event: Box::new(WorkerEvent::AppsDiscovered {
                            movable_apps: host.state.apps.clone(),
                            all_apps: host.state.all_apps.clone(),
                            personal_folders: host.state.personal_folders.clone(),
                        }),
                        archive_written_prefix: None,
                        archive_stop_evidence: None,
                        analyze_ready_at: None,
                    })
                    .unwrap();
                host.poll_worker();
                assert!(host.appmove_evidence_focus.is_none());
                host.move_appmove_evidence_focus(false);
                host.publish_pointer_scene(None);
                assert!(host.appmove_evidence_focus.is_none());
                host.move_appmove_evidence_focus(false);
                let drawn = host.prepare_paint_scene();
                host.publish_pointer_scene(Some(drawn));
                host.scroll_by(48.0);
                assert!(host.appmove_evidence_focus.is_none());
                host.move_appmove_evidence_focus(false);
                let resized_width = if width < 788.0 { 788 } else { 787 };
                host.on_resize(resized_width, height as u32);
                assert!(host.appmove_evidence_focus.is_none());
                assert!(host.last_scene.is_none());
                host.on_resize(width as u32, height as u32);
                host.move_appmove_evidence_focus(false);
                unsafe {
                    wnd_proc(window.0, WM_KILLFOCUS, WPARAM(0), LPARAM(0));
                }
                assert!(host.appmove_evidence_focus.is_none());
                host.move_appmove_evidence_focus(false);
                unsafe {
                    wnd_proc(window.0, WM_LBUTTONDOWN, WPARAM(0), LPARAM(0));
                }
                assert!(host.appmove_evidence_focus.is_none());
                host.move_appmove_evidence_focus(false);
                host.state.tab = ActiveTab::Cleaner;
                host.activate_cleaner_keyboard_focus(false);
                assert!(host.appmove_evidence_focus.is_none());
                assert!(host.keyboard_focus.is_none());
                assert_eq!(snapshot(&host.state), original);
                assert_eq!(host.state.appmove_target_drive, "G");
                assert!(host.state.pending_move_idx.is_none());
                assert!(!host.state.apps_busy);
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            }
        }
    }

    #[test]
    fn native_appmove_review_only_reveals_index_and_clamps_cancel_without_work() {
        use crate::state::{archive_test_drive, AppSubTab};
        use std::sync::mpsc::{self, TryRecvError};

        const SCOPE: &str = "نقل مجلد البرنامج على نفس الجهاز فقط.";
        const LIMIT: &str = "تشغيله وتفعيله بعد النقل مش مضمونين.";
        fn position_review(host: &mut WindowHost, idx: usize, button_top: f32) {
            assert!(host.state.pending_move_idx.is_none());
            host.state.set_current_scroll(0.0);
            let scene = host.cleaner_keyboard_scene();
            let raw_name = &host.state.apps[idx].name;
            let name = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text, rect, size, ..
                    } if text == raw_name && *size == 13.5 => Some(*rect),
                    _ => None,
                })
                .expect("actual raw indexed row text");
            let scroll = (name.y + 5.0 - button_top).clamp(0.0, scene.max_scroll);
            host.state.set_current_scroll(scroll);
        }

        fn open_review(host: &mut WindowHost, idx: usize) -> (f32, f32) {
            let action = UiAction::RequestMoveApp(idx);
            let (x, y) = stale_pointer_fixture_hit(host, &action);
            host.pressed = Some(action.clone());
            let pressed = host.pressed.take();
            let fresh = host.matching_pointer_release(pressed, x, y).unwrap();
            assert_eq!(fresh, action);
            // The existing request action is review-only; never activate Confirm.
            host.handle_action(fresh);
            assert_eq!(host.state.pending_move_idx, Some(idx));
            assert!(host.last_scene.is_none() && host.pressed.is_none());
            assert_eq!(host.matching_pointer_release(Some(action), x, y), None);
            (x, y)
        }

        fn verify_revealed(host: &WindowHost, idx: usize) {
            let scene = host.cleaner_keyboard_scene();
            let visible = |rect: Rect| {
                const EDGE_EPS: f32 = 0.001;
                let vp = scene.content_viewport;
                rect.x >= vp.x - EDGE_EPS
                    && rect.y >= vp.y - EDGE_EPS
                    && rect.right() <= vp.right() + EDGE_EPS
                    && rect.bottom() <= vp.bottom() + EDGE_EPS
            };
            assert_eq!(
                scene.reveal_appmove_confirmation(idx),
                Some(host.state.current_scroll())
            );
            assert_eq!(scene.reveal_appmove_confirmation(idx + 1), None);
            let heading = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } if text == "٣. اتأكد من البرنامج والوجهة" => {
                        Some(*rect)
                    }
                    _ => None,
                })
                .unwrap();
            let card = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::FillRoundedRect { rect, .. }
                        if rect.x == heading.x - 14.0
                            && rect.y == heading.y - 8.0
                            && rect.w == heading.w + 28.0 =>
                    {
                        Some(*rect)
                    }
                    _ => None,
                })
                .expect("actual inline confirmation card");
            assert_eq!(card.h, 196.0);
            assert!(visible(card));
            assert!(card.y >= 8.0 - 0.001);
            assert!(card.bottom() <= scene.content_viewport.bottom() - 8.0 + 0.001);
            for expected in [SCOPE, LIMIT] {
                let rect = scene
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::Text { text, rect, .. } if text == expected => Some(*rect),
                        _ => None,
                    })
                    .expect("existing confirmation scope");
                assert!(visible(rect));
                assert_eq!(scene.hit_test(rect.x + 2.0, rect.y + 2.0), None);
            }
            for action in [UiAction::ConfirmMoveApp(idx), UiAction::CancelMoveApp] {
                let rect = scene
                    .hits
                    .iter()
                    .find(|hit| hit.action == action)
                    .expect("existing review pointer action")
                    .rect;
                assert!(visible(rect));
                assert_eq!(scene.hit_test(rect.x + 2.0, rect.y + 2.0), Some(&action));
                assert!(scene.keyboard_target(&action).is_none());
            }
        }

        let _com = init_com();
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (_evt_tx, evt_rx) = mpsc::channel();
                let mut state = AppState::demo_preview("synthetic".into(), false);
                state.tab = ActiveTab::AppMove;
                state.app_subtab = AppSubTab::Move;
                state.appmove_target_drive = "G".into();
                state.theme = theme;
                state.drives = ["C", "G"].into_iter().map(archive_test_drive).collect();
                let template = state.apps[0].clone();
                state.apps = (0..40)
                    .map(|idx| fadda_mover::DetectedApp {
                        id: format!("synthetic-app-{idx}"),
                        name: format!("Fixture-{idx}"),
                        drive_letter: "C".into(),
                        install_path: PathBuf::from(format!(r"C:\Fixture\Tool{idx}")),
                        is_moved: false,
                        ..template.clone()
                    })
                    .collect();
                let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
                host.width_dip = width;
                host.height_dip = height;
                let (window, _ptr) = attach_synthetic_focus_window(&mut host);

                // A last-row pointer near the bottom used to leave the 196-DIP
                // review mostly offscreen. Opening now reveals its actual card.
                let late = 39;
                position_review(&mut host, late, height - 40.0);
                let old_scroll = host.state.current_scroll();
                let closed_max = host.cleaner_keyboard_scene().max_scroll;
                let (_, click_y) = open_review(&mut host, late);
                assert!(click_y > height - 50.0);
                assert!(host.state.current_scroll() > old_scroll);
                assert!(host.state.current_scroll() > closed_max);
                verify_revealed(&host, late);

                // Cancel is an existing review-only action. The old offset
                // exceeded the shorter list; clamp as part of closing.
                let open_scroll = host.state.current_scroll();
                let (cx, cy) = stale_pointer_fixture_hit(&mut host, &UiAction::CancelMoveApp);
                let cancel = host
                    .matching_pointer_release(Some(UiAction::CancelMoveApp), cx, cy)
                    .unwrap();
                host.handle_action(cancel);
                assert!(host.state.pending_move_idx.is_none());
                assert_eq!(host.state.current_scroll(), open_scroll.min(closed_max));
                let closed = host.cleaner_keyboard_scene();
                assert_eq!(closed.max_scroll, closed_max);
                assert_eq!(closed.reveal_appmove_confirmation(late), None);
                assert!(closed
                    .hits
                    .iter()
                    .any(|hit| hit.action == UiAction::RequestMoveApp(late)));
                assert_eq!(
                    host.matching_pointer_release(Some(UiAction::CancelMoveApp), cx, cy),
                    None
                );

                // An entirely visible review does not jump the user's scroll.
                position_review(&mut host, 10, 125.0);
                let same = host.state.current_scroll();
                open_review(&mut host, 10);
                assert_eq!(host.state.current_scroll(), same);
                verify_revealed(&host, 10);

                // Existing frame invalidation still protects a pressed Confirm
                // through resize; do not dispatch even a fabricated confirmation.
                let confirm = UiAction::ConfirmMoveApp(10);
                let (x, y) = stale_pointer_fixture_hit(&mut host, &confirm);
                host.pressed = Some(confirm.clone());
                let resized = if width == 640.0 {
                    (820, 560)
                } else {
                    (640, 460)
                };
                host.on_resize(resized.0, resized.1);
                assert!(host.last_scene.is_none() && host.pressed.is_none());
                assert_eq!(host.state.pending_move_idx, Some(10));
                assert_eq!(host.matching_pointer_release(Some(confirm), x, y), None);
                let fresh = host.prepare_paint_scene();
                assert!(host.state.current_scroll() <= fresh.max_scroll);
                assert!(fresh.reveal_appmove_confirmation(10).is_some());
                host.handle_action(UiAction::CancelMoveApp);

                // Fresh review after resize uses the current viewport. Escape
                // also closes and clamps the late-row scroll immediately.
                let resized_height = host.height_dip;
                position_review(&mut host, late, resized_height - 40.0);
                let resized_closed_max = host.cleaner_keyboard_scene().max_scroll;
                open_review(&mut host, late);
                verify_revealed(&host, late);
                assert!(host.state.current_scroll() > resized_closed_max);
                assert_eq!(
                    unsafe {
                        wnd_proc(
                            window.0,
                            WM_KEYDOWN,
                            WPARAM(VK_ESCAPE.0 as usize),
                            LPARAM(0),
                        )
                    }
                    .0,
                    0
                );
                assert!(host.state.pending_move_idx.is_none());
                assert_eq!(host.state.current_scroll(), resized_closed_max);
                assert!(host.last_scene.is_none());

                // The old invalid-index behavior remains non-operating;
                // without a rendered card the reveal helper returns nothing.
                let offset = host.state.current_scroll();
                host.handle_action(UiAction::RequestMoveApp(usize::MAX));
                assert_eq!(host.state.current_scroll(), offset);
                let invalid = host.cleaner_keyboard_scene();
                assert_eq!(invalid.reveal_appmove_confirmation(usize::MAX), None);
                assert!(!invalid
                    .hits
                    .iter()
                    .any(|hit| matches!(hit.action, UiAction::ConfirmMoveApp(_))));
                host.handle_action(UiAction::CancelMoveApp);
                assert!(host.state.pending_move_idx.is_none());
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            }
        }
    }

    #[test]
    fn native_pointer_sync_escape_retires_only_when_pending_move_is_removed() {
        use crate::state::AppSubTab;
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::AppMove;
        state.app_subtab = AppSubTab::Move;
        state.pending_move_idx = Some(0);
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        let (window, _ptr) = attach_synthetic_focus_window(&mut host);
        let action = UiAction::SwitchTab(ActiveTab::Home);
        let (x, y) = stale_pointer_fixture_hit(&mut host, &action);
        host.pressed = Some(action.clone());
        assert_eq!(
            unsafe {
                wnd_proc(
                    window.0,
                    WM_KEYDOWN,
                    WPARAM(VK_ESCAPE.0 as usize),
                    LPARAM(0),
                )
            }
            .0,
            0
        );
        assert!(host.state.pending_move_idx.is_none());
        assert!(host.last_scene.is_none() && host.pressed.is_none());
        assert_eq!(
            host.matching_pointer_release(Some(action.clone()), x, y),
            None
        );
        let (_x, _y) = stale_pointer_fixture_hit(&mut host, &action);
        let before = host.invalidation_requests.get();
        assert_eq!(
            unsafe {
                wnd_proc(
                    window.0,
                    WM_KEYDOWN,
                    WPARAM(VK_ESCAPE.0 as usize),
                    LPARAM(0),
                )
            }
            .0,
            0
        );
        assert!(host.last_scene.is_some());
        assert_eq!(host.invalidation_requests.get(), before + 1);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_cleaner_smart_tree_keyboard_navigation_reveals_current_view_without_work() {
        use crate::duplicate_review::{DuplicateReview, MatchGroup};
        use crate::state::archive_test_drive;
        use fadda_core::{
            DriveInventoryReport, FileCandidateCoverage, SmartFileCategory, SmartFinding,
            TreeNodeSummary,
        };
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let mut cases = 0;
        for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (_evt_tx, evt_rx) = mpsc::channel();
                let mut state = stale_pointer_selected_cleaner_state();
                state.theme = theme;
                state.apply_drives(
                    ["C", "D", "E", "F", "G", "H"]
                        .into_iter()
                        .map(archive_test_drive)
                        .collect(),
                    false,
                );
                state.cleaner_subtab = CleanerSubTab::Duplicates;
                assert!(state.duplicate_review.select(vec![
                    PathBuf::from(r"C:\Fixture\a.bin"),
                    PathBuf::from(r"C:\Fixture\b.bin"),
                ]));
                let request = state.duplicate_review.begin().unwrap();
                let report = DuplicateReview {
                    groups: vec![MatchGroup {
                        input_numbers: vec![1, 2],
                        logical_bytes_per_file: 2 * 1024 * 1024,
                    }],
                    accepted_inputs: 2,
                    ..Default::default()
                };
                assert!(state
                    .duplicate_review
                    .finish(request.id, Ok(report.clone())));
                let offer = state.duplicate_review.retention_offer(1).unwrap();
                assert!(state.duplicate_review.apply_retention_intent(offer.intent));

                let finding = SmartFinding {
                    id: "review-only-keyboard-fixture".into(),
                    path: PathBuf::from(r"C:\Fixture\review.bin"),
                    name: "review.bin".into(),
                    size_bytes: 1,
                    file_count: 1,
                    age_days: 1,
                    category: SmartFileCategory::OldInstaller,
                    reason_ar: "مراجعة تجريبية".into(),
                    review_origin: fadda_core::SmartReviewOrigin::Unavailable,
                    is_dir: false,
                    selected: false,
                };
                let cached = TreeNodeSummary {
                    frn: 7,
                    parent_frn: 5,
                    name: "cached-folder".into(),
                    full_path: PathBuf::from(r"C:\Fixture\cached-folder"),
                    size_bytes: 1,
                    pct_of_drive: None,
                    file_count: 1,
                    is_dir: true,
                    mtime_secs: 0,
                };
                state.inventory = Some(DriveInventoryReport {
                    drive_letter: state.cleaner_drive.clone(),
                    file_candidate_coverage: FileCandidateCoverage::RecordedBounded { retained: 1 },
                    smart_findings: vec![finding],
                    ..Default::default()
                });
                state
                    .selected_smart_ids
                    .insert("review-only-keyboard-fixture".into());
                state.tree_stack = vec![(5, "cached-parent".into())];
                state.tree_nodes = vec![cached];
                let safe = state.selected_safe_paths.clone();
                let smart_ids = state.selected_smart_ids.clone();
                let stack = state.tree_stack.clone();
                let nodes = state.tree_nodes.clone();
                let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
                host.width_dip = width;
                host.height_dip = height;
                let (_window, _ptr) = attach_synthetic_focus_window(&mut host);

                let smart = UiAction::SetCleanerSubTab(CleanerSubTab::Smart);
                let duplicates = UiAction::SetCleanerSubTab(CleanerSubTab::Duplicates);
                let tree = UiAction::SetCleanerSubTab(CleanerSubTab::Tree);
                host.keyboard_focus = Some(smart.clone());
                let hidden = host.cleaner_keyboard_scene();
                assert_eq!(hidden.keyboard_activation(&smart, false), None);
                host.activate_cleaner_keyboard_focus(false);
                assert_eq!(host.state.cleaner_subtab, CleanerSubTab::Duplicates);
                assert_eq!(host.keyboard_focus, Some(smart.clone()));
                assert!(host.state.current_scroll() > 0.0);
                assert!(host.state.duplicate_review.retention_offer(1).is_some());
                let (x, y) = stale_pointer_fixture_hit(&mut host, &smart);
                host.pressed = Some(smart.clone());
                host.activate_cleaner_keyboard_focus(true);
                assert_eq!(host.state.cleaner_subtab, CleanerSubTab::Duplicates);
                assert!(host.last_scene.is_some());

                host.activate_cleaner_keyboard_focus(false);
                assert_eq!(host.state.cleaner_subtab, CleanerSubTab::Smart);
                assert_eq!(host.keyboard_focus, Some(smart.clone()));
                assert!(host.state.current_scroll() > 0.0);
                assert!(host.last_scene.is_none() && host.pressed.is_none());
                assert_eq!(
                    host.matching_pointer_release(Some(smart.clone()), x, y),
                    None
                );
                assert!(host.state.duplicate_review.retention_offer(1).is_none());
                assert_eq!(
                    host.state.duplicate_review.outcome(),
                    Some(&Ok(report.clone()))
                );
                assert_eq!(host.state.selected_safe_paths, safe);
                assert_eq!(host.state.selected_smart_ids, smart_ids);

                let current = host.cleaner_keyboard_scene();
                let smart_rect = current.keyboard_target(&smart).unwrap().rect;
                assert_eq!(
                    current.content_viewport.intersect(smart_rect),
                    Some(smart_rect)
                );
                assert_eq!(
                    current.hit_test(
                        smart_rect.x + smart_rect.w * 0.5,
                        smart_rect.y + smart_rect.h * 0.5
                    ),
                    Some(&smart)
                );
                assert!(matches!(current.keyboard_focus_overlay(&smart, theme),
                    Some(DrawCmd::StrokeRoundedRect { rect, .. }) if rect == smart_rect));
                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.keyboard_focus, Some(duplicates.clone()));
                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.keyboard_focus, Some(tree.clone()));
                let (x, y) = stale_pointer_fixture_hit(&mut host, &tree);
                host.pressed = Some(tree.clone());
                host.activate_cleaner_keyboard_focus(false);
                assert_eq!(host.state.cleaner_subtab, CleanerSubTab::Tree);
                assert_eq!(host.keyboard_focus, Some(tree.clone()));
                assert!(host.last_scene.is_none() && host.pressed.is_none());
                assert_eq!(
                    host.matching_pointer_release(Some(tree.clone()), x, y),
                    None
                );
                assert_eq!(host.state.tree_stack, stack);
                assert_eq!(host.state.tree_nodes, nodes);
                assert!(!host.state.tree_loading);
                assert_eq!(host.state.selected_safe_paths, safe);
                assert_eq!(host.state.selected_smart_ids, smart_ids);
                let current = host.cleaner_keyboard_scene();
                let tree_rect = current.keyboard_target(&tree).unwrap().rect;
                assert_eq!(
                    current.content_viewport.intersect(tree_rect),
                    Some(tree_rect)
                );
                assert_eq!(
                    current.hit_test(
                        tree_rect.x + tree_rect.w * 0.5,
                        tree_rect.y + tree_rect.h * 0.5
                    ),
                    Some(&tree)
                );
                assert!(matches!(current.keyboard_focus_overlay(&tree, theme),
                    Some(DrawCmd::StrokeRoundedRect { rect, .. }) if rect == tree_rect));
                assert!(current.keyboard_target(&UiAction::TreeGoUp).is_some());
                host.move_cleaner_keyboard_focus(true);
                assert_eq!(host.keyboard_focus, Some(duplicates));
                host.move_cleaner_keyboard_focus(true);
                assert_eq!(host.keyboard_focus, Some(smart.clone()));

                // A stale navigation focus during a deliberate Safe preview
                // cannot leave that restricted keyboard list or dispatch work.
                host.state.cleaner_subtab = CleanerSubTab::Safe;
                host.state.begin_safe_preview();
                assert!(host.state.pending_clean.is_some());
                host.keyboard_focus = Some(smart);
                host.activate_cleaner_keyboard_focus(false);
                assert_eq!(host.state.cleaner_subtab, CleanerSubTab::Safe);
                assert!(host.state.pending_clean.is_some());
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
                cases += 1;
            }
        }
        assert_eq!(cases, 4);
        println!("CLEANER_SMART_TREE_KEY_NAV cases={cases} exact_focus_reveal_no_commands_cached_state=true");
    }

    #[test]
    fn native_smart_evidence_reading_focus_is_noncommand_and_retires_scope() {
        use crate::state::{archive_test_drive, CleanupSelection};
        use fadda_core::{
            DriveInventoryReport, FileCandidateCoverage, SmartFileCategory, SmartFinding,
            SmartReviewOrigin,
        };
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        for (width, height) in [
            (640.0, 460.0),
            (787.0, 460.0),
            (788.0, 460.0),
            (820.0, 560.0),
        ] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (evt_tx, evt_rx) = mpsc::channel();
                let mut state = stale_pointer_selected_cleaner_state();
                state.apply_drives(
                    ["C", "D", "E", "F", "G", "H"]
                        .into_iter()
                        .map(archive_test_drive)
                        .collect(),
                    false,
                );
                state.theme = theme;
                state.cleaner_subtab = CleanerSubTab::Smart;
                let shared_id = "shared-review-id".to_owned();
                let report = DriveInventoryReport {
                    drive_letter: state.cleaner_drive.clone(),
                    file_candidate_coverage: FileCandidateCoverage::RecordedBounded {
                        retained: 151,
                    },
                    smart_findings: (0..151)
                        .map(|i| SmartFinding {
                            id: if i < 2 {
                                shared_id.clone()
                            } else {
                                format!("row-{i}")
                            },
                            path: PathBuf::from(format!(r"G:\Fixture\row-{i}")),
                            name: "مراجعة".into(),
                            size_bytes: (151 - i) as u64,
                            file_count: 1,
                            age_days: 1,
                            category: match i {
                                1 => SmartFileCategory::ObservationOnly,
                                2 => SmartFileCategory::DuplicateCopy,
                                _ => SmartFileCategory::OldInstaller,
                            },
                            reason_ar: "دليل تجريبي".into(),
                            review_origin: SmartReviewOrigin::Unavailable,
                            is_dir: false,
                            selected: false,
                        })
                        .collect(),
                    ..Default::default()
                };
                state.inventory = Some(report.clone());
                state.selected_smart_ids.insert(shared_id.clone());
                let original_safe = state.selected_safe_paths.clone();
                let original_smart = state.selected_smart_ids.clone();

                let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
                host.width_dip = width;
                host.height_dip = height;
                let (window, _ptr) = attach_synthetic_focus_window(&mut host);

                let initial = host.cleaner_keyboard_scene();
                let first = initial.smart_evidence_edge(false).unwrap().clone();
                let last = initial.smart_evidence_edge(true).unwrap().clone();
                let second = initial.step_smart_evidence(&first, false).unwrap().clone();
                assert_ne!(first, second, "row ordinal distinguishes the duplicate ID");
                let mut count = 1;
                let mut current = &first;
                while let Some(next) = initial.step_smart_evidence(current, false) {
                    if next == current {
                        break;
                    }
                    count += 1;
                    current = next;
                }
                assert_eq!(count, 150);
                assert_eq!(current, &last);
                assert_eq!(initial.step_smart_evidence(&first, true), Some(&first));
                assert_eq!(initial.step_smart_evidence(&last, false), Some(&last));

                let ordinary_first = initial
                    .next_keyboard_target(None, false)
                    .unwrap()
                    .action
                    .clone();
                let ordinary_last = initial
                    .next_keyboard_target(None, true)
                    .unwrap()
                    .action
                    .clone();
                host.keyboard_focus = Some(ordinary_last.clone());
                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.smart_evidence_focus.as_ref(), Some(&first));
                assert!(host.keyboard_focus.is_none());
                let base = host.cleaner_keyboard_scene();
                let row = base.smart_evidence_rect(&first).unwrap();
                let row_height = if width < 788.0 { 124.0 } else { 62.0 };
                assert_eq!(row.h, row_height);
                assert_eq!(base.content_viewport.intersect(row), Some(row));
                let select = UiAction::ToggleSmartFinding(shared_id.clone());
                assert_eq!(base.hit_test(row.x + 10.0, row.y + 10.0), Some(&select));
                assert!(base.keyboard_target(&select).is_none());
                let painted = host.prepare_paint_scene();
                let hit_map = |scene: &Scene| {
                    scene
                        .hits
                        .iter()
                        .map(|hit| (hit.action.clone(), hit.rect))
                        .collect::<Vec<_>>()
                };
                assert_eq!(hit_map(&base), hit_map(&painted));
                assert_eq!(base.content_height, painted.content_height);
                assert_eq!(base.cmds.len() + 3, painted.cmds.len());
                assert!(matches!(
                    painted.cmds.get(painted.cmds.len() - 2),
                    Some(DrawCmd::StrokeRoundedRect { rect, width, .. })
                        if *rect == Rect::new(row.x + 1.0, row.y + 1.0, row.w - 2.0, row.h - 2.0)
                            && *width == 2.0
                ));
                host.activate_cleaner_keyboard_focus(false);
                host.activate_cleaner_keyboard_focus(true);
                assert!(host.step_smart_evidence_focus(true));
                assert_eq!(host.smart_evidence_focus.as_ref(), Some(&first));
                assert!(host.step_smart_evidence_focus(false));
                assert_eq!(host.smart_evidence_focus.as_ref(), Some(&second));
                let current = host.cleaner_keyboard_scene();
                let row = current.smart_evidence_rect(&second).unwrap();
                assert_eq!(current.content_viewport.intersect(row), Some(row));
                assert_eq!(current.hit_test(row.x + 10.0, row.y + 10.0), None);
                host.activate_cleaner_keyboard_focus(false);
                host.activate_cleaner_keyboard_focus(true);
                assert_eq!(host.state.selected_smart_ids, original_smart);
                assert_eq!(host.state.selected_safe_paths, original_safe);
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&ordinary_first));
                assert!(host.smart_evidence_focus.is_none());
                host.move_cleaner_keyboard_focus(true);
                assert_eq!(host.smart_evidence_focus.as_ref(), Some(&last));
                assert!(host.step_smart_evidence_focus(false));
                assert_eq!(host.smart_evidence_focus.as_ref(), Some(&last));
                let bottom = host.cleaner_keyboard_scene();
                let row = bottom.smart_evidence_rect(&last).unwrap();
                assert_eq!(row.h, row_height);
                assert_eq!(bottom.content_viewport.intersect(row), Some(row));
                host.move_cleaner_keyboard_focus(true);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&ordinary_last));
                assert!(host.smart_evidence_focus.is_none());

                // Retirement does not require different IDs or a different scan ID.
                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.smart_evidence_focus.as_ref(), Some(&first));
                let scan_id = host.state.clean_scan_id;
                let drive = host.state.cleaner_drive.clone();
                let summary = host.state.summary.clone().unwrap();
                let items = host.state.analyzed_items.clone();
                let mut replacement = report.clone();
                replacement.smart_findings[0].reason_ar = "مراجعة جديدة".into();
                evt_tx
                    .send(DesktopWorkerMessage::Event {
                        event: Box::new(WorkerEvent::Analyzed {
                            drive: drive.clone(),
                            scan_id,
                            summary,
                            items,
                            inventory: Some(replacement),
                            has_quarantine: false,
                        }),
                        archive_written_prefix: None,
                        archive_stop_evidence: None,
                        analyze_ready_at: None,
                    })
                    .unwrap();
                host.poll_worker();
                assert!(host.smart_evidence_focus.is_none());
                assert!(host.keyboard_focus.is_none());
                let fresh = host.cleaner_keyboard_scene();
                assert_eq!(fresh.smart_evidence_edge(false), Some(&first));
                host.activate_cleaner_keyboard_focus(false);
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

                // All reset paths are local; no worker commands are generated.
                host.focus_smart_evidence(&fresh, &first);
                host.publish_pointer_scene(None);
                assert!(host.smart_evidence_focus.is_none());
                let fresh = host.cleaner_keyboard_scene();
                host.focus_smart_evidence(&fresh, &first);
                let drawn = host.prepare_paint_scene();
                host.publish_pointer_scene(Some(drawn));
                host.scroll_by(48.0);
                assert!(host.smart_evidence_focus.is_none());
                let fresh = host.cleaner_keyboard_scene();
                host.focus_smart_evidence(&fresh, &first);
                let resized_width = if width < 788.0 { 788 } else { 787 };
                host.on_resize(resized_width, height as u32);
                assert!(host.smart_evidence_focus.is_none());
                assert!(host.last_scene.is_none());
                let resized = host.cleaner_keyboard_scene();
                assert_eq!(
                    resized.smart_evidence_rect(&first).unwrap().h,
                    if resized_width < 788 { 124.0 } else { 62.0 }
                );
                host.on_resize(width as u32, height as u32);
                assert!(host.smart_evidence_focus.is_none());
                let fresh = host.cleaner_keyboard_scene();
                assert_eq!(fresh.smart_evidence_rect(&first).unwrap().h, row_height);
                host.focus_smart_evidence(&fresh, &first);
                assert_eq!(
                    unsafe { wnd_proc(window.0, WM_KILLFOCUS, WPARAM(0), LPARAM(0)) }.0,
                    0
                );
                assert!(host.smart_evidence_focus.is_none());
                let fresh = host.cleaner_keyboard_scene();
                host.focus_smart_evidence(&fresh, &first);
                assert_eq!(
                    unsafe { wnd_proc(window.0, WM_LBUTTONDOWN, WPARAM(0), LPARAM(0)) }.0,
                    0
                );
                assert!(host.smart_evidence_focus.is_none());

                let fresh = host.cleaner_keyboard_scene();
                host.focus_smart_evidence(&fresh, &first);
                let has_evidence = |host: &WindowHost| {
                    host.cleaner_keyboard_scene()
                        .smart_evidence_edge(false)
                        .is_some()
                };
                host.state.pending_clean = Some(CleanupSelection {
                    scan_id,
                    drive: drive.clone(),
                    paths: vec![],
                    estimated_bytes: 0,
                });
                assert!(!has_evidence(&host));
                host.activate_cleaner_keyboard_focus(false);
                assert!(host.smart_evidence_focus.is_none());
                host.state.pending_clean = None;
                host.state.cleaner_busy = true;
                assert!(!has_evidence(&host));
                host.state.cleaner_busy = false;
                host.state.completed_clean_scan = None;
                assert!(!has_evidence(&host));
                host.state.completed_clean_scan = Some(scan_id);
                host.state.inventory.as_mut().unwrap().drive_letter = "Z".into();
                assert!(!has_evidence(&host));
                host.state.inventory.as_mut().unwrap().drive_letter = drive;
                host.state.cleaner_subtab = CleanerSubTab::Tree;
                assert!(!has_evidence(&host));
                host.state.cleaner_subtab = CleanerSubTab::Smart;
                host.state
                    .inventory
                    .as_mut()
                    .unwrap()
                    .file_candidate_coverage = FileCandidateCoverage::RequiresFullAnalysis;
                assert!(!has_evidence(&host));
                let inventory = host.state.inventory.as_mut().unwrap();
                inventory.file_candidate_coverage =
                    FileCandidateCoverage::RecordedBounded { retained: 151 };
                inventory.smart_findings.truncate(1);
                let single = host.cleaner_keyboard_scene();
                assert_eq!(
                    single.smart_evidence_edge(false),
                    single.smart_evidence_edge(true)
                );
                assert_eq!(single.smart_evidence_edge(false), Some(&first));
                host.state
                    .inventory
                    .as_mut()
                    .unwrap()
                    .smart_findings
                    .clear();
                assert!(!has_evidence(&host));
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            }
        }
    }

    #[test]
    fn native_tree_read_only_evidence_focus_preserves_drill_and_inert_old_action_area() {
        use crate::state::archive_test_drive;
        use fadda_core::{DriveInventoryReport, FileCandidateCoverage, TreeNodeSummary};
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        for (width, height) in [
            (640.0, 460.0),
            (787.0, 460.0),
            (788.0, 460.0),
            (820.0, 560.0),
        ] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (_evt_tx, evt_rx) = mpsc::channel();
                let mut state = stale_pointer_selected_cleaner_state();
                state.apply_drives(
                    ["C", "D", "E", "F", "G", "H"]
                        .into_iter()
                        .map(archive_test_drive)
                        .collect(),
                    false,
                );
                state.theme = theme;
                state.cleaner_subtab = CleanerSubTab::Tree;
                let rows = (0u64..123)
                    .map(|i| {
                        let n = if i < 2 { 0 } else { i };
                        TreeNodeSummary {
                            frn: if n == 2 || n == 3 { 0 } else { n + 10 },
                            parent_frn: 5,
                            name: format!("مجلد-{n}"),
                            full_path: PathBuf::from(format!(
                                r"{}:\Fixture\row-{n}",
                                state.cleaner_drive
                            )),
                            size_bytes: 123 - n,
                            pct_of_drive: None,
                            file_count: 1,
                            is_dir: n != 2,
                            mtime_secs: 0,
                        }
                    })
                    .collect::<Vec<_>>();
                let drill = UiAction::DrillTreeNode(rows[0].frn, rows[0].name.clone());
                let quarantine = UiAction::QuarantineTreePath(rows[0].full_path.clone());
                let unbound_drill = UiAction::DrillTreeNode(0, rows[3].name.clone());
                state.inventory = Some(DriveInventoryReport {
                    drive_letter: state.cleaner_drive.clone(),
                    file_candidate_coverage: FileCandidateCoverage::RecordedBounded {
                        retained: rows.len(),
                    },
                    top_dirs: rows.clone(),
                    top_dirs_tracked_count: Some(rows.len()),
                    ..Default::default()
                });
                state.show_root_tree();
                state.selected_smart_ids.insert("recorded-review".into());
                let original_safe = state.selected_safe_paths.clone();
                let original_smart = state.selected_smart_ids.clone();

                let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
                host.width_dip = width;
                host.height_dip = height;
                let (window, _ptr) = attach_synthetic_focus_window(&mut host);

                let initial = host.cleaner_keyboard_scene();
                let first = initial.tree_evidence_edge(false).unwrap().clone();
                let last = initial.tree_evidence_edge(true).unwrap().clone();
                let second = initial.step_tree_evidence(&first, false).unwrap().clone();
                assert_ne!(first, second, "ordinal distinguishes exact duplicate rows");
                let file = initial.step_tree_evidence(&second, false).unwrap().clone();
                let unbound = initial.step_tree_evidence(&file, false).unwrap().clone();
                let mut count = 1;
                let mut current = &first;
                while let Some(next) = initial.step_tree_evidence(current, false) {
                    if next == current {
                        break;
                    }
                    count += 1;
                    current = next;
                }
                assert_eq!(count, 120);
                assert_eq!(current, &last);
                assert_eq!(initial.step_tree_evidence(&first, true), Some(&first));
                assert_eq!(initial.step_tree_evidence(&last, false), Some(&last));
                assert!(initial.smart_evidence_edge(false).is_none());
                assert!(initial.keyboard_target(&drill).is_none());
                assert!(initial.keyboard_target(&quarantine).is_none());
                assert!(initial.keyboard_target(&unbound_drill).is_none());

                let ordinary_first = initial
                    .next_keyboard_target(None, false)
                    .unwrap()
                    .action
                    .clone();
                let ordinary_last = initial
                    .next_keyboard_target(None, true)
                    .unwrap()
                    .action
                    .clone();
                host.keyboard_focus = Some(ordinary_last.clone());
                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.tree_evidence_focus.as_ref(), Some(&first));
                assert!(host.keyboard_focus.is_none() && host.smart_evidence_focus.is_none());
                let base = host.cleaner_keyboard_scene();
                let row = base.tree_evidence_rect(&first).unwrap();
                assert_eq!(row.h, 54.0);
                assert_eq!(base.content_viewport.intersect(row), Some(row));
                assert_eq!(
                    base.hit_test(row.right() - 20.0, row.y + 20.0),
                    Some(&drill)
                );
                assert_eq!(base.hit_test(row.x + 30.0, row.y + 20.0), None);
                assert!(!base
                    .hits
                    .iter()
                    .any(|hit| matches!(&hit.action, UiAction::QuarantineTreePath(_))));
                let painted = host.prepare_paint_scene();
                let hit_map = |scene: &Scene| {
                    scene
                        .hits
                        .iter()
                        .map(|hit| (hit.action.clone(), hit.rect))
                        .collect::<Vec<_>>()
                };
                assert_eq!(hit_map(&base), hit_map(&painted));
                assert_eq!(base.content_height, painted.content_height);
                assert_eq!(base.cmds.len() + 3, painted.cmds.len());
                assert!(matches!(
                    painted.cmds.get(painted.cmds.len() - 2),
                    Some(DrawCmd::StrokeRoundedRect { rect, width, .. })
                        if *rect == Rect::new(row.x + 1.0, row.y + 1.0, row.w - 2.0, row.h - 2.0)
                            && *width == 2.0
                ));
                for vk in [VK_RETURN.0, VK_SPACE.0] {
                    for repeat in [0, 1 << 30] {
                        unsafe {
                            wnd_proc(window.0, WM_KEYDOWN, WPARAM(vk as usize), LPARAM(repeat));
                        }
                    }
                }
                assert_eq!(host.tree_evidence_focus.as_ref(), Some(&first));
                assert!(host.step_tree_evidence_focus(true));
                assert_eq!(host.tree_evidence_focus.as_ref(), Some(&first));
                unsafe {
                    wnd_proc(window.0, WM_KEYDOWN, WPARAM(VK_DOWN.0 as usize), LPARAM(0));
                }
                assert_eq!(host.tree_evidence_focus.as_ref(), Some(&second));
                assert!(host.step_tree_evidence_focus(false));
                assert_eq!(host.tree_evidence_focus.as_ref(), Some(&file));
                let file_scene = host.cleaner_keyboard_scene();
                let file_rect = file_scene.tree_evidence_rect(&file).unwrap();
                assert_eq!(
                    file_scene.content_viewport.intersect(file_rect),
                    Some(file_rect)
                );
                assert_eq!(
                    file_scene.hit_test(file_rect.right() - 20.0, file_rect.y + 20.0),
                    None
                );
                assert!(host.step_tree_evidence_focus(false));
                assert_eq!(host.tree_evidence_focus.as_ref(), Some(&unbound));
                let unbound_scene = host.cleaner_keyboard_scene();
                let unbound_rect = unbound_scene.tree_evidence_rect(&unbound).unwrap();
                assert_eq!(
                    unbound_scene.hit_test(unbound_rect.right() - 20.0, unbound_rect.y + 20.0),
                    None
                );
                host.activate_cleaner_keyboard_focus(false);
                host.activate_cleaner_keyboard_focus(true);
                assert_eq!(host.state.selected_smart_ids, original_smart);
                assert_eq!(host.state.selected_safe_paths, original_safe);
                assert_eq!(host.state.tree_nodes, rows);
                assert!(host.state.tree_stack.is_empty());
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&ordinary_first));
                assert!(host.tree_evidence_focus.is_none());
                host.move_cleaner_keyboard_focus(true);
                assert_eq!(host.tree_evidence_focus.as_ref(), Some(&last));
                assert!(host.step_tree_evidence_focus(false));
                assert_eq!(host.tree_evidence_focus.as_ref(), Some(&last));
                let bottom = host.cleaner_keyboard_scene();
                let row = bottom.tree_evidence_rect(&last).unwrap();
                assert_eq!(row.h, 54.0);
                assert_eq!(bottom.content_viewport.intersect(row), Some(row));
                host.move_cleaner_keyboard_focus(true);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&ordinary_last));
                assert!(host.tree_evidence_focus.is_none());

                // Existing retirement paths never dispatch a row action.
                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.tree_evidence_focus.as_ref(), Some(&first));
                host.publish_pointer_scene(None);
                assert!(host.tree_evidence_focus.is_none());
                let fresh = host.cleaner_keyboard_scene();
                host.focus_tree_evidence(&fresh, &first);
                let drawn = host.prepare_paint_scene();
                host.publish_pointer_scene(Some(drawn));
                host.scroll_by(48.0);
                assert!(host.tree_evidence_focus.is_none());
                let fresh = host.cleaner_keyboard_scene();
                host.focus_tree_evidence(&fresh, &first);
                host.begin_scrollbar_drag(0.0, 100.0, 50.0);
                assert!(host.tree_evidence_focus.is_none());
                host.finish_scrollbar_drag();
                let fresh = host.cleaner_keyboard_scene();
                host.focus_tree_evidence(&fresh, &first);
                let resized_width = if width < 788.0 { 788 } else { 787 };
                host.on_resize(resized_width, height as u32);
                assert!(host.tree_evidence_focus.is_none());
                assert!(host.last_scene.is_none());
                let resized = host.cleaner_keyboard_scene();
                assert_eq!(resized.tree_evidence_rect(&first).unwrap().h, 54.0);
                host.on_resize(width as u32, height as u32);
                let fresh = host.cleaner_keyboard_scene();
                host.focus_tree_evidence(&fresh, &first);
                unsafe {
                    wnd_proc(window.0, WM_KILLFOCUS, WPARAM(0), LPARAM(0));
                }
                assert!(host.tree_evidence_focus.is_none());
                let fresh = host.cleaner_keyboard_scene();
                host.focus_tree_evidence(&fresh, &first);
                unsafe {
                    wnd_proc(window.0, WM_LBUTTONDOWN, WPARAM(0), LPARAM(0));
                }
                assert!(host.tree_evidence_focus.is_none());
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            }
        }
    }

    #[test]
    fn native_tree_evidence_nested_revision_and_scope_reject_stale_rows() {
        use crate::state::{archive_test_drive, CleanupSelection};
        use fadda_core::{
            DriveInventoryReport, FileCandidateCoverage, TreeChildrenProjection, TreeNodeSummary,
        };
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let mut state = stale_pointer_selected_cleaner_state();
        state.apply_drives(
            ["C", "D", "E", "F", "G", "H"]
                .into_iter()
                .map(archive_test_drive)
                .collect(),
            false,
        );
        state.cleaner_subtab = CleanerSubTab::Tree;
        let drive = state.cleaner_drive.clone();
        let scan_id = state.clean_scan_id;
        let rows = [("file", false), ("folder", true)]
            .into_iter()
            .map(|(name, is_dir)| TreeNodeSummary {
                frn: if is_dir { 9 } else { 0 },
                parent_frn: 7,
                name: name.into(),
                full_path: PathBuf::from(format!(r"{drive}:\Fixture\{name}")),
                size_bytes: 123,
                pct_of_drive: None,
                file_count: 1,
                is_dir,
                mtime_secs: 0,
            })
            .collect::<Vec<_>>();
        state.inventory = Some(DriveInventoryReport {
            drive_letter: drive.clone(),
            file_candidate_coverage: FileCandidateCoverage::RecordedBounded { retained: 2 },
            top_dirs: rows.clone(),
            ..Default::default()
        });
        state.show_root_tree();
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let (_window, _ptr) = attach_synthetic_focus_window(&mut host);
        let root = host.cleaner_keyboard_scene();
        let root_key = root.tree_evidence_edge(false).unwrap().clone();
        host.focus_tree_evidence(&root, &root_key);

        // Only construct the existing request token in memory. Never send a
        // WorkerCmd; replies below are fabricated state events.
        host.state.tree_stack.push((7, "nested".into()));
        let WorkerCmd::TreeChildren { request_id, .. } = host.state.request_tree_children(7) else {
            unreachable!()
        };
        let no_rows = |host: &WindowHost| {
            host.cleaner_keyboard_scene()
                .tree_evidence_edge(false)
                .is_none()
        };
        assert!(no_rows(&host));
        assert!(host.step_tree_evidence_focus(false));
        assert!(host.tree_evidence_focus.is_none());
        let send_rows = |id| {
            evt_tx
                .send(DesktopWorkerMessage::Event {
                    event: Box::new(WorkerEvent::TreeChildrenLoaded {
                        request_id: id,
                        projection: TreeChildrenProjection {
                            rows: rows.clone(),
                            tracked_count: Some(2),
                        },
                    }),
                    archive_written_prefix: None,
                    archive_stop_evidence: None,
                    analyze_ready_at: None,
                })
                .unwrap();
        };
        send_rows(request_id.wrapping_sub(1));
        host.poll_worker();
        assert!(host.state.tree_loading && no_rows(&host));
        send_rows(request_id);
        host.poll_worker();
        assert!(!host.state.tree_loading);
        let nested = host.cleaner_keyboard_scene();
        let nested_key = nested.tree_evidence_edge(false).unwrap().clone();
        assert_ne!(nested_key, root_key);
        assert!(nested.tree_evidence_rect(&root_key).is_none());
        assert!(nested.keyboard_target(&UiAction::TreeGoUp).is_some());
        host.focus_tree_evidence(&nested, &nested_key);
        send_rows(request_id);
        host.poll_worker();
        assert!(host.tree_evidence_focus.is_none());
        assert_eq!(host.state.tree_nodes, rows);

        // The same folder/rows can be loaded again with a new generation.
        let WorkerCmd::TreeChildren {
            request_id: replacement_id,
            ..
        } = host.state.request_tree_children(7)
        else {
            unreachable!()
        };
        assert_ne!(replacement_id, request_id);
        send_rows(replacement_id);
        host.poll_worker();
        let same_folder = host.cleaner_keyboard_scene();
        let current = same_folder.tree_evidence_edge(false).unwrap().clone();
        assert_ne!(current, nested_key);
        assert!(same_folder.tree_evidence_rect(&nested_key).is_none());
        assert_eq!(host.state.tree_stack, vec![(7, "nested".into())]);
        host.focus_tree_evidence(&same_folder, &current);
        host.state.tree_nodes[0].full_path = PathBuf::from(r"Z:\changed");
        host.activate_cleaner_keyboard_focus(false);
        assert!(host.tree_evidence_focus.is_none());
        host.state.tree_nodes[0] = rows[0].clone();

        let fresh = host.cleaner_keyboard_scene();
        host.focus_tree_evidence(&fresh, &current);
        host.state.pending_clean = Some(CleanupSelection {
            scan_id,
            drive: drive.clone(),
            paths: vec![],
            estimated_bytes: 0,
        });
        assert!(no_rows(&host));
        host.activate_cleaner_keyboard_focus(true);
        assert!(host.tree_evidence_focus.is_none());
        host.state.pending_clean = None;
        host.state.cleaner_busy = true;
        assert!(no_rows(&host));
        host.state.cleaner_busy = false;
        host.state.tree_loading = true;
        assert!(no_rows(&host));
        host.state.tree_loading = false;
        host.state.completed_clean_scan = None;
        assert!(no_rows(&host));
        host.state.completed_clean_scan = Some(scan_id);
        host.state.inventory.as_mut().unwrap().drive_letter = "Z".into();
        assert!(no_rows(&host));
        host.state.inventory.as_mut().unwrap().drive_letter = drive.clone();
        host.state.cleaner_drive = "Z".into();
        assert!(no_rows(&host));
        host.state.cleaner_drive = drive;

        // A folder-only projection exposes its actual displayed directory,
        // never the cached file row. The old reading token cannot transfer.
        let fresh = host.cleaner_keyboard_scene();
        host.focus_tree_evidence(&fresh, &current);
        host.state
            .inventory
            .as_mut()
            .unwrap()
            .file_candidate_coverage = FileCandidateCoverage::RequiresFullAnalysis;
        let folders = host.cleaner_keyboard_scene();
        let folder = folders.tree_evidence_edge(false).unwrap();
        assert_eq!(folders.tree_evidence_edge(true), Some(folder));
        assert!(folders.tree_evidence_rect(&current).is_none());
        host.activate_cleaner_keyboard_focus(false);
        assert!(host.tree_evidence_focus.is_none());
        host.focus_tree_evidence(&folders, folder);
        host.state.cleaner_subtab = CleanerSubTab::Smart;
        assert!(no_rows(&host));
        host.activate_cleaner_keyboard_focus(false);
        assert!(host.tree_evidence_focus.is_none());
        host.state.cleaner_subtab = CleanerSubTab::Tree;
        let folders = host.cleaner_keyboard_scene();
        host.focus_tree_evidence(&folders, folders.tree_evidence_edge(false).unwrap());
        host.state.tab = ActiveTab::Transfer;
        assert!(no_rows(&host));
        host.prepare_paint_scene();
        assert!(host.tree_evidence_focus.is_none());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_tree_reading_and_recovery_preview_group_do_not_cross_routes() {
        use crate::state::{archive_test_drive, UndeleteCategoryFilter, UndeleteSubTab};
        use fadda_core::{DriveInventoryReport, FileCandidateCoverage, TreeNodeSummary};
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = stale_pointer_selected_cleaner_state();
        state.apply_drives(
            ["C", "D", "E", "F", "G", "H"]
                .into_iter()
                .map(archive_test_drive)
                .collect(),
            false,
        );
        state.cleaner_subtab = CleanerSubTab::Tree;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_filter = UndeleteCategoryFilter::All;
        let rows = vec![TreeNodeSummary {
            frn: 9,
            parent_frn: 5,
            name: "synthetic-folder".into(),
            full_path: PathBuf::from(format!(r"{}:\Fixture\folder", state.cleaner_drive)),
            size_bytes: 123,
            pct_of_drive: None,
            file_count: 1,
            is_dir: true,
            mtime_secs: 0,
        }];
        state.inventory = Some(DriveInventoryReport {
            drive_letter: state.cleaner_drive.clone(),
            file_candidate_coverage: FileCandidateCoverage::RecordedBounded { retained: 1 },
            top_dirs: rows.clone(),
            top_dirs_tracked_count: Some(1),
            ..Default::default()
        });
        state.show_root_tree();
        let id = state.visible_undelete_entries().next().unwrap().id.clone();
        state.selected_undelete_ids.insert(id.clone());
        state.selected_smart_ids.insert("synthetic-review".into());
        let preview = UiAction::ToggleUndeletePreview(id);
        let selected = state.selected_undelete_ids.clone();
        let safe = state.selected_safe_paths.clone();
        let smart = state.selected_smart_ids.clone();
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let (_window, _ptr) = attach_synthetic_focus_window(&mut host);

        let tree = host.cleaner_keyboard_scene();
        let key = tree.tree_evidence_edge(false).unwrap().clone();
        assert!(tree.keyboard_target(&preview).is_none());
        assert!(tree.recovery_preview_tab_target(None, false).is_none());
        host.focus_tree_evidence(&tree, &key);
        assert!(!host.step_recovery_preview_focus(false));
        assert!(host.step_tree_evidence_focus(false));
        host.activate_cleaner_keyboard_focus(false);
        host.activate_cleaner_keyboard_focus(true);
        assert!(host.state.undelete_preview_id.is_none());
        assert!(host.keyboard_focus.is_none());

        host.handle_action(UiAction::SwitchTab(ActiveTab::Undelete));
        assert!(host.tree_evidence_focus.is_none());
        let recovery = host.cleaner_keyboard_scene();
        assert!(recovery.tree_evidence_rect(&key).is_none());
        assert!(recovery.tree_evidence_edge(false).is_none());
        assert!(recovery.keyboard_target(&preview).is_some());
        // A deliberately stale reading position is retired, never dispatched.
        host.tree_evidence_focus = Some(key.clone());
        host.activate_cleaner_keyboard_focus(false);
        assert!(host.tree_evidence_focus.is_none());
        assert!(host.state.undelete_preview_id.is_none());

        host.focus_cleaner_target(&recovery, &UiAction::PickUndeleteFolder);
        host.move_cleaner_keyboard_focus(false);
        assert!(!host.step_tree_evidence_focus(false));
        assert_eq!(host.keyboard_focus.as_ref(), Some(&preview));
        host.activate_cleaner_keyboard_focus(false);
        assert!(host.state.undelete_preview_id.is_some());
        assert!(host.tree_evidence_focus.is_none());
        assert_eq!(host.state.selected_undelete_ids, selected);

        host.handle_action(UiAction::SwitchTab(ActiveTab::Cleaner));
        assert!(host.keyboard_focus.is_none());
        assert!(host.state.undelete_preview_id.is_none());
        let returned = host.cleaner_keyboard_scene();
        assert!(returned.keyboard_target(&preview).is_none());
        assert!(returned.tree_evidence_edge(false).is_some());
        host.keyboard_focus = Some(preview);
        host.activate_cleaner_keyboard_focus(false);
        assert!(host.keyboard_focus.is_none());
        assert_eq!(host.state.tree_nodes, rows);
        assert!(host.state.tree_stack.is_empty());
        assert_eq!(host.state.selected_safe_paths, safe);
        assert_eq!(host.state.selected_smart_ids, smart);
        assert_eq!(host.state.selected_undelete_ids, selected);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_smart_evidence_and_archive_reader_focus_cannot_cross_routes() {
        use crate::state::{
            archive_test_drive, ArchiveSourcePathIssue, ArchiveSourcePathObservation,
        };
        use fadda_core::{
            DriveInventoryReport, FileCandidateCoverage, SmartFileCategory, SmartFinding,
            SmartReviewOrigin,
        };
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let mut state = stale_pointer_selected_cleaner_state();
        state.apply_drives(
            ["C", "D", "E", "F", "G", "H"]
                .into_iter()
                .map(archive_test_drive)
                .collect(),
            false,
        );
        state.cleaner_subtab = CleanerSubTab::Smart;
        // The fixture has a loaded hub: navigation itself requires no request.
        state.transfer_loaded = true;
        state.transfer_subtab = crate::state::TransferSubTab::BackupRestore;
        let id = "cross-route-evidence".to_owned();
        state.inventory = Some(DriveInventoryReport {
            drive_letter: state.cleaner_drive.clone(),
            file_candidate_coverage: FileCandidateCoverage::RecordedBounded { retained: 1 },
            smart_findings: vec![SmartFinding {
                id: id.clone(),
                path: PathBuf::from(format!(r"{}:\Fixture\review.bin", state.cleaner_drive)),
                name: "review.bin".into(),
                size_bytes: 1024,
                file_count: 1,
                age_days: 1,
                category: SmartFileCategory::OldInstaller,
                reason_ar: "مراجعة تجريبية".into(),
                review_origin: SmartReviewOrigin::Unavailable,
                is_dir: false,
                selected: false,
            }],
            ..Default::default()
        });
        state.selected_smart_ids.insert(id);
        let safe = state.selected_safe_paths.clone();
        let smart = state.selected_smart_ids.clone();

        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        let (_window, _ptr) = attach_synthetic_focus_window(&mut host);
        let scene = host.cleaner_keyboard_scene();
        let evidence = scene.smart_evidence_edge(false).unwrap().clone();
        host.focus_smart_evidence(&scene, &evidence);
        assert_eq!(host.smart_evidence_focus.as_ref(), Some(&evidence));
        host.handle_action(UiAction::SwitchTab(ActiveTab::Transfer));
        assert!(host.smart_evidence_focus.is_none());
        assert!(host.keyboard_focus.is_none());
        assert!(!host.step_smart_evidence_focus(false));
        let scene = host.cleaner_keyboard_scene();
        assert!(scene.smart_evidence_edge(false).is_none());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        // An explicit synthetic review is the only command allowed here.
        let review = UiAction::ReviewArchiveSourcePaths;
        host.focus_cleaner_target(&scene, &review);
        host.activate_cleaner_keyboard_focus(false);
        let Ok(WorkerCmd::ReviewArchiveSourcePaths { request_id }) = cmd_rx.try_recv() else {
            panic!("expected the explicit read-only review request");
        };
        let long = format!(r"D:\Synthetic\{}مستندات", "nested\\".repeat(160));
        evt_tx
            .send(DesktopWorkerMessage::Event {
                event: Box::new(WorkerEvent::ArchiveSourcePathsReviewed {
                    request_id,
                    rows: [
                        ArchiveSourcePathObservation::ResolvedPathOnly(long),
                        ArchiveSourcePathObservation::Unresolved(
                            ArchiveSourcePathIssue::LookupFailed,
                        ),
                        ArchiveSourcePathObservation::ResolvedPathOnly(r"E:\Synthetic\صور".into()),
                    ],
                }),
                archive_written_prefix: None,
                archive_stop_evidence: None,
                analyze_ready_at: None,
            })
            .unwrap();
        host.poll_worker();
        assert!(host.smart_evidence_focus.is_none());
        let row = ArchivePathRow::Documents;
        let open = UiAction::ArchiveSourcePathReader {
            request_id,
            row,
            page: None,
            command: ArchivePathCommand::Open,
        };
        let scene = host.cleaner_keyboard_scene();
        host.focus_cleaner_target(&scene, &open);
        host.activate_cleaner_keyboard_focus(false);
        let close = UiAction::ArchiveSourcePathReader {
            request_id,
            row,
            page: Some(0),
            command: ArchivePathCommand::Close,
        };
        assert_eq!(host.keyboard_focus.as_ref(), Some(&close));
        assert!(host.state.archive_path_viewer().is_some());
        assert!(host.smart_evidence_focus.is_none());
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

        host.handle_action(UiAction::SwitchTab(ActiveTab::Cleaner));
        assert_eq!(host.state.cleaner_subtab, CleanerSubTab::Smart);
        assert!(host.state.archive_path_viewer().is_none());
        assert!(host.keyboard_focus.is_none());
        assert!(host.smart_evidence_focus.is_none());
        let scene = host.cleaner_keyboard_scene();
        assert!(scene.keyboard_target(&close).is_none());
        assert_eq!(scene.smart_evidence_edge(false), Some(&evidence));
        // A coincident old reader action must not become a data action.
        host.keyboard_focus = Some(close);
        host.activate_cleaner_keyboard_focus(false);
        assert!(host.state.archive_path_viewer().is_none());
        assert!(host.smart_evidence_focus.is_none());
        host.keyboard_focus = Some(
            scene
                .next_keyboard_target(None, true)
                .unwrap()
                .action
                .clone(),
        );
        host.move_cleaner_keyboard_focus(false);
        assert_eq!(host.smart_evidence_focus.as_ref(), Some(&evidence));
        host.activate_cleaner_keyboard_focus(false);
        assert_eq!(host.state.selected_safe_paths, safe);
        assert_eq!(host.state.selected_smart_ids, smart);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn home_focus_survives_synthetic_background_completions() {
        use crate::state::{archive_test_drive, HomeGoal};
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("G")],
            false,
        );
        let scan_id = state.begin_clean_scan();
        state.cleaner_busy = true;
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        // Simulate an existing busy timer without starting a real timer.
        host.timer_running = true;
        let (window, ptr) = attach_synthetic_focus_window(&mut host);
        let focus = move || unsafe { (*ptr).keyboard_focus.clone() };
        let tab = move || unsafe { (*ptr).state.tab };
        let move_focus = move |backward| unsafe { (*ptr).move_cleaner_keyboard_focus(backward) };
        let post = |event: WorkerEvent| {
            evt_tx
                .send(DesktopWorkerMessage::Event {
                    event: Box::new(event),
                    archive_written_prefix: None,
                    archive_stop_evidence: None,
                    analyze_ready_at: None,
                })
                .unwrap();
            // Invoke the production message handler synchronously, using the
            // owned message-only HWND. No keyboard/desktop state is modified.
            assert_eq!(
                unsafe { wnd_proc(window.0, WM_APP_WORKER_EVENT, WPARAM(0), LPARAM(0)) }.0,
                0
            );
        };

        let recover = UiAction::OpenHomeGoal(HomeGoal::RecoverDeleted);
        let archive = UiAction::OpenHomeGoal(HomeGoal::ArchiveFiles);
        let inspect = UiAction::OpenHomeGoal(HomeGoal::InspectDrives);
        for _ in 0..3 {
            move_focus(false);
        }
        assert_eq!(tab(), ActiveTab::Home);
        assert_eq!(focus(), Some(recover.clone()));

        for (stage, event) in [
            WorkerEvent::Drives(vec![
                archive_test_drive("C"),
                archive_test_drive("G"),
                archive_test_drive("H"),
            ]),
            WorkerEvent::Analyzed {
                drive: "C".into(),
                scan_id,
                summary: crate::UiSummary::from_items(&[], 1, false, None, None, None),
                items: vec![],
                inventory: None,
                has_quarantine: false,
            },
            WorkerEvent::DeletedSafe {
                result: crate::ActionResult::Info("synthetic completion".into()),
                drives: vec![archive_test_drive("C"), archive_test_drive("G")],
                has_quarantine: false,
            },
        ]
        .into_iter()
        .enumerate()
        {
            let scroll = unsafe { (*ptr).state.current_scroll() };
            let before = unsafe { (*ptr).invalidation_requests.get() };
            post(event);
            assert_eq!(tab(), ActiveTab::Home);
            assert_eq!(focus(), Some(recover.clone()));
            assert_eq!(unsafe { (*ptr).state.current_scroll() }, scroll);
            assert_eq!(unsafe { (*ptr).invalidation_requests.get() }, before + 1);
            match stage {
                0 => assert_eq!(unsafe { (*ptr).state.drives.len() }, 3),
                1 => assert_eq!(unsafe { (*ptr).state.completed_clean_scan }, Some(scan_id)),
                2 => {
                    assert_eq!(unsafe { (*ptr).state.completed_clean_scan }, None);
                    assert!(unsafe { (*ptr).state.cleaner_status.is_some() });
                }
                _ => unreachable!(),
            }
            assert_eq!(
                unsafe { (*ptr).cleaner_keyboard_scene() }.keyboard_activation(&recover, false),
                Some(recover.clone())
            );
            move_focus(false);
            assert_eq!(focus(), Some(archive.clone()));
            move_focus(true);
            assert_eq!(focus(), Some(recover.clone()));
            move_focus(true);
            assert_eq!(focus(), Some(inspect.clone()));
            move_focus(false);
            assert_eq!(focus(), Some(recover.clone()));
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        }
        assert_eq!(unsafe { (*ptr).state.completed_clean_scan }, None);
        assert_eq!(unsafe { (*ptr).state.drives.len() }, 2);
        assert!(unsafe { (*ptr).state.cleaner_status.is_some() });

        // Keep the prior non-Home policy; Overview already had its own focus
        // repair. These are synthetic view transitions, not navigation actions.
        unsafe {
            (*ptr).state.tab = ActiveTab::Cleaner;
            (*ptr).keyboard_focus = Some(UiAction::RunAnalyze);
        }
        post(WorkerEvent::Drives(vec![archive_test_drive("C")]));
        assert_eq!(focus(), None);
        unsafe {
            (*ptr).state.tab = ActiveTab::Overview;
            (*ptr).keyboard_focus = Some(UiAction::RunFastOverview);
        }
        post(WorkerEvent::Drives(vec![archive_test_drive("C")]));
        assert_eq!(focus(), Some(UiAction::RunFastOverview));
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn overview_static_timer_polls_events_without_timer_only_redraws() {
        use crate::batch_scan::ScanEpoch;
        use crate::fast_overview::{OverviewEnd, OverviewEvent, OverviewUpdate, VolumeResult};
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Overview;
        state.drives_busy = false;
        assert!(state.fast_overview.begin().is_some());
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        // Simulated timer delivery: no worker, no volume I/O, no real timer.
        host.timer_running = true;
        let (window, ptr) = attach_synthetic_focus_window(&mut host);
        let timer = |id| {
            assert_eq!(
                unsafe { wnd_proc(window.0, WM_TIMER, WPARAM(id), LPARAM(0)) }.0,
                0
            );
        };
        let count = move || unsafe { (*ptr).invalidation_requests.get() };
        let tick = move || unsafe { (*ptr).state.anim_tick };
        let focus = move || unsafe { (*ptr).keyboard_focus.clone() };
        let post = |epoch, update| {
            evt_tx
                .send(DesktopWorkerMessage::Event {
                    event: Box::new(WorkerEvent::FastOverview(OverviewEvent {
                        epoch: ScanEpoch(epoch),
                        update,
                    })),
                    archive_written_prefix: None,
                    archive_stop_evidence: None,
                    analyze_ready_at: None,
                })
                .unwrap();
        };

        let static_scene = unsafe { (*ptr).cleaner_keyboard_scene() }.cmds;
        let initial_tick = tick();
        for _ in 0..4 {
            timer(ANIM_TIMER_ID);
        }
        assert_eq!(tick(), initial_tick + 4);
        assert_eq!(count(), 0);
        assert_eq!(
            unsafe { (*ptr).cleaner_keyboard_scene() }.cmds,
            static_scene
        );
        timer(ANIM_TIMER_ID + 1);
        assert_eq!(tick(), initial_tick + 4);
        assert_eq!(count(), 0);

        // Deliberately omit the worker-notification message. The timer must
        // still drain and present the synthetic status change exactly once.
        post(1, OverviewUpdate::Discovered(vec![b'X']));
        timer(ANIM_TIMER_ID);
        assert_eq!(count(), 1);
        assert_eq!(unsafe { (*ptr).state.fast_overview.rows().count() }, 1);
        assert!(unsafe { (*ptr).state.fast_overview.busy() });
        timer(ANIM_TIMER_ID);
        assert_eq!(count(), 1);

        // A terminal event retires the cancel target and redraws through the
        // existing focus repair and event path, not the static timer.
        unsafe { (*ptr).keyboard_focus = Some(UiAction::CancelFastOverview) };
        post(1, OverviewUpdate::Started(b'X'));
        post(
            1,
            OverviewUpdate::VolumeDone(
                b'X',
                VolumeResult::Complete {
                    identity_name_rows: 11,
                    elapsed_ms: 1,
                },
            ),
        );
        post(1, OverviewUpdate::End(OverviewEnd::Complete));
        let before = count();
        timer(ANIM_TIMER_ID);
        assert_eq!(count(), before + 2);
        assert_eq!(
            unsafe { (*ptr).state.fast_overview.end() },
            Some(OverviewEnd::Complete)
        );
        assert!(!unsafe { (*ptr).state.fast_overview.busy() });
        assert_eq!(focus(), Some(UiAction::RunFastOverview));

        // A cancel request has its existing direct-action redraw, and a later
        // terminal cancellation is still admitted by timer polling.
        unsafe {
            assert!((*ptr).state.fast_overview.begin().is_some());
            (*ptr).timer_running = true;
            (*ptr).keyboard_focus = Some(UiAction::CancelFastOverview);
        }
        let before = count();
        unsafe { (*ptr).handle_action(UiAction::CancelFastOverview) };
        assert_eq!(count(), before + 1);
        assert!(unsafe { (*ptr).state.fast_overview.cancelling() });
        timer(ANIM_TIMER_ID);
        assert_eq!(count(), before + 1);
        post(2, OverviewUpdate::End(OverviewEnd::Cancelled));
        timer(ANIM_TIMER_ID);
        assert_eq!(count(), before + 3);
        assert_eq!(
            unsafe { (*ptr).state.fast_overview.end() },
            Some(OverviewEnd::Cancelled)
        );

        // An absent notification is not the only fallback: disconnection
        // still clears pending work and redraws the unavailable state.
        unsafe {
            assert!((*ptr).state.fast_overview.begin().is_some());
            (*ptr).timer_running = true;
            (*ptr).keyboard_focus = Some(UiAction::CancelFastOverview);
        }
        drop(evt_tx);
        let before = count();
        timer(ANIM_TIMER_ID);
        assert_eq!(count(), before + 1);
        assert_eq!(
            unsafe { (*ptr).state.fast_overview.end() },
            Some(OverviewEnd::WorkerDisconnected)
        );
        assert_eq!(focus(), None);

        // Other pages keep the preexisting busy-animation redraw policy.
        unsafe {
            (*ptr).state.tab = ActiveTab::Cleaner;
            (*ptr).state.cleaner_busy = true;
            (*ptr).timer_running = true;
        }
        let before = count();
        let before_tick = tick();
        let animated_scene = unsafe { (*ptr).cleaner_keyboard_scene() }.cmds;
        timer(ANIM_TIMER_ID);
        assert_eq!(count(), before + 1);
        assert_eq!(tick(), before_tick + 1);
        assert_ne!(
            unsafe { (*ptr).cleaner_keyboard_scene() }.cmds,
            animated_scene
        );
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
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
            .send(DesktopWorkerMessage::Event {
                event: Box::new(WorkerEvent::Drives(vec![c, h])),
                archive_written_prefix: None,
                archive_stop_evidence: None,
                analyze_ready_at: None,
            })
            .unwrap();
        host.poll_worker();
        host.handle_action(stale);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        assert!(!host.state.drives_busy && host.state.transfer_busy);
        evt_tx
            .send(DesktopWorkerMessage::Event {
                event: Box::new(WorkerEvent::TransferHubLoaded {
                    backups: vec![],
                    keys: vec![],
                }),
                archive_written_prefix: None,
                archive_stop_evidence: None,
                analyze_ready_at: None,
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
    fn native_duplicate_local_retention_text_and_row_reveal_at_default_scale() {
        use crate::duplicate_review::retention_anchor::{OTHER_AR, SCOPE_AR, UNMARKED_AR};
        use crate::duplicate_review::{DuplicateReview, MatchGroup, RejectedInput};
        use std::{ffi::OsString, os::windows::ffi::OsStringExt};
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;
        const EPS: f32 = 0.75;
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("headless native DirectWrite resources");
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .expect("headless in-memory WIC");

        fn run<'a>(scene: &'a Scene, exact: &str) -> &'a DrawCmd {
            scene
                .cmds
                .iter()
                .find(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == exact))
                .unwrap_or_else(|| panic!("missing exact text: {exact}"))
        }
        fn rect_of(run: &DrawCmd) -> Rect {
            let DrawCmd::Text { rect, .. } = run else {
                unreachable!()
            };
            *rect
        }
        fn measure(d2d: &mut D2dResources, draw: &DrawCmd) -> (bool, String) {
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
            } = draw
            else {
                unreachable!()
            };
            let format = d2d
                .text_format(TextFormatKey {
                    size_tenths: (*size * 10.0).round() as u32,
                    weight: *weight,
                    rtl: *rtl,
                    align: *align,
                    valign: *valign,
                    wrap: *wrap,
                })
                .expect("production font key");
            let utf16 = to_utf16(text);
            unsafe {
                let layout = d2d
                    .dwrite_factory
                    .CreateTextLayout(&utf16, &format, rect.w.max(1.0), rect.h.max(1.0))
                    .expect("DirectWrite layout");
                let mut m = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut m).expect("actual text metrics");
                assert!(m.lineCount > 0);
                let mut lines = vec![DWRITE_LINE_METRICS::default(); m.lineCount as usize];
                let mut actual = 0;
                layout
                    .GetLineMetrics(Some(&mut lines), &mut actual)
                    .expect("line metrics");
                let ink = layout.GetOverhangMetrics().expect("ink overhang");
                let covered: usize = lines.iter().map(|line| line.length as usize).sum();
                let trimmed = lines.iter().any(|line| line.isTrimmed.as_bool());
                let ok = actual == m.lineCount
                    && covered == utf16.len()
                    && !trimmed
                    && m.top >= -EPS
                    && m.top + m.height <= rect.h + EPS
                    && m.left >= -EPS
                    && m.left + m.width <= rect.w + EPS
                    && [ink.left, ink.top, ink.right, ink.bottom]
                        .iter()
                        .all(|edge| *edge <= EPS);
                (
                    ok,
                    format!(
                        "{}x{} DIP, units={}/{}, lines={}, trimmed={}, metrics={m:?}, ink={ink:?}",
                        rect.w,
                        rect.h,
                        covered,
                        utf16.len(),
                        m.lineCount,
                        trimmed
                    ),
                )
            }
        }

        fn action_for(state: &AppState, number: usize) -> UiAction {
            let offer = state
                .duplicate_review
                .retention_offer(number)
                .expect("admitted intent");
            let intent = offer.intent;
            UiAction::SetDuplicateRetentionIntent {
                report_id: intent.report_id,
                group_index: intent.group_index,
                revision: intent.revision,
                input_number: intent.input_number,
                keep: intent.keep,
            }
        }
        fn local_keys(scene: &Scene) -> Vec<usize> {
            let Some(first) = scene.next_keyboard_target(None, false) else {
                return vec![];
            };
            let mut keys = Vec::new();
            let mut traversed = Vec::new();
            let mut action = first.action.clone();
            loop {
                assert!(
                    !traversed.contains(&action),
                    "non-cyclic keyboard traversal"
                );
                traversed.push(action.clone());
                if let UiAction::SetDuplicateRetentionIntent { input_number, .. } = &action {
                    keys.push(*input_number);
                }
                let next = scene
                    .next_keyboard_target(Some(&action), false)
                    .unwrap()
                    .action
                    .clone();
                if next == first.action {
                    break;
                }
                action = next;
            }
            keys
        }

        let prefix = r"G:\Fixture\أرشيف_2026\Report_😀_";
        let tail = ".bin";
        let fixed_units = prefix.encode_utf16().count() + tail.encode_utf16().count();
        let boundary = format!("{prefix}{}{tail}", "W".repeat(128 - fixed_units));
        assert_eq!(boundary.encode_utf16().count(), 128);
        let arabic = r"G:\Fixture\ليلى\نسخة.bin";
        let mixed = r"G:\Fixture\صور\Archive_2026_😀\ملف A.bin";
        let mut paths: Vec<PathBuf> = (1..=16)
            .map(|n| PathBuf::from(format!(r"G:\Fixture\unused-{n}.bin")))
            .collect();
        paths[0] = PathBuf::from(arabic);
        paths[1] = PathBuf::from(mixed);
        paths[15] = PathBuf::from(boundary.as_str());
        let mut failures = Vec::new();
        let mut measured = 0usize;
        let mut rendered = 0usize;
        let mut withheld_path_overflows = 0usize;
        let mut witness = false;

        for (width, height) in [(640.0, 460.0), (820.0, 560.0), (1060.0, 720.0)] {
            let mut state = AppState::new("synthetic".into(), false, false, false);
            state.tab = ActiveTab::Cleaner;
            state.cleaner_subtab = CleanerSubTab::Duplicates;
            state.drives_busy = false;
            assert!(state.duplicate_review.select(paths.clone()));
            let request = state.duplicate_review.begin().unwrap();
            assert_eq!(request.id, 1);
            let report = DuplicateReview {
                groups: vec![MatchGroup {
                    input_numbers: vec![1, 2, 16],
                    logical_bytes_per_file: 2 * 1024 * 1024,
                }],
                accepted_inputs: 15,
                unverified: 12,
                limit_reached: true,
                rejected: vec![RejectedInput {
                    input_number: 3,
                    reason: "same file or hard-link alias".into(),
                }],
                ..Default::default()
            };
            assert!(state.duplicate_review.finish(request.id, Ok(report)));
            for (phase, active) in [("unmarked", None), ("marked", Some(16)), ("cleared", None)] {
                if phase != "unmarked" {
                    let key = action_for(&state, 16);
                    assert!(
                        crate::layout::apply_duplicate_retention_local(&mut state, &key).is_some()
                    );
                    assert_eq!(
                        state.duplicate_review.retention_offer(16).unwrap().anchor,
                        active
                    );
                }
                state.set_current_scroll(0.0);
                let top = build_scene(&state, width, height, None, None);
                assert_eq!(local_keys(&top), [1, 2, 16]);
                assert!(top.keyboard_target(&UiAction::PickDuplicateFiles).is_some());
                assert!(top
                    .keyboard_target(&UiAction::VerifyDuplicateFiles)
                    .is_some());
                for forbidden in [
                    UiAction::RequestConfirmClean,
                    UiAction::ConfirmClean,
                    UiAction::QuarantineSelectedSmart,
                    UiAction::ToggleSmartSelectAll,
                ] {
                    assert!(top.keyboard_target(&forbidden).is_none());
                    assert!(!top.hits.iter().any(|hit| hit.action == forbidden));
                }
                let context = format!("{width}x{height} {phase}");
                let historical = top.cmds.iter().find(|cmd| matches!(cmd, DrawCmd::Text { text, .. }
                    if text.starts_with("1 مجموعة تطابقت بياناتها الأساسية وقت التحقق • للعرض فقط\n"))).expect("historical comparison receipt");
                let mut all = vec![
                    ("intent-scope", run(&top, SCOPE_AR)),
                    (
                        "intent-status",
                        run(
                            &top,
                            if active.is_some() {
                                OTHER_AR
                            } else {
                                UNMARKED_AR
                            },
                        ),
                    ),
                    ("historical-receipt", historical),
                    (
                        "no-reclaim",
                        run(&top, "المساحة اللي ممكن تتحرّر مش محسوبة."),
                    ),
                    (
                        "alias-not-copy",
                        run(&top, "الأسماء المختلفة لنفس الملف مش نسخ منفصلة."),
                    ),
                    ("pick", run(&top, "اختار الملفات")),
                    ("verify", run(&top, "تحقّق")),
                ];
                let group_copy = top.cmds.iter().find(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text.contains("الملفات رقم 1، 2، 16") && text.contains("حجم البيانات الأساسية لكل ملف"))).expect("exact group ordinal copy");
                all.push(("group-ordinals", group_copy));
                for &(name, draw) in &all {
                    let (ok, detail) = measure(&mut d2d, draw);
                    measured += 1;
                    if !ok {
                        failures.push(format!("{context} {name}: {detail}"));
                    }
                }
                // Real DWrite negative witness: same production font and text,
                // an intentionally tiny text box must not pass the fit check.
                if !witness {
                    let mut tiny = run(&top, SCOPE_AR).clone();
                    if let DrawCmd::Text { rect, .. } = &mut tiny {
                        rect.w = 16.0;
                        rect.h = 12.0;
                    }
                    witness = !measure(&mut d2d, &tiny).0;
                    assert!(witness, "tiny-box clipping witness");
                }

                for number in [1, 2, 16] {
                    let key = action_for(&state, number);
                    let button_label = if active == Some(number) {
                        format!("إلغاء نية رقم {number}")
                    } else {
                        format!("أنوي الاحتفاظ برقم {number}")
                    };
                    let status = if active == Some(number) {
                        "نية احتفاظك • مجموعة 1"
                    } else if active.is_some() {
                        "للمراجعة فقط • مجموعة 1"
                    } else {
                        "اختيار اختياري • مجموعة 1"
                    };
                    let path = paths[number - 1].to_str().unwrap();
                    let ordinal = format!("{number}.");
                    let target = top.keyboard_target(&key).expect("current intent key").rect;
                    let status_run = top.cmds.iter().find(|cmd| matches!(cmd, DrawCmd::Text { text, rect, .. } if text == status && rect.y == target.y)).expect("row intent status");
                    let path_run = run(&top, path);
                    let ordinal_run = run(&top, &ordinal);
                    let label_run = run(&top, &button_label);
                    for (name, draw) in [
                        ("path", path_run),
                        ("ordinal", ordinal_run),
                        ("button", label_run),
                        ("status", status_run),
                    ] {
                        let (ok, detail) = measure(&mut d2d, draw);
                        measured += 1;
                        if !ok {
                            failures.push(format!("{context} input={number} {name}: {detail}"));
                        }
                    }
                    assert!(rect_of(path_run).bottom() < target.y);
                    assert!(rect_of(ordinal_run).bottom() < target.y);

                    for (origin, initial) in [("top", 0.0), ("bottom", top.max_scroll)] {
                        state.set_current_scroll(initial);
                        let before = build_scene(&state, width, height, None, None);
                        state.set_current_scroll(
                            before.reveal_keyboard_target(&key).expect("intent reveal"),
                        );
                        let visible = build_scene(&state, width, height, None, None);
                        let button = visible.keyboard_target(&key).unwrap().rect;
                        let vp = visible.content_viewport;
                        let path_rect = rect_of(run(&visible, path));
                        let ordinal_rect = rect_of(run(&visible, &ordinal));
                        let label_rect = rect_of(run(&visible, &button_label));
                        let whole_row_evidence = [path_rect, ordinal_rect, button, label_rect]
                            .iter()
                            .all(|rect| vp.intersect(*rect) == Some(*rect));
                        if !whole_row_evidence {
                            failures.push(format!("{context} input={number} from-{origin} row evidence clipped: path={path_rect:?} ordinal={ordinal_rect:?} button={button:?} vp={vp:?}"));
                        }
                        assert_eq!(vp.intersect(button), Some(button));
                        assert!(visible
                            .hits
                            .iter()
                            .any(|hit| hit.action == key && hit.rect == button));
                        assert_eq!(
                            visible.hit_test(button.x + button.w / 2.0, button.y + button.h / 2.0),
                            Some(&key)
                        );
                        assert_eq!(visible.keyboard_activation(&key, true), None);
                        assert_eq!(visible.keyboard_activation(&key, false), Some(key.clone()));
                        if number == 16 && origin == "top" {
                            unsafe {
                                render_scene_to_bitmap(
                                    &mut d2d,
                                    &wic,
                                    &visible,
                                    width as u32,
                                    height as u32,
                                )
                                .expect("headless WIC scene EndDraw");
                            }
                            rendered += 1;
                        }
                    }
                    // Deliberate manual scrolling can expose only the button,
                    // while the exact numbered path is above the viewport.
                    // Activation must first reveal the identifying row.
                    state.set_current_scroll((target.y - 8.0).clamp(0.0, top.max_scroll));
                    let manual = build_scene(&state, width, height, None, None);
                    let vp = manual.content_viewport;
                    let btn = manual.keyboard_target(&key).unwrap().rect;
                    let path_rect = rect_of(run(&manual, path));
                    if vp.intersect(btn) == Some(btn)
                        && vp.intersect(path_rect) != Some(path_rect)
                        && manual.keyboard_activation(&key, false).is_some()
                    {
                        failures.push(format!("{context} input={number} manual key activates with identifying path clipped"));
                    }
                }
            }

            // Malformed/zero/missing-representability and above-pilot length
            // are inert display controls negative cases, never verifier inputs.
            let long = format!("{boundary}X");
            assert_eq!(long.encode_utf16().count(), 129);
            let lossy = PathBuf::from(OsString::from_wide(&[0xD800]));
            assert!(lossy.to_str().is_none());
            for (label, chosen, bytes) in [
                (
                    "zero",
                    vec![PathBuf::from("zero-a"), PathBuf::from("zero-b")],
                    0,
                ),
                (
                    "long",
                    vec![PathBuf::from("ordinary"), PathBuf::from(long)],
                    2 * 1024 * 1024,
                ),
                (
                    "lossy",
                    vec![PathBuf::from("ordinary"), lossy],
                    2 * 1024 * 1024,
                ),
            ] {
                let mut withheld = AppState::new("synthetic".into(), false, false, false);
                withheld.tab = ActiveTab::Cleaner;
                withheld.cleaner_subtab = CleanerSubTab::Duplicates;
                assert!(withheld.duplicate_review.select(chosen.clone()));
                let id = withheld.duplicate_review.begin().unwrap().id;
                assert!(withheld.duplicate_review.finish(
                    id,
                    Ok(DuplicateReview {
                        groups: vec![MatchGroup {
                            input_numbers: vec![1, 2],
                            logical_bytes_per_file: bytes
                        }],
                        accepted_inputs: 2,
                        ..Default::default()
                    })
                ));
                let scene = build_scene(&withheld, width, height, None, None);
                assert!(local_keys(&scene).is_empty());
                assert!(scene
                    .keyboard_target(&UiAction::PickDuplicateFiles)
                    .is_some());
                assert!(scene
                    .keyboard_target(&UiAction::VerifyDuplicateFiles)
                    .is_some());
                let unavailable = run(&scene, "نية الاحتفاظ غير متاحة للتقرير ده. نتائج التحقق للعرض فقط؛ ممكن تحتاج تحقق جديد.");
                let (ok, detail) = measure(&mut d2d, unavailable);
                measured += 1;
                if !ok {
                    failures.push(format!(
                        "{width}x{height} {label} unavailable copy: {detail}"
                    ));
                }
                for path in chosen {
                    let display = path.to_string_lossy();
                    let (fits, _) = measure(&mut d2d, run(&scene, display.as_ref()));
                    if !fits {
                        withheld_path_overflows += 1;
                    }
                }
            }
        }
        for failure in &failures {
            println!("RETENTION_DWRITE_FAILURE {failure}");
        }
        println!("RETENTION_DWRITE_SUMMARY measured_runs={measured} in_memory_enddraw={rendered} admitted_fit_or_reveal_failures={} withheld_readonly_path_overflows={withheld_path_overflows} tiny_box_negative={witness} widths=640,820,1060 states=unmarked,marked,cleared historical_scope=true actual_device_worker=false", failures.len());
        assert!(
            failures.is_empty(),
            "retention DWrite/row reveal failures: {}",
            failures.len()
        );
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
            selected_source_letter: None,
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
    fn native_appmove_destination_caption_distinguishes_recorded_choice_from_policy() {
        use crate::state::{archive_test_drive, AppSubTab};

        const CHOSEN: &str = "الوجهة المختارة";
        const UNLISTED: &str = "الوجهة مش ظاهرة";
        const NOT_ALLOWED: &str = "وجهة غير مسموحة";
        let scenarios: &[(&str, &[&str], &str)] = &[
            ("G", &["C", "G"], CHOSEN),
            ("g", &["C", "G"], CHOSEN),
            ("G", &["C", "H"], UNLISTED),
            ("g", &[], UNLISTED),
            ("H", &["C", "G", "H"], NOT_ALLOWED),
            ("h", &["C", "H"], NOT_ALLOWED),
            ("Z", &["C", "G"], NOT_ALLOWED),
        ];
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::AppMove;
        state.app_subtab = AppSubTab::Move;
        let mut app = state.apps[0].clone();
        app.id = "synthetic-app".into();
        app.name = "Fixture".into();
        app.drive_letter = "C".into();
        app.is_moved = false;
        app.install_path = PathBuf::from(r"C:\Fixture\Tool");
        state.apps = vec![app];
        let confirm = UiAction::ConfirmMoveApp(0);
        let cancel = UiAction::CancelMoveApp;
        state.pending_move_idx = Some(0);
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for width in [640.0, 820.0, 1060.0] {
                for &(selected, letters, caption) in scenarios {
                    state.appmove_target_drive = selected.into();
                    state.drives = letters.iter().copied().map(archive_test_drive).collect();
                    for busy in [false, true] {
                        state.apps_busy = busy;
                        let scene = build_scene(&state, width, 720.0, None, None);
                        let find = |expected: &str| {
                            scene.cmds.iter().find_map(|cmd| match cmd {
                                DrawCmd::Text { text, rect, .. } if text == expected => Some(*rect),
                                _ => None,
                            })
                        };
                        let heading = find("٣. اتأكد من البرنامج والوجهة")
                            .expect("actual selected review heading");
                        let x = heading.x - 14.0;
                        let y = heading.y - 8.0;
                        let half = (heading.w + 28.0 - 38.0) / 2.0;
                        let chosen_caption = Rect::new(x + 14.0, y + 60.0, half, 18.0);
                        let chosen_letter = Rect::new(x + 14.0, y + 78.0, half, 20.0);
                        let raw_letter = format!("{selected}:");
                        assert_eq!(find(caption), Some(chosen_caption));
                        for other in [CHOSEN, UNLISTED, NOT_ALLOWED] {
                            if other != caption {
                                assert!(find(other).is_none());
                            }
                        }
                        assert_eq!(
                            find("القرص الحالي"),
                            Some(Rect::new(x + heading.w + 14.0 - half, y + 60.0, half, 18.0))
                        );
                        for (expected, rect, rtl) in [
                            (caption, chosen_caption, true),
                            (raw_letter.as_str(), chosen_letter, false),
                        ] {
                            let cmd = scene
                                .cmds
                                .iter()
                                .find(|cmd| {
                                    matches!(
                                        cmd, DrawCmd::Text { text, rect: actual, .. }
                                            if text == expected && *actual == rect
                                    )
                                })
                                .expect("actual exact selected caption or letter, not policy pill");
                            assert_eq!(scene.hit_test(rect.x + 2.0, rect.y + 2.0), None);
                            let mut one = scene.clone();
                            one.cmds = vec![cmd.clone()];
                            let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                                unreachable!("only text");
                            };
                            const EDGE_EPS: f32 = 0.001;
                            let vp = scene.content_viewport;
                            assert!(
                                rect.x >= vp.x - EDGE_EPS
                                    && rect.y >= vp.y - EDGE_EPS
                                    && rect.right() <= vp.right() + EDGE_EPS
                                    && rect.bottom() <= vp.bottom() + EDGE_EPS
                            );
                            rect.x = 0.0;
                            rect.y = 0.0;
                            one.content_viewport = *rect;
                            assert_ordered_text_fits(
                                &one,
                                "AppMove recorded choice caption",
                                &[(expected, rtl)],
                                false,
                            );
                        }
                        // Caption-only change: preserve existing pointer gates,
                        // raw index, labels, button widths and relative placement.
                        let confirm_text = find("ابدأ النقل").expect("existing CTA");
                        let cancel_text = find("إلغاء").expect("existing cancellation");
                        assert_eq!(
                            confirm_text,
                            Rect::new(x + 22.0, confirm_text.y, 92.0, 34.0)
                        );
                        assert_eq!(
                            cancel_text,
                            Rect::new(x + 138.0, confirm_text.y, 66.0, 34.0)
                        );
                        assert!(confirm_text.y > chosen_letter.bottom());
                        assert_eq!(
                            scene.hit_test(confirm_text.x + 2.0, confirm_text.y + 2.0),
                            (!busy).then_some(&confirm)
                        );
                        assert_eq!(
                            scene.hit_test(cancel_text.x + 2.0, cancel_text.y + 2.0),
                            Some(&cancel)
                        );
                        assert_eq!(
                            scene
                                .hits
                                .iter()
                                .filter(|hit| hit.action == confirm)
                                .count(),
                            usize::from(!busy)
                        );
                        assert!(scene.keyboard_target(&confirm).is_none());
                        assert_eq!(state.pending_move_idx, Some(0));
                        assert_eq!(state.appmove_target_drive, selected);
                        assert_eq!(state.apps[0].name, "Fixture");
                        assert_eq!(
                            state.apps[0].install_path,
                            PathBuf::from(r"C:\Fixture\Tool")
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn compact_appmove_destination_free_basis_fits_directwrite() {
        use crate::state::AppSubTab;
        use fadda_core::drives::NativeDriveInfo;

        const GIB: u64 = 1024 * 1024 * 1024;
        const LABEL: &str = "فراغ القرص";
        const NOTE: &str = "المتاح لك غير مقاس";
        const UNKNOWN: &str = "المساحة مش معروفة";
        let scenarios = [
            (60 * GIB, 30 * GIB, 30 * GIB, Some("30.00 GB")),
            (128 * GIB, 0, 129 * GIB, Some("129.00 GB")),
            (128 * GIB, 128 * GIB, 0, Some("0 B")),
            (0, 0, 30 * GIB, None),
        ];
        for width in [640.0, 820.0, 1060.0] {
            for subtab in [
                AppSubTab::Move,
                AppSubTab::PersonalFolders,
                AppSubTab::UnusedAndManage,
            ] {
                let mut state = AppState::demo_preview("synthetic".into(), false);
                state.tab = ActiveTab::AppMove;
                state.app_subtab = subtab;
                state.appmove_target_drive = "G".into();
                for (total_bytes, used_bytes, free_bytes, expected) in scenarios {
                    state.drives = vec![NativeDriveInfo {
                        letter: "G".into(),
                        label: "Fixture drive".into(),
                        filesystem: "NTFS".into(),
                        drive_type: "Fixed".into(),
                        total_bytes,
                        used_bytes,
                        free_bytes,
                        is_system_drive: false,
                    }];
                    let scene = build_scene(&state, width, 720.0, None, None);
                    if let Some(value) = expected {
                        assert_ordered_text_fits(
                            &scene,
                            "AppMove destination volume-free basis",
                            &[(LABEL, true), (value, false), (NOTE, true)],
                            false,
                        );
                    } else {
                        assert_ordered_text_fits(
                            &scene,
                            "AppMove destination capacity unavailable",
                            &[(UNKNOWN, true)],
                            false,
                        );
                    }
                }
            }
        }
        println!(
            "APPMOVE_VOLUME_FREE_DWRITE compact_three_widths=true three_subtabs=true quota_zero_unknown=true no_trim=true no_worker=true"
        );
    }

    #[test]
    fn native_appmove_visible_names_preserve_raw_selected_identity() {
        use crate::state::{archive_test_drive, AppSubTab};

        // Exact short fabricated display strings. Literal escape-looking
        // names may still display alike; this is not unique identity proof.
        let names = [
            ("برنامج A", "برنامج A"),
            ("A\u{061c}ب", r"A\u{61c}ب"),
            ("A\u{200e}ب", r"A\u{200e}ب"),
            ("A\u{200f}ب", r"A\u{200f}ب"),
            ("A\u{202a}ب", r"A\u{202a}ب"),
            ("A\u{202b}ب", r"A\u{202b}ب"),
            ("A\u{202c}ب", r"A\u{202c}ب"),
            ("A\u{202d}ب", r"A\u{202d}ب"),
            ("A\u{202e}ب", r"A\u{202e}ب"),
            ("A\u{2066}ب", r"A\u{2066}ب"),
            ("A\u{2067}ب", r"A\u{2067}ب"),
            ("A\u{2068}ب", r"A\u{2068}ب"),
            ("A\u{2069}ب", r"A\u{2069}ب"),
            ("A\nب", r"A\u{a}ب"),
            (r"A\u{202e}ب", r"A\u{202e}ب"),
        ];
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::AppMove;
        state.app_subtab = AppSubTab::Move;
        state.appmove_target_drive = "G".into();
        state.drives = ["C", "G"].into_iter().map(archive_test_drive).collect();
        let template = state.apps[0].clone();
        state.apps = ["Other", "Fixture"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| fadda_mover::DetectedApp {
                id: format!("fixture-app-{i}"),
                name: name.into(),
                drive_letter: "C".into(),
                install_path: PathBuf::from(format!(r"C:\Fixture\Tool{i}")),
                is_moved: false,
                ..template.clone()
            })
            .collect();
        let raw_id = state.apps[1].id.clone();
        let raw_path = state.apps[1].install_path.clone();
        let request = UiAction::RequestMoveApp(1);
        let confirm = UiAction::ConfirmMoveApp(1);
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for width in [640.0, 820.0, 1060.0] {
                for (raw, visible) in names {
                    state.apps[1].name = raw.into();
                    state.pending_move_idx = None;
                    state.set_current_scroll(0.0);
                    let ready = build_scene(&state, width, 720.0, None, None);
                    let pointer = ready.hits.iter().find(|hit| hit.action == request).unwrap();
                    assert_eq!(
                        ready.hit_test(pointer.rect.x + 2.0, pointer.rect.y + 2.0),
                        Some(&request)
                    );
                    let check_name = |scene: &Scene, size_expected: f32| {
                        let runs: Vec<_> = scene
                            .cmds
                            .iter()
                            .filter(|cmd| {
                                matches!(
                                    cmd, DrawCmd::Text { text, size, rtl: false, wrap: false, .. }
                                        if text == visible && *size == size_expected
                                )
                            })
                            .collect();
                        assert_eq!(runs.len(), 1, "exact recorded name display role");
                        if raw != visible {
                            assert!(!scene.cmds.iter().any(|cmd| matches!(
                                cmd, DrawCmd::Text { text, size, .. }
                                    if text == raw && *size == size_expected
                            )));
                        }
                        let mut one = scene.clone();
                        one.cmds = vec![runs[0].clone()];
                        let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                            unreachable!("text only");
                        };
                        const EDGE_EPS: f32 = 0.001;
                        let vp = scene.content_viewport;
                        assert!(
                            rect.x >= vp.x - EDGE_EPS
                                && rect.y >= vp.y - EDGE_EPS
                                && rect.right() <= vp.right() + EDGE_EPS
                                && rect.bottom() <= vp.bottom() + EDGE_EPS
                        );
                        if width == 640.0 {
                            assert_eq!(rect.w, if size_expected == 13.5 { 98.0 } else { 308.0 });
                        }
                        assert_eq!(scene.hit_test(rect.x + 2.0, rect.y + 2.0), None);
                        rect.x = 0.0;
                        rect.y = 0.0;
                        one.content_viewport = *rect;
                        assert_ordered_text_fits(
                            &one,
                            "AppMove short visible recorded name",
                            &[(visible, false)],
                            false,
                        );
                    };
                    check_name(&ready, 13.5);
                    // Model only the existing review-only dispatcher selection.
                    state.pending_move_idx = Some(1);
                    let pending = build_scene(&state, width, 720.0, None, None);
                    check_name(&pending, 13.5);
                    check_name(&pending, 14.0);
                    let active = pending
                        .hits
                        .iter()
                        .find(|hit| hit.action == confirm)
                        .expect("raw selected index still has its original confirmation");
                    assert_eq!(
                        pending.hit_test(active.rect.x + 2.0, active.rect.y + 2.0),
                        Some(&confirm)
                    );
                    assert_eq!(
                        pending
                            .hits
                            .iter()
                            .filter(|hit| matches!(hit.action, UiAction::ConfirmMoveApp(_)))
                            .count(),
                        1
                    );
                    assert!(pending.keyboard_target(&confirm).is_none());
                    assert_eq!(state.pending_move_idx, Some(1));
                    assert_eq!(state.apps[1].name, raw);
                    assert_eq!(state.apps[1].id, raw_id);
                    assert_eq!(state.apps[1].install_path, raw_path);
                    assert_eq!(state.appmove_target_drive, "G");
                    assert_eq!(state.apps[0].name, "Other");
                }
            }
        }
    }

    #[test]
    fn native_appmove_selected_volume_header_and_policy_fit() {
        use crate::state::{archive_test_drive, AppSubTab};

        const GIB: u64 = 1024 * 1024 * 1024;
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("native AppMove typography");
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::AppMove;
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for width in [640.0, 820.0, 1060.0] {
                for subtab in [
                    AppSubTab::Move,
                    AppSubTab::PersonalFolders,
                    AppSubTab::UnusedAndManage,
                ] {
                    state.app_subtab = subtab;
                    let caption = if subtab == AppSubTab::UnusedAndManage {
                        "وجهة نقل البرامج والمجلدات"
                    } else {
                        "١. اختار وجهة النقل"
                    };
                    for (recorded, selected, include_g, known) in [
                        ("H", "G", true, true),
                        ("H", "H", true, true),
                        ("h", "H", true, true),
                        ("h", "H", false, true),
                        ("h", "H", true, false),
                        ("H", "Z", true, true),
                    ] {
                        state.drives = vec![archive_test_drive(recorded)];
                        state.drives[0].total_bytes = if known { 60 * GIB } else { 0 };
                        state.drives[0].free_bytes = 7 * GIB;
                        if include_g {
                            let mut drive = archive_test_drive("G");
                            drive.total_bytes = 60 * GIB;
                            drive.free_bytes = 30 * GIB;
                            state.drives.push(drive);
                        }
                        state.appmove_target_drive = selected.into();
                        let scene = build_scene(&state, width, 720.0, None, None);
                        let (heading, heading_key) = scene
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
                                } if text == caption => Some((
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
                            .expect("actual AppMove target heading");
                        assert_ordered_text_fits(
                            &scene,
                            "AppMove target heading",
                            &[(caption, true)],
                            false,
                        );
                        let x = heading.x - 16.0;
                        let y = heading.y - 8.0;
                        let w = heading.w + 32.0;
                        let gate_w = (w - 146.0).min(220.0);
                        let gate_x = x + w - 16.0 - gate_w;
                        let policy_letter_rect = Rect::new(gate_x, y + 36.0, 34.0, 19.0);
                        let marker_rect = Rect::new(x + 16.0, y + 6.0, 26.0, 16.0);
                        let label_rect = Rect::new(x + 46.0, y + 6.0, 82.0, 16.0);
                        let check_exact = |rect: Rect, expected: &str, expected_rtl: bool| {
                            let cmd = scene
                                .cmds
                                .iter()
                                .find(|cmd| {
                                    matches!(
                                        cmd,
                                        DrawCmd::Text { text, rect: actual, .. }
                                            if text == expected && *actual == rect
                                    )
                                })
                                .expect("distinct actual target-card run");
                            let mut one = scene.clone();
                            one.cmds = vec![cmd.clone()];
                            let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                                unreachable!("only text");
                            };
                            const EDGE_EPS: f32 = 0.001;
                            let vp = scene.content_viewport;
                            assert!(
                                rect.x >= vp.x - EDGE_EPS
                                    && rect.y >= vp.y - EDGE_EPS
                                    && rect.right() <= vp.right() + EDGE_EPS
                                    && rect.bottom() <= vp.bottom() + EDGE_EPS
                            );
                            rect.x = 0.0;
                            rect.y = 0.0;
                            one.content_viewport = *rect;
                            assert_ordered_text_fits(
                                &one,
                                "AppMove exact target-card text",
                                &[(expected, expected_rtl)],
                                false,
                            );
                        };
                        // Do not accidentally measure the G selector instead of the
                        // policy or the selected volume's separate recorded letter.
                        check_exact(policy_letter_rect, "G:", false);
                        let selected_record = state
                            .drives
                            .iter()
                            .find(|d| d.letter.eq_ignore_ascii_case(selected));
                        if let Some(d) = selected_record {
                            check_exact(marker_rect, &format!("{}:", d.letter), false);
                            check_exact(label_rect, "فراغ القرص", true);
                            assert!(marker_rect.intersect(label_rect).is_none());
                            assert!(label_rect.right() < policy_letter_rect.x);
                            if d.total_bytes == 0 {
                                check_exact(
                                    Rect::new(x + 16.0, y + 36.0, 102.0, 19.0),
                                    "المساحة مش معروفة",
                                    true,
                                );
                            } else {
                                let value = if selected == "G" {
                                    "30.00 GB"
                                } else {
                                    "7.00 GB"
                                };
                                check_exact(
                                    Rect::new(x + 16.0, y + 23.0, 102.0, 19.0),
                                    value,
                                    false,
                                );
                                check_exact(
                                    Rect::new(x + 16.0, y + 43.0, 112.0, 16.0),
                                    "المتاح لك غير مقاس",
                                    true,
                                );
                            }
                            // The old full-width heading rectangle overlaps the left
                            // band, so check actual measured heading ink as well as fit.
                            let format =
                                d2d.text_format(heading_key).expect("target heading format");
                            unsafe {
                                let text = to_utf16(caption);
                                let layout = d2d
                                    .dwrite_factory
                                    .CreateTextLayout(&text, &format, heading.w, heading.h)
                                    .expect("target heading actual layout");
                                let mut metrics = DWRITE_TEXT_METRICS::default();
                                layout.GetMetrics(&mut metrics).expect("heading metrics");
                                let ink = layout.GetOverhangMetrics().expect("heading ink");
                                assert!(
                                    heading.x + metrics.left >= label_rect.right()
                                        && heading.x - ink.left >= label_rect.right(),
                                    "AppMove heading ink overlaps the left band: {caption} {metrics:?} {ink:?}"
                                );
                            }
                        } else {
                            assert!(!scene.cmds.iter().any(|cmd| matches!(
                                cmd, DrawCmd::Text { rect, .. }
                                    if *rect == marker_rect || *rect == label_rect
                            )));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn native_smart_review_origin_captions_fit_existing_geometry() {
        use fadda_core::{
            DriveInventoryReport, FileCandidateCoverage, SmartFileCategory, SmartFinding,
            SmartReviewOrigin,
        };
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;
        const EPS: f32 = 0.75;
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("headless DirectWrite resources");

        fn accepted(origin: SmartReviewOrigin, theme: ThemeMode) -> AppState {
            let mut state = AppState::demo_preview("synthetic".into(), false);
            state.tab = ActiveTab::Cleaner;
            state.cleaner_subtab = CleanerSubTab::Smart;
            state.cleaner_drive = "G".into();
            state.drives.retain(|drive| drive.letter == "G");
            state.theme = theme;
            let category = if matches!(
                &origin,
                SmartReviewOrigin::AnalyzedObservation | SmartReviewOrigin::IndexedFileMetadata
            ) {
                SmartFileCategory::ObservationOnly
            } else {
                SmartFileCategory::TempOrCache
            };
            let finding = SmartFinding {
                id: "origin-fixture".into(),
                path: PathBuf::from("synthetic-origin-path"),
                name: "origin-fixture-name".into(),
                size_bytes: 1024 * 1024,
                file_count: 2,
                age_days: 0,
                category,
                reason_ar: "سبب مسجّل للمراجعة".into(),
                review_origin: origin,
                is_dir: true,
                selected: false,
            };
            let eligible = finding.offers_manual_quarantine();
            let scan_id = state.begin_clean_scan();
            state.apply_event(WorkerEvent::Analyzed {
                drive: "G".into(),
                scan_id,
                summary: crate::UiSummary::from_items(&[], 1, false, None, None, None),
                items: vec![],
                inventory: Some(DriveInventoryReport {
                    drive_letter: "G".into(),
                    file_candidate_coverage: FileCandidateCoverage::RecordedBounded { retained: 1 },
                    smart_findings: vec![finding],
                    ..Default::default()
                }),
                has_quarantine: false,
            });
            assert_eq!(state.completed_clean_scan, Some(scan_id));
            if eligible {
                state.selected_smart_ids.insert("origin-fixture".into());
            }
            state
        }

        fn draw_index(scene: &Scene, expected: &str) -> usize {
            let mut matches = scene.cmds.iter().enumerate().filter_map(|(i, cmd)| {
                matches!(cmd, DrawCmd::Text { text, .. } if text == expected).then_some(i)
            });
            let idx = matches
                .next()
                .unwrap_or_else(|| panic!("missing caption {expected}"));
            assert!(matches.next().is_none(), "duplicate caption {expected}");
            idx
        }

        fn text_rect(draw: &DrawCmd) -> Rect {
            let DrawCmd::Text { rect, .. } = draw else {
                panic!("expected text run");
            };
            *rect
        }

        fn check_fit(d2d: &mut D2dResources, draw: &DrawCmd) {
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
            } = draw
            else {
                panic!("expected caption text run");
            };
            assert_eq!((*size, rect.w, rect.h), (10.5, 114.0, 16.0));
            assert!(*rtl && !*wrap);
            let format = d2d
                .text_format(TextFormatKey {
                    size_tenths: (*size * 10.0).round() as u32,
                    weight: *weight,
                    rtl: *rtl,
                    align: *align,
                    valign: *valign,
                    wrap: *wrap,
                })
                .expect("production caption font");
            let utf16 = to_utf16(text);
            unsafe {
                let layout = d2d
                    .dwrite_factory
                    .CreateTextLayout(&utf16, &format, rect.w, rect.h)
                    .expect("production caption layout");
                let mut m = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut m).expect("caption metrics");
                let mut lines = [DWRITE_LINE_METRICS::default()];
                let mut count = 0;
                layout.GetLineMetrics(Some(&mut lines), &mut count).unwrap();
                assert_eq!(count, 1, "{text}");
                assert_eq!(m.lineCount, 1, "{text}");
                assert_eq!(lines[0].length as usize, utf16.len(), "{text}");
                assert!(!lines[0].isTrimmed.as_bool(), "{text}");
                let ink = layout.GetOverhangMetrics().expect("caption ink");
                assert!(
                    m.top >= -EPS
                        && m.top + m.height <= rect.h + EPS
                        && m.left >= -EPS
                        && m.left + m.width <= rect.w + EPS
                        && [ink.left, ink.top, ink.right, ink.bottom]
                            .iter()
                            .all(|edge| *edge <= EPS),
                    "origin caption {text} overflows {rect:?}: {m:?}, {ink:?}"
                );
            }
        }

        fn hit_geometry(scene: &Scene) -> Vec<(UiAction, Rect)> {
            scene
                .hits
                .iter()
                .map(|h| (h.action.clone(), h.rect))
                .collect()
        }

        fn keyboard_geometry(scene: &Scene) -> Vec<(UiAction, Rect)> {
            let mut result = Vec::new();
            let mut current = None;
            for _ in 0..64 {
                let Some(next) = scene.next_keyboard_target(current.as_ref(), false) else {
                    break;
                };
                if result.iter().any(|(action, _)| action == &next.action) {
                    break;
                }
                current = Some(next.action.clone());
                result.push((next.action.clone(), next.rect));
            }
            result
        }

        let rule_cases = [
            ("cargo_cache", "قاعدة Cargo", "ناقص: نسخة محلية"),
            ("pip_cache", "قاعدة pip", "ناقص: نسخة محلية"),
            ("firefox_cache2", "قاعدة Firefox", "ناقص: مصدر المحتوى"),
            ("chromium_cache_data", "قاعدة HTTP", "ناقص: مصدر المحتوى"),
            ("cloud_app_cachestorage", "قاعدة تخزين ويب", "ناقص: الاحتفاظ"),
            ("win_rdp_bitmap_cache", "قاعدة RDP", "ناقص: الاحتفاظ"),
            (
                "chromium_component_crx_cache",
                "قاعدة CRX",
                "ناقص: حالة التحديث",
            ),
            ("chromium_grshadercache", "قاعدة رسم", "ناقص: مدخلات البناء"),
            ("chromium_gpucache", "قاعدة GPU", "ناقص: مدخلات البناء"),
            ("electron_cacheddata", "قاعدة IDE", "ناقص: مصدر متوافق"),
            ("win_temp", "قاعدة مؤقت", "ناقص: الاستخدام"),
            ("user_temp", "قاعدة مؤقت", "ناقص: الاستخدام"),
            ("sys_review_windows_old", "تقرير نظام", "خيار الرجوع؟"),
            ("sys_review_recycle_bin", "تقرير نظام", "احتياج الاسترجاع؟"),
            ("sys_review_hiberfil", "تقرير نظام", "الحجم للعرض"),
            ("sys_review_pagefile", "تقرير نظام", "الحجم للعرض"),
            ("sys_review_restore_points", "تقرير نظام", "الحجم للعرض"),
            ("sys_review_winsxs", "تقرير نظام", "مراجعة النظام"),
            ("sys_review_patchcache", "تقرير نظام", "مراجعة النظام"),
            ("sys_review_prefetch", "تقرير نظام", "الأثر غير مقاس"),
            ("unknown_review", "قاعدة مسجّلة", "لا إثبات مستقل"),
            ("cargo_cache ", "قاعدة مسجّلة", "لا إثبات مستقل"),
        ];
        let mut cases: Vec<_> = rule_cases
            .into_iter()
            .map(|(id, basis, missing)| {
                (
                    SmartReviewOrigin::RecordedReviewRule { rule_id: id.into() },
                    basis,
                    missing,
                )
            })
            .collect();
        cases.extend([
            (
                SmartReviewOrigin::AnalyzedObservation,
                "ملاحظة تحليل",
                "لا إثبات مستقل",
            ),
            (
                SmartReviewOrigin::IndexedFileMetadata,
                "فهرس فقط",
                "الحجم مش دليل",
            ),
            (
                SmartReviewOrigin::Unavailable,
                "دليل غير متاح",
                "لا إثبات مستقل",
            ),
        ]);

        let mut measured = 0;
        for (width, height) in [
            (640.0, 460.0),
            (787.0, 460.0),
            (788.0, 460.0),
            (820.0, 560.0),
            (1060.0, 620.0),
        ] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                for (origin, basis, missing) in &cases {
                    let mut state = accepted(origin.clone(), theme);
                    let initial = build_scene(&state, width, height, None, None);
                    state.set_current_scroll(initial.max_scroll);
                    let scene = build_scene(&state, width, height, None, None);
                    let basis_idx = draw_index(&scene, basis);
                    let missing_idx = draw_index(&scene, missing);
                    let basis_rect = text_rect(&scene.cmds[basis_idx]);
                    let missing_rect = text_rect(&scene.cmds[missing_idx]);
                    let name_rect =
                        text_rect(&scene.cmds[draw_index(&scene, "origin-fixture-name")]);
                    let key = scene
                        .smart_evidence_edge(false)
                        .expect("current evidence row");
                    let row = scene.smart_evidence_rect(key).unwrap();
                    let compact = width < 788.0;
                    assert_eq!(row.h, if compact { 124.0 } else { 62.0 });
                    let row_x = row.x;
                    let row_y = row.y;
                    let badge_rect = Rect::new(row_x + 104.0, row_y + 19.0, 118.0, 24.0);
                    let checkbox = Rect::new(row.right() - 34.0, row_y + 21.0, 20.0, 20.0);
                    let reason_rect =
                        text_rect(&scene.cmds[draw_index(&scene, "سبب مسجّل للمراجعة")]);
                    if compact {
                        assert_eq!(
                            name_rect,
                            Rect::new(row_x + 14.0, row_y + 64.0, row.w - 28.0, 22.0)
                        );
                        assert_eq!(
                            reason_rect,
                            Rect::new(row_x + 14.0, row_y + 90.0, row.w - 28.0, 30.0)
                        );
                    } else {
                        let name_width = (checkbox.x - 10.0 - (row_x + 230.0)).max(100.0);
                        assert_eq!(
                            name_rect,
                            Rect::new(row_x + 230.0, row_y + 8.0, name_width, 22.0)
                        );
                        assert_eq!(
                            reason_rect,
                            Rect::new(row_x + 230.0, row_y + 32.0, name_width, 20.0)
                        );
                    }
                    for rect in [name_rect, reason_rect] {
                        assert_eq!(row.intersect(rect), Some(rect));
                        assert!(rect.intersect(checkbox).is_none());
                        assert!(rect.intersect(badge_rect).is_none());
                    }
                    assert!(name_rect.intersect(reason_rect).is_none());
                    assert_eq!(
                        basis_rect,
                        Rect::new(row_x + 106.0, row_y + 2.0, 114.0, 16.0)
                    );
                    assert_eq!(
                        missing_rect,
                        Rect::new(row_x + 106.0, row_y + 44.0, 114.0, 16.0)
                    );
                    for rect in [basis_rect, missing_rect] {
                        assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
                        assert!(rect.intersect(badge_rect).is_none());
                        assert!(rect.intersect(name_rect).is_none());
                        assert!(rect.intersect(reason_rect).is_none());
                    }
                    check_fit(&mut d2d, &scene.cmds[basis_idx]);
                    check_fit(&mut d2d, &scene.cmds[missing_idx]);
                    measured += 2;

                    // Retire only the accepted evidence scope in the cloned
                    // fixture. The original scene is otherwise unchanged.
                    let mut prior = state.clone();
                    prior.completed_clean_scan = None;
                    let old = build_scene(&prior, width, height, None, None);
                    let without_captions: Vec<_> = scene
                        .cmds
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| *i != basis_idx && *i != missing_idx)
                        .map(|(_, cmd)| cmd.clone())
                        .collect();
                    assert_eq!(without_captions, old.cmds);
                    assert_eq!(hit_geometry(&scene), hit_geometry(&old));
                    assert_eq!(keyboard_geometry(&scene), keyboard_geometry(&old));
                    assert_eq!(scene.content_height, old.content_height);
                    assert_eq!(scene.max_scroll, old.max_scroll);
                    assert_eq!(scene.scroll_offset, old.scroll_offset);
                    assert_eq!(state.selected_smart_ids, prior.selected_smart_ids);
                }
            }
        }
        let current = accepted(
            SmartReviewOrigin::RecordedReviewRule {
                rule_id: "cargo_cache".into(),
            },
            ThemeMode::Light,
        );
        for invalid in 0..4 {
            let mut stale = current.clone();
            match invalid {
                0 => stale.cleaner_busy = true,
                1 => stale.clean_scan_id = stale.clean_scan_id.wrapping_add(1),
                2 => stale.inventory.as_mut().unwrap().drive_letter = "C".into(),
                _ => stale.drives.clear(),
            }
            let scene = build_scene(&stale, 820.0, 560.0, None, None);
            for cmd in &scene.cmds {
                assert!(
                    !matches!(cmd, DrawCmd::Text { text, .. } if text == "قاعدة Cargo" || text == "ناقص: نسخة محلية")
                );
            }
        }
        assert_eq!(measured, cases.len() * 5 * 2 * 2);
        println!("SMART_ORIGIN_CAPTIONS measured={measured} cases={} viewports=5 themes=2 identical_geometry_and_other_draws=true stale_scope_withheld=true no_new_action=true no_real_io_or_worker=true", cases.len());
    }

    #[test]
    fn native_cleaner_hero_wraps_undo_and_preserves_existing_hits() {
        use fadda_core::{AnalyzedItem, VerdictTier};

        const EDGE_EPS: f32 = 0.001;
        let scan = UiAction::RunAnalyze;
        let review = UiAction::RequestConfirmClean;
        let undo = UiAction::RunUndo;
        for width in [640.0, 821.0, 822.0, 1060.0] {
            let wrapped = width < 822.0;
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let mut state = AppState::new("synthetic".into(), false, false, false);
                state.tab = ActiveTab::Cleaner;
                state.cleaner_subtab = CleanerSubTab::Safe;
                state.cleaner_drive = "G".into();
                state.drives = ["C", "D", "E", "G", "H", "I"]
                    .into_iter()
                    .map(crate::state::archive_test_drive)
                    .collect();
                state.drives_loaded = true;
                state.drives_busy = false;
                state.theme = theme;
                state.can_undo = true;
                state.analyzed_items = (0..149)
                    .map(|index| AnalyzedItem {
                        path: PathBuf::from(format!("synthetic-review-{index}")),
                        size_bytes: 8192,
                        file_count: 1,
                        tier: VerdictTier::Safe,
                        rule_id: None,
                        owner_app: None,
                        reason_ar: "synthetic review".into(),
                        reason_en: "synthetic review".into(),
                        ai: None,
                        netref: Default::default(),
                        selected: false,
                    })
                    .collect();
                let paths: Vec<_> = state
                    .analyzed_items
                    .iter()
                    .map(|item| item.path.clone())
                    .collect();
                state.selected_safe_paths.extend(paths);
                state.completed_clean_scan = Some(1);
                state.summary = Some(crate::UiSummary::from_items(
                    &state.analyzed_items,
                    11,
                    true,
                    None,
                    None,
                    None,
                ));
                let selected = state.selected_safe_paths.clone();
                let initial = build_scene(&state, width, 460.0, None, None);
                assert!(initial.keyboard_target(&scan).is_some());
                assert!(initial.keyboard_target(&undo).is_none());
                state.set_current_scroll(initial.reveal_keyboard_target(&review).unwrap());
                let focused = build_scene(&state, width, 460.0, None, None);
                let target = focused.keyboard_target(&review).unwrap().rect;
                assert_eq!(focused.content_viewport.intersect(target), Some(target));
                // Inspect the existing scene gate: do not dispatch its action.
                assert_eq!(
                    focused.keyboard_activation(&review, false),
                    Some(review.clone())
                );
                assert_eq!(focused.keyboard_activation(&review, true), None);
                assert!(focused.keyboard_target(&undo).is_none());

                // An existing pointer-only Undo can be brought into view by
                // normal pane scroll; this does not add a keyboard command.
                let undo_label = initial
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::Text { text, rect, .. } if text == "استرجاع آخر تنظيف" => {
                            Some(*rect)
                        }
                        _ => None,
                    })
                    .expect("actual Undo label");
                state.set_current_scroll(
                    (undo_label.bottom() + 8.0 - initial.content_viewport.bottom())
                        .clamp(0.0, initial.max_scroll),
                );
                let scene = build_scene(&state, width, 460.0, None, None);
                let hit = |action: &UiAction| {
                    scene
                        .hits
                        .iter()
                        .find(|hit| hit.action == *action)
                        .expect("visible existing hero action")
                        .rect
                };
                let scan_rect = hit(&scan);
                let review_rect = hit(&review);
                let undo_rect = hit(&undo);
                if wrapped {
                    assert_eq!(undo_rect.y, scan_rect.y + 48.0);
                    assert_eq!(undo_rect.right(), scan_rect.right());
                } else {
                    assert_eq!(undo_rect.y, scan_rect.y);
                    assert_eq!(undo_rect.right() + 10.0, review_rect.x);
                }
                assert_eq!(review_rect.right() + 10.0, scan_rect.x);
                assert!(review_rect.intersect(undo_rect).is_none());
                let vp = scene.content_viewport;
                for (action, rect) in [
                    (&scan, scan_rect),
                    (&review, review_rect),
                    (&undo, undo_rect),
                ] {
                    assert_eq!(vp.intersect(rect), Some(rect));
                    assert_eq!(
                        scene.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
                        Some(action)
                    );
                }
                let hero_top = scan_rect.y - 94.0;
                for (expected, rtl) in [
                    ("قرص الفحص:", true),
                    ("G:", false),
                    ("إعادة الفحص", true),
                    ("مراجعة المختار (149)", true),
                    ("استرجاع آخر تنظيف", true),
                ] {
                    let draw = scene
                        .cmds
                        .iter()
                        .find(|cmd| {
                            matches!(
                                cmd, DrawCmd::Text { text, rect, rtl: direction, wrap: false, .. }
                                    if text == expected && *direction == rtl
                                        && rect.y >= hero_top && rect.bottom() <= undo_rect.bottom()
                            )
                        })
                        .expect("visible hero text");
                    let mut one = scene.clone();
                    one.cmds = vec![draw.clone()];
                    let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                        unreachable!("matched hero text");
                    };
                    assert!(
                        rect.x >= vp.x - EDGE_EPS
                            && rect.y >= vp.y - EDGE_EPS
                            && rect.right() <= vp.right() + EDGE_EPS
                            && rect.bottom() <= vp.bottom() + EDGE_EPS
                    );
                    if expected == "مراجعة المختار (149)" {
                        assert_eq!(rect.w, review_rect.w - 16.0);
                    }
                    rect.x = 0.0;
                    rect.y = 0.0;
                    one.content_viewport = *rect;
                    assert_ordered_text_fits(
                        &one,
                        "Cleaner hero actions",
                        &[(expected, rtl)],
                        false,
                    );
                }
                assert!(scene.keyboard_target(&undo).is_none());
                assert_eq!(state.selected_safe_paths, selected);
                assert!(state.can_undo);
            }
        }
    }

    fn assert_cleanup_copy_run_fits(scene: &Scene, expected: &str, wrap: bool) {
        let draw = scene
            .cmds
            .iter()
            .find(|cmd| {
                matches!(
                    cmd, DrawCmd::Text { text, rtl: true, wrap: actual, .. }
                        if text == expected && *actual == wrap
                )
            })
            .expect("actual production cleanup copy");
        let mut one = scene.clone();
        one.cmds = vec![draw.clone()];
        let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
            unreachable!("matched cleanup text");
        };
        rect.x = 0.0;
        rect.y = 0.0;
        one.content_viewport = *rect;
        assert_ordered_text_fits(&one, "cleanup copy", &[(expected, true)], wrap);
    }

    #[test]
    fn native_cleanup_rule_candidate_copy_fits_existing_geometry() {
        use fadda_core::{AnalyzedItem, VerdictTier};

        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Safe;
        state.cleaner_drive = "G".into();
        state.drives = vec![crate::state::archive_test_drive("G")];
        state.drives_loaded = true;
        state.drives_busy = false;
        state.completed_clean_scan = Some(1);
        let action = UiAction::SetCleanerSubTab(CleanerSubTab::Safe);
        for count in [0usize, 9, 10, 9999, 10000] {
            state.analyzed_items = (0..count)
                .map(|index| AnalyzedItem {
                    path: PathBuf::from(format!("synthetic-candidate-{index}")),
                    size_bytes: 8192,
                    file_count: 1,
                    tier: VerdictTier::Safe,
                    rule_id: None,
                    owner_app: None,
                    reason_ar: "synthetic review".into(),
                    reason_en: "synthetic review".into(),
                    ai: None,
                    netref: Default::default(),
                    selected: false,
                })
                .collect();
            state.summary = Some(crate::UiSummary::from_items(
                &state.analyzed_items,
                11,
                true,
                None,
                None,
                None,
            ));
            let hero = if count == 0 {
                "ما ظهرش مرشحات للحجر في النتائج دي.".to_owned()
            } else {
                format!(
                    "{count} مرشح للحجر • الحجم المنطقي: {}",
                    crate::state::format_bytes_human(count as u64 * 8192)
                )
            };
            let list = format!("مرشحات القواعد ({count})");
            let tab = format!("مرشحات الحجر ({count})");
            for width in [640.0, 819.0, 820.0, 1060.0] {
                for theme in [ThemeMode::Light, ThemeMode::Dark] {
                    state.theme = theme;
                    state.set_current_scroll(0.0);
                    let initial = build_scene(&state, width, 460.0, None, None);
                    assert_cleanup_copy_run_fits(&initial, &hero, false);
                    assert_cleanup_copy_run_fits(&initial, &list, false);
                    state.set_current_scroll(initial.reveal_keyboard_target(&action).unwrap());
                    let visible = build_scene(&state, width, 460.0, None, None);
                    assert_cleanup_copy_run_fits(&visible, &tab, false);
                    let target = visible.keyboard_target(&action).unwrap().rect;
                    assert_eq!(visible.content_viewport.intersect(target), Some(target));
                    assert_eq!(
                        visible.hit_test(target.x + target.w / 2.0, target.y + target.h / 2.0),
                        Some(&action)
                    );
                    assert_eq!(target.h, 34.0);
                    assert!(state.selected_safe_paths.is_empty());
                }
            }
        }
        state.cleaner_busy = true;
        for width in [640.0, 1060.0] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                state.theme = theme;
                state.set_current_scroll(0.0);
                let scene = build_scene(&state, width, 460.0, None, None);
                assert_cleanup_copy_run_fits(&scene, "جارٍ فحص القرص G:", false);
                assert_cleanup_copy_run_fits(
                    &scene,
                    "فحص قواعد الترشيح وفهرسة الملفات في الخلفية",
                    false,
                );
            }
        }
    }

    #[test]
    fn native_cleanup_retention_policy_copy_fits_all_configured_days() {
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Settings;
        for width in [640.0, 887.0, 888.0, 967.0, 968.0, 1060.0] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                state.theme = theme;
                for days in [7u32, 14, 30, 60] {
                    state.quarantine_days = days;
                    state.set_current_scroll(0.0);
                    let scene = build_scene(&state, width, 460.0, None, None);
                    let value =
                        format!("مدة الاحتفاظ المحددة: {days} يوم خارج C: • الاسترجاع مش مضمون");
                    assert_cleanup_copy_run_fits(&scene, &value, width < 968.0);
                    assert_cleanup_copy_run_fits(
                        &scene,
                        "مدة الاحتفاظ المحددة للحجر",
                        width < 888.0,
                    );
                    assert_eq!(state.quarantine_days, days);
                }
            }
        }
    }

    #[test]
    fn native_cleaner_initial_configured_retention_label_fits() {
        const EDGE_EPS: f32 = 0.001;

        for (width, height) in [(640.0, 460.0), (1060.0, 620.0)] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let mut state = AppState::new("synthetic".into(), false, false, false);
                state.tab = ActiveTab::Cleaner;
                state.theme = theme;
                state.cleaner_drive = "G".into();
                state.drives = vec![crate::state::archive_test_drive("G")];
                state.drives_loaded = true;
                state.drives_busy = false;
                for days in [7u32, 14, 30, 60] {
                    state.quarantine_days = days;
                    state.set_current_scroll(0.0);
                    let expected = format!("مدة الاحتفاظ المحددة للحجر: {days} يوم");
                    let initial = build_scene(&state, width, height, None, None);
                    let rect = initial
                        .cmds
                        .iter()
                        .find_map(|cmd| match cmd {
                            DrawCmd::Text { text, rect, .. } if text == &expected => Some(*rect),
                            _ => None,
                        })
                        .expect("actual configured Cleaner retention");
                    state.set_current_scroll(
                        (rect.bottom() + 8.0 - initial.content_viewport.bottom())
                            .clamp(0.0, initial.max_scroll),
                    );
                    let scene = build_scene(&state, width, height, None, None);
                    assert!(!scene.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::Text { text, .. }
                            if text.contains("إمكانية الاسترجاع لمدة")
                    )));
                    let draw = scene
                        .cmds
                        .iter()
                        .find(|cmd| {
                            matches!(
                                cmd, DrawCmd::Text { text, rtl: true, wrap: false, .. }
                                    if text == &expected
                            )
                        })
                        .expect("visible configured retention");
                    let mut one = scene.clone();
                    one.cmds = vec![draw.clone()];
                    let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                        unreachable!("matched Cleaner retention text");
                    };
                    let vp = scene.content_viewport;
                    assert!(
                        rect.x >= vp.x - EDGE_EPS
                            && rect.y >= vp.y - EDGE_EPS
                            && rect.right() <= vp.right() + EDGE_EPS
                            && rect.bottom() <= vp.bottom() + EDGE_EPS
                    );
                    assert_eq!(rect.h, 22.0);
                    rect.x = 0.0;
                    rect.y = 0.0;
                    one.content_viewport = *rect;
                    assert_ordered_text_fits(
                        &one,
                        "initial configured retention",
                        &[(expected.as_str(), true)],
                        false,
                    );
                    assert!(scene.keyboard_target(&UiAction::RunAnalyze).is_some());
                    assert_eq!(state.quarantine_days, days);
                    assert!(state.summary.is_none());
                }
            }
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
    fn compact_cleaner_tree_escaped_name_and_separate_count_fit() {
        use fadda_core::{DriveInventoryReport, FileCandidateCoverage, TreeNodeSummary};

        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_drive = "G".into();
        state.cleaner_subtab = CleanerSubTab::Tree;
        state.drives.retain(|drive| drive.letter == "G");
        state.inventory = Some(DriveInventoryReport {
            drive_letter: "G".into(),
            file_candidate_coverage: FileCandidateCoverage::RecordedBounded { retained: 1 },
            total_files: 2,
            total_dirs: 1,
            total_bytes: 8192,
            ..Default::default()
        });
        state.tree_nodes = [("ع\u{061c}b", true), ("a\u{200e}ب", false)]
            .into_iter()
            .enumerate()
            .map(|(index, (name, is_dir))| TreeNodeSummary {
                frn: index as u64 + 10,
                parent_frn: 5,
                name: name.into(),
                full_path: PathBuf::from(format!("fixture-{name}")),
                size_bytes: 4096,
                pct_of_drive: None,
                file_count: 3,
                is_dir,
                mtime_secs: 0,
            })
            .collect();
        state.tree_tracked_count = Some(2);
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for nested in [false, true] {
                state.tree_stack = vec![(5, "أ\u{200f}ب".into())];
                let location = if nested {
                    state.tree_stack.push((6, "x\u{202e}y".into()));
                    r"x\u{202e}y"
                } else {
                    r"G:\أ\u{200f}ب\"
                };
                for (expected, expected_rtl) in [
                    (location, false),
                    (r"ع\u{61c}b", false),
                    (r"a\u{200e}ب", false),
                    ("(3 ملف)", true),
                ] {
                    state.set_current_scroll(0.0);
                    let initial = build_scene(&state, 640.0, 460.0, None, None);
                    let rect = initial
                        .cmds
                        .iter()
                        .find_map(|cmd| match cmd {
                            DrawCmd::Text {
                                text, rect, rtl, ..
                            } if text == expected && *rtl == expected_rtl => Some(*rect),
                            _ => None,
                        })
                        .expect("actual compact Tree run");
                    state.set_current_scroll(
                        (rect.bottom() + 8.0 - initial.content_viewport.bottom())
                            .clamp(0.0, initial.max_scroll),
                    );
                    let scene = build_scene(&state, 640.0, 460.0, None, None);
                    let draw = scene
                        .cmds
                        .iter()
                        .find(|cmd| {
                            matches!(
                                cmd,
                                DrawCmd::Text { text, rtl, wrap: false, .. }
                                    if text == expected && *rtl == expected_rtl
                            )
                        })
                        .expect("revealed compact Tree run");
                    let mut one = scene.clone();
                    one.cmds = vec![draw.clone()];
                    let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                        unreachable!("matched Tree text");
                    };
                    let vp = scene.content_viewport;
                    const EDGE_EPS: f32 = 0.001;
                    assert!(
                        rect.x >= vp.x - EDGE_EPS
                            && rect.y >= vp.y - EDGE_EPS
                            && rect.right() <= vp.right() + EDGE_EPS
                            && rect.bottom() <= vp.bottom() + EDGE_EPS
                    );
                    if expected == "(3 ملف)" {
                        assert_eq!(rect.h, 14.0);
                    }
                    // Exact dimensions and format, origin-relative metrics.
                    rect.x = 0.0;
                    rect.y = 0.0;
                    one.content_viewport = *rect;
                    assert_ordered_text_fits(
                        &one,
                        "compact escaped Tree",
                        &[(expected, expected_rtl)],
                        false,
                    );
                }
            }
        }
    }

    #[test]
    fn native_settings_storage_snapshot_card_fits_at_scroll_end_without_hits() {
        const TITLE: &str = "المساحة الحرة للقرص المذكور في مسار التخزين";
        const WHOLE_DRIVE: &str = "من آخر قائمة للأقراص • مساحة القرص كله، مش حجم الحجر.";
        const SAME_DRIVE: &str = "الحجر على نفس القرص ممكن ما يفضّيش مساحة.";
        const EDGE_EPS: f32 = 0.001;
        for width in [640.0, 820.0, 968.0, 1060.0] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                for case in 0..4 {
                    let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
                    state.tab = ActiveTab::Settings;
                    state.theme = theme;
                    state.drives_loaded = true;
                    state.drives_busy = case == 3;
                    let mut drive = crate::state::archive_test_drive("G");
                    drive.total_bytes = match case {
                        0 => 4096,
                        1 => u64::MAX,
                        2 => 0,
                        _ => 4096,
                    };
                    drive.free_bytes = if case == 1 { u64::MAX } else { 0 };
                    state.drives = vec![drive];
                    let (value, rtl) = match case {
                        0 => ("G: • 0 B", false),
                        1 => ("G: • 17179869184.00 GB", false),
                        2 => ("المساحة غير متاحة", true),
                        _ => ("قائمة الأقراص قيد التحديث", true),
                    };

                    let initial = build_scene(&state, width, 460.0, None, None);
                    assert!(initial.max_scroll > 0.0);
                    state.set_current_scroll(initial.max_scroll);
                    let scene = build_scene(&state, width, 460.0, None, None);
                    let vp = scene.content_viewport;
                    let heading = scene
                        .cmds
                        .iter()
                        .find_map(|cmd| match cmd {
                            DrawCmd::Text { text, rect, .. } if text == TITLE => Some(*rect),
                            _ => None,
                        })
                        .expect("visible storage snapshot title");
                    let card =
                        Rect::new(heading.x - 18.0, heading.y - 6.0, heading.w + 36.0, 160.0);
                    assert!(card.x >= vp.x - EDGE_EPS && card.y >= vp.y - EDGE_EPS);
                    assert!(card.right() <= vp.right() + EDGE_EPS);
                    assert!(card.bottom() <= vp.bottom() + EDGE_EPS);
                    assert!(scene
                        .hits
                        .iter()
                        .all(|hit| card.intersect(hit.rect).is_none()));
                    assert_eq!(
                        scene.hit_test(card.x + card.w / 2.0, card.y + card.h / 2.0),
                        None
                    );

                    for (expected, rtl, wrap) in [
                        (TITLE, true, true),
                        (value, rtl, false),
                        (WHOLE_DRIVE, true, true),
                        (SAME_DRIVE, true, true),
                    ] {
                        let draw = scene
                            .cmds
                            .iter()
                            .find(|cmd| matches!(
                                cmd, DrawCmd::Text { text, rect, rtl: direction, wrap: actual, .. }
                                    if text == expected && *direction == rtl && *actual == wrap
                                        && card.intersect(*rect) == Some(*rect)
                            ))
                            .expect("visible storage snapshot text");
                        let mut one = scene.clone();
                        one.cmds = vec![draw.clone()];
                        let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                            unreachable!("matched storage snapshot text");
                        };
                        rect.x = 0.0;
                        rect.y = 0.0;
                        one.content_viewport = *rect;
                        assert_ordered_text_fits(
                            &one,
                            "storage snapshot",
                            &[(expected, rtl)],
                            wrap,
                        );
                    }
                }
            }
        }
        println!("STORAGE_SNAPSHOT_NATIVE_FIT scenes=32 scroll_end=true no_hits=true");
    }

    #[test]
    fn native_compact_settings_status_values_and_elevation_label_fit() {
        const ROOT: &str = r"G:\Fixture\مجلد فضّي🙂";
        const LABELS: [&str; 4] = [
            "مجلد تخزين فضّي (خارج C:)",
            "سياسة الحجر المؤقت",
            "مستوى الصلاحيات",
            "البنية التقنية",
        ];
        const EDGE_EPS: f32 = 0.001;

        for width in [640.0, 967.0, 968.0] {
            let compact = width < 968.0;
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                for elevated in [false, true] {
                    let mut state = AppState::new(ROOT.into(), false, false, elevated);
                    state.tab = ActiveTab::Settings;
                    state.theme = theme;
                    state.quarantine_days = 14;
                    let values = [
                        ROOT,
                        "مدة الاحتفاظ المحددة: 14 يوم خارج C: • الاسترجاع مش مضمون",
                        if elevated {
                            "مسؤول النظام (Administrator)"
                        } else {
                            "مستخدم قياسي (Standard)"
                        },
                        "Rust أصلي • Win32 + Direct2D + DirectWrite • بدون WebView",
                    ];
                    let root_label = |scene: &Scene| {
                        scene
                            .cmds
                            .iter()
                            .find_map(|cmd| match cmd {
                                DrawCmd::Text { text, rect, .. } if text == LABELS[0] => {
                                    Some(*rect)
                                }
                                _ => None,
                            })
                            .expect("storage label")
                    };
                    let initial = build_scene(&state, width, 460.0, None, None);
                    let top = root_label(&initial).y - if compact { 6.0 } else { 0.0 };
                    let card_h = if compact {
                        328.0 + if elevated { 0.0 } else { 44.0 }
                    } else {
                        212.0
                    };
                    state.set_current_scroll(
                        (top + card_h + 8.0 - initial.content_viewport.bottom())
                            .clamp(0.0, initial.max_scroll),
                    );
                    let scene = build_scene(&state, width, 460.0, None, None);
                    let vp = scene.content_viewport;
                    let card_top = root_label(&scene).y - if compact { 6.0 } else { 0.0 };
                    let card = Rect::new(28.0, card_top, vp.w - 56.0, card_h);
                    let within = |rect: Rect| {
                        rect.x >= vp.x - EDGE_EPS
                            && rect.y >= vp.y - EDGE_EPS
                            && rect.right() <= vp.right() + EDGE_EPS
                            && rect.bottom() <= vp.bottom() + EDGE_EPS
                    };
                    assert!(within(card));
                    let button_hits: Vec<_> = scene
                        .hits
                        .iter()
                        .filter(|hit| hit.action == UiAction::ElevateAdmin)
                        .filter(|hit| vp.intersect(hit.rect).is_some())
                        .map(|hit| hit.rect)
                        .collect();
                    if elevated {
                        assert!(button_hits.is_empty());
                    } else {
                        let row_top = card.y + if compact { 164.0 } else { 106.0 };
                        let button = Rect::new(
                            card.x + 20.0,
                            row_top + if compact { 78.0 } else { 10.0 },
                            128.0,
                            33.0,
                        );
                        assert_eq!(button_hits, vec![button]);
                        assert_eq!(
                            scene.hit_test(button.x + 64.0, button.y + 16.5),
                            Some(&UiAction::ElevateAdmin)
                        );
                    }
                    assert!(scene.keyboard_target(&UiAction::ElevateAdmin).is_none());

                    let mut expected = Vec::new();
                    for (idx, (&label, &value)) in LABELS.iter().zip(values.iter()).enumerate() {
                        expected.push((label, true, false));
                        expected.push((value, idx != 0, compact));
                    }
                    if !elevated {
                        expected.push(("تشغيل كمسؤول", true, false));
                    }
                    for (expected, rtl, wrap) in expected {
                        let draw = scene
                            .cmds
                            .iter()
                            .find(|cmd| {
                                matches!(
                                    cmd,
                                    DrawCmd::Text { text, rect, rtl: direction, wrap: actual, .. }
                                        if text == expected && *direction == rtl && *actual == wrap
                                            && card.intersect(*rect).is_some()
                                )
                            })
                            .expect("actual visible Settings status text");
                        let mut one = scene.clone();
                        one.cmds = vec![draw.clone()];
                        let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                            unreachable!("matched status text");
                        };
                        assert!(within(*rect));
                        assert_eq!(card.intersect(*rect), Some(*rect));
                        rect.x = 0.0;
                        rect.y = 0.0;
                        one.content_viewport = *rect;
                        assert_ordered_text_fits(&one, "Settings status", &[(expected, rtl)], wrap);
                    }
                    assert_eq!(state.storage_root_display, ROOT);
                    assert_eq!(state.quarantine_days, 14);
                    assert_eq!(state.is_elevated, elevated);
                }
            }
        }
    }

    #[test]
    fn compact_settings_retention_warning_and_day_buttons_fit() {
        const TITLE: &str = "مدة الاحتفاظ المحددة للحجر";
        const NOTE: &str = "إعداد محفوظ خارج C: • انتهاء المدة لا يحذف تلقائياً";
        const EDGE_EPS: f32 = 0.001;

        for width in [640.0, 887.0, 888.0] {
            let compact = width < 888.0;
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let mut state = AppState::new("synthetic".into(), false, false, false);
                state.tab = ActiveTab::Settings;
                state.theme = theme;
                state.quarantine_days = 14;
                let initial = build_scene(&state, width, 460.0, None, None);
                let title_rect = initial
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::Text { text, rect, .. } if text == TITLE => Some(*rect),
                        _ => None,
                    })
                    .expect("retention warning");
                let top = title_rect.y - if compact { 6.0 } else { 12.0 };
                let card_h = if compact { 126.0 } else { 74.0 };
                state.set_current_scroll(
                    (top + card_h + 8.0 - initial.content_viewport.bottom())
                        .clamp(0.0, initial.max_scroll),
                );
                let scene = build_scene(&state, width, 460.0, None, None);
                let vp = scene.content_viewport;
                let within = |rect: Rect| {
                    rect.x >= vp.x - EDGE_EPS
                        && rect.y >= vp.y - EDGE_EPS
                        && rect.right() <= vp.right() + EDGE_EPS
                        && rect.bottom() <= vp.bottom() + EDGE_EPS
                };
                let title_rect = scene
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::Text { text, rect, .. } if text == TITLE => Some(*rect),
                        _ => None,
                    })
                    .unwrap();
                let card_top = title_rect.y - if compact { 6.0 } else { 12.0 };
                let card_width = vp.w - 56.0;
                let card = Rect::new(28.0, card_top, card_width, card_h);
                assert!(within(card));
                for (index, days) in [7u32, 14, 30, 60].into_iter().enumerate() {
                    let action = UiAction::SetQuarantineDays(days);
                    let actual = scene
                        .hits
                        .iter()
                        .find(|hit| hit.action == action)
                        .expect("same day action in view")
                        .rect;
                    let expected = Rect::new(
                        card.x + 18.0 + index as f32 * 64.0,
                        card.y + if compact { 78.0 } else { 21.0 },
                        58.0,
                        32.0,
                    );
                    assert_eq!(actual, expected);
                    assert_eq!(
                        scene.hit_test(actual.x + 29.0, actual.y + 16.0),
                        Some(&action)
                    );
                }

                let mut expected = vec![(TITLE.to_owned(), compact), (NOTE.to_owned(), compact)];
                expected.extend([7u32, 14, 30, 60].map(|days| (format!("{days} يوم"), false)));
                for (expected, wrap) in expected {
                    let draw = scene
                        .cmds
                        .iter()
                        .find(|cmd| {
                            matches!(
                                cmd,
                                DrawCmd::Text { text, rtl: true, wrap: actual, .. }
                                    if text == &expected && *actual == wrap
                            )
                        })
                        .expect("visible retention text");
                    let mut one = scene.clone();
                    one.cmds = vec![draw.clone()];
                    let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                        unreachable!("matched retention text");
                    };
                    assert!(within(*rect));
                    assert_eq!(card.intersect(*rect), Some(*rect));
                    // Measure exact production dimensions/format, relative to
                    // their own origin after real viewport containment.
                    rect.x = 0.0;
                    rect.y = 0.0;
                    one.content_viewport = *rect;
                    assert_ordered_text_fits(
                        &one,
                        "retention warning and controls",
                        &[(expected.as_str(), true)],
                        wrap,
                    );
                }
                assert_eq!(state.quarantine_days, 14);
            }
        }
    }

    #[test]
    fn compact_nested_tree_read_only_scope_keeps_not_disk_usage_qualifier() {
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;

        const SCOPE: &str = "للعرض فقط • الحجم المفهرس، مش استخدام القرص";
        const EPS: f32 = 0.75;
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_drive = "G".into();
        state.cleaner_subtab = CleanerSubTab::Tree;
        state.drives.retain(|drive| drive.letter == "G");
        state.inventory = Some(fadda_core::DriveInventoryReport {
            drive_letter: "G".into(),
            file_candidate_coverage: fadda_core::FileCandidateCoverage::RecordedBounded {
                retained: 1,
            },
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

    #[test]
    fn native_smart_recorded_name_escapes_fit_without_identity_changes() {
        use fadda_core::{
            DriveInventoryReport, FileCandidateCoverage, SmartFileCategory, SmartFinding,
            SmartReviewOrigin,
        };

        let names = ["a\u{061c}\u{200e}ب", "x\u{200f}\u{202e}ع"];
        let shown = [r"a\u{61c}\u{200e}ب", r"x\u{200f}\u{202e}ع"];
        let reason = ["سبب مسجّل: راجع قبل الحجر.", "المراجعة فقط؛ لا يثبت الاحتفاظ."];
        let raw: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(index, name)| SmartFinding {
                id: format!("opaque-id-{index}"),
                path: PathBuf::from(format!(r"G:\Fixture\{name}")),
                name: (*name).into(),
                size_bytes: 1024 * 1024,
                file_count: 1,
                age_days: 1,
                category: if index == 0 {
                    SmartFileCategory::OldInstaller
                } else {
                    SmartFileCategory::ObservationOnly
                },
                reason_ar: reason[index].into(),
                review_origin: SmartReviewOrigin::Unavailable,
                is_dir: false,
                selected: false,
            })
            .collect();

        for width in [640.0, 787.0, 788.0, 820.0] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let mut state = AppState::demo_preview("synthetic".into(), false);
                state.tab = ActiveTab::Cleaner;
                state.cleaner_subtab = CleanerSubTab::Smart;
                state.cleaner_drive = "G".into();
                state.drives.retain(|drive| drive.letter == "G");
                state.theme = theme;
                state.clean_scan_id = 7;
                state.completed_clean_scan = Some(7);
                state.cleaner_busy = false;
                state.inventory = Some(DriveInventoryReport {
                    drive_letter: "G".into(),
                    file_candidate_coverage: FileCandidateCoverage::RecordedBounded { retained: 2 },
                    smart_findings: raw.clone(),
                    ..Default::default()
                });
                state.selected_smart_ids.insert(raw[0].id.clone());
                state.selected_smart_ids.insert(raw[1].id.clone());
                let selected = state.selected_smart_ids.clone();
                let initial = build_scene(&state, width, 460.0, None, None);
                let first = initial.smart_evidence_edge(false).unwrap().clone();
                let second = initial.step_smart_evidence(&first, false).unwrap().clone();

                for (index, key) in [&first, &second].into_iter().enumerate() {
                    let current = build_scene(&state, width, 460.0, None, None);
                    state.set_current_scroll(current.reveal_smart_evidence(key).unwrap());
                    let scene = build_scene(&state, width, 460.0, None, None);
                    let row = scene.smart_evidence_rect(key).unwrap();
                    let draw = scene
                        .cmds
                        .iter()
                        .find(|cmd| {
                            matches!(
                                cmd, DrawCmd::Text { text, rtl: false, wrap: false, .. }
                                    if text == shown[index]
                            )
                        })
                        .expect("visible Smart name");
                    assert!(scene.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::Text { text, .. } if text == reason[index]
                    )));
                    let mut one = scene.clone();
                    one.cmds = vec![draw.clone()];
                    let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                        unreachable!("matched Smart name");
                    };
                    let vp = scene.content_viewport;
                    const EDGE_EPS: f32 = 0.001;
                    assert!(
                        rect.x >= vp.x - EDGE_EPS
                            && rect.y >= vp.y - EDGE_EPS
                            && rect.right() <= vp.right() + EDGE_EPS
                            && rect.bottom() <= vp.bottom() + EDGE_EPS
                    );
                    assert_eq!(row.intersect(*rect), Some(*rect));
                    let raw_action = UiAction::ToggleSmartFinding(raw[index].id.clone());
                    assert_eq!(
                        scene.hit_test(rect.x + 1.0, rect.y + 1.0),
                        (index == 0).then_some(&raw_action)
                    );
                    rect.x = 0.0;
                    rect.y = 0.0;
                    one.content_viewport = *rect;
                    assert_ordered_text_fits(
                        &one,
                        "Smart escaped name",
                        &[(shown[index], false)],
                        false,
                    );
                }
                assert_eq!(state.inventory.as_ref().unwrap().smart_findings, raw);
                assert_eq!(state.selected_smart_ids, selected);
            }
        }
    }

    #[test]
    fn native_compact_smart_header_and_rows_fit_without_crossing_action_geometry() {
        use fadda_core::{
            DriveInventoryReport, DuplicateGroup, DuplicateScanCoverage, FileCandidateCoverage,
            SmartFileCategory, SmartFinding, SmartReviewOrigin,
        };
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;

        const NAME: &str = "fixture-candidate.bin";
        const OBSERVATION: &str = "fixture-observation.bin";
        const SHORT_REASON: &str = "سبب مسجّل للمراجعة";
        const LONG_REASON: &str =
            "سبب مسجّل للمراجعة، لا يثبت إن الحذف آمن أو إن المساحة هتتحرر بالكامل.";
        const UNKNOWN: &str = "ترشيحات الملفات تحتاج فحص كامل؛ نتائج المجلدات فقط معروضة.";
        const SINGLE: u64 = 1024 * 1024 * 1024;
        const EPS: f32 = 0.75;

        fn text<'a>(scene: &'a Scene, value: &str) -> &'a DrawCmd {
            let mut runs = scene
                .cmds
                .iter()
                .filter(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == value));
            let run = runs.next().unwrap_or_else(|| panic!("missing {value}"));
            assert!(runs.next().is_none(), "duplicate {value}");
            run
        }

        fn rect(run: &DrawCmd) -> Rect {
            let DrawCmd::Text { rect, .. } = run else {
                panic!("expected Smart text");
            };
            *rect
        }

        fn fit(d2d: &mut D2dResources, run: &DrawCmd, expected_wrap: bool) -> Rect {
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
                panic!("expected Smart text");
            };
            assert_eq!(*wrap, expected_wrap);
            let format = d2d
                .text_format(TextFormatKey {
                    size_tenths: (*size * 10.0).round() as u32,
                    weight: *weight,
                    rtl: *rtl,
                    align: *align,
                    valign: *valign,
                    wrap: *wrap,
                })
                .expect("Smart production format");
            let utf16 = to_utf16(text);
            unsafe {
                let layout = d2d
                    .dwrite_factory
                    .CreateTextLayout(&utf16, &format, rect.w, rect.h)
                    .expect("Smart production text layout");
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics).unwrap();
                assert!(metrics.lineCount > 0);
                if !expected_wrap {
                    assert_eq!(metrics.lineCount, 1, "{text}");
                }
                let mut lines = vec![DWRITE_LINE_METRICS::default(); metrics.lineCount as usize];
                let mut count = 0;
                layout.GetLineMetrics(Some(&mut lines), &mut count).unwrap();
                assert_eq!(count, metrics.lineCount);
                assert_eq!(
                    lines.iter().map(|l| l.length as usize).sum::<usize>(),
                    utf16.len()
                );
                let ink = layout.GetOverhangMetrics().unwrap();
                assert!(
                    lines.iter().all(|line| !line.isTrimmed.as_bool())
                        && metrics.top >= -EPS
                        && metrics.top + metrics.height <= rect.h + EPS
                        && metrics.left >= -EPS
                        && metrics.left + metrics.width <= rect.w + EPS
                        && [ink.left, ink.top, ink.right, ink.bottom]
                            .iter()
                            .all(|edge| *edge <= EPS),
                    "Smart text does not fit {}x{} DIP: {text}: {metrics:?}, {ink:?}, {lines:?}",
                    rect.w,
                    rect.h
                );
            }
            *rect
        }

        let _com = init_com();
        let mut d2d = D2dResources::new().expect("headless DirectWrite resources");
        for (width, height) in [
            (640.0, 460.0),
            (787.0, 460.0),
            (788.0, 460.0),
            (820.0, 560.0),
            (1060.0, 620.0),
        ] {
            let compact = width < 788.0;
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                // The wide route preserves its existing one-line coverage and
                // row metrics. Both routes measure the same selected totals;
                // compact also exercises every duplicate coverage flag.
                for stress in [0, 1, 2] {
                    let total = if stress > 0 { 150 } else { 2 };
                    let selected_count = total - 1;
                    // The last synthetic case exercises the full u64 logical
                    // total without overflow or a claim about any actual drive.
                    let selected_bytes = if stress == 2 {
                        u64::MAX
                    } else {
                        selected_count as u64 * SINGLE
                    };
                    let reason = if compact { LONG_REASON } else { SHORT_REASON };
                    let mut state = AppState::demo_preview("synthetic".into(), false);
                    state.tab = ActiveTab::Cleaner;
                    state.cleaner_subtab = CleanerSubTab::Smart;
                    state.cleaner_drive = "G".into();
                    state.drives.retain(|drive| drive.letter == "G");
                    state.theme = theme;
                    let findings: Vec<_> = (0..total)
                        .map(|i| SmartFinding {
                            id: format!("smart-fixture-{i}"),
                            path: PathBuf::from(format!(r"G:\Fixture\row-{i}")),
                            name: match i {
                                0 => NAME.into(),
                                1 => OBSERVATION.into(),
                                _ => format!("row-{i}"),
                            },
                            size_bytes: if stress == 2 {
                                if i == 0 {
                                    u64::MAX - (selected_count as u64 - 1)
                                } else {
                                    1
                                }
                            } else {
                                SINGLE
                            },
                            file_count: 1,
                            age_days: 1,
                            category: if i == 1 {
                                SmartFileCategory::ObservationOnly
                            } else {
                                SmartFileCategory::OldInstaller
                            },
                            reason_ar: if i == 0 {
                                reason.into()
                            } else {
                                "مراجعة".into()
                            },
                            review_origin: SmartReviewOrigin::Unavailable,
                            is_dir: true,
                            selected: false,
                        })
                        .collect();
                    let selected: Vec<_> = findings
                        .iter()
                        .filter(|f| f.offers_manual_quarantine())
                        .map(|f| f.id.clone())
                        .collect();
                    let scan_id = state.begin_clean_scan();
                    state.apply_event(WorkerEvent::Analyzed {
                        drive: "G".into(),
                        scan_id,
                        summary: crate::UiSummary::from_items(&[], 1, false, None, None, None),
                        items: vec![],
                        inventory: Some(DriveInventoryReport {
                            drive_letter: "G".into(),
                            file_candidate_coverage: if compact {
                                FileCandidateCoverage::RequiresFullAnalysis
                            } else {
                                FileCandidateCoverage::RecordedBounded { retained: total }
                            },
                            smart_findings: findings,
                            duplicate_coverage: compact.then_some(DuplicateScanCoverage {
                                large_candidates_skipped: 1,
                                unverified_candidates: 1,
                                limit_reached: true,
                            }),
                            duplicate_groups: if compact {
                                vec![DuplicateGroup {
                                    sha256_hex: "synthetic".into(),
                                    file_size: SINGLE,
                                    wasted_bytes: SINGLE,
                                    paths: vec![],
                                }]
                            } else {
                                vec![]
                            },
                            ..Default::default()
                        }),
                        has_quarantine: false,
                    });
                    state.selected_smart_ids.extend(selected);
                    let snapshot = state.selected_smart_ids.clone();
                    let heading = format!("{selected_count} متاح للحجر • 1 للعرض فقط");
                    let action_label = if compact {
                        format!(
                            "حجر المختار ({selected_count} • {})",
                            crate::state::format_bytes_human(selected_bytes)
                        )
                    } else {
                        "حجر المختار".into()
                    };
                    let selection_detail = format!(
                        "المختار: {selected_count} • الحجم المنطقي: {}",
                        crate::state::format_bytes_human(selected_bytes)
                    );
                    let coverage = if compact {
                        format!(
                            "فحص التكرار للملفات المرشحة فقط (حتى {} MiB للملف) • الحجم المنطقي: {} • فوق الحد: 1 • لم تُفحص كل المجموعات بسبب حدود الفحص • تعذّر التحقق: 1",
                            fadda_core::DUPLICATE_MAX_FILE_BYTES / (1024 * 1024),
                            crate::state::format_bytes_human(SINGLE)
                        )
                    } else {
                        "فحص التكرار منفصل ولا يُشغَّل مع التحليل الأولي".into()
                    };
                    let initial = build_scene(&state, width, height, None, None);
                    let head = rect(text(&initial, &heading));
                    state.set_current_scroll((head.y - 16.0).clamp(0.0, initial.max_scroll));
                    let scene = build_scene(&state, width, height, None, None);
                    let head = fit(&mut d2d, text(&scene, &heading), false);
                    let guide = fit(
                        &mut d2d,
                        text(&scene, "اختار العناصر اللي عايز تنقلها للحجر."),
                        false,
                    );
                    let button_label = fit(&mut d2d, text(&scene, &action_label), false);
                    let select_label = fit(&mut d2d, text(&scene, "إلغاء"), false);
                    let coverage_rect = fit(&mut d2d, text(&scene, &coverage), compact);
                    let first = scene.smart_evidence_edge(false).unwrap().clone();
                    let row = scene.smart_evidence_rect(&first).unwrap();
                    let bar = Rect::new(
                        head.x - if compact { 14.0 } else { 280.0 },
                        head.y - 8.0,
                        row.w + 4.0,
                        if compact { 210.0 } else { 108.0 },
                    );
                    assert_eq!(scene.content_viewport.intersect(bar), Some(bar));
                    assert!(scene.cmds.iter().any(|cmd| matches!(
                        cmd,
                        DrawCmd::FillRoundedRect { rect, radius, .. }
                            if *rect == bar && *radius == 12.0
                    )));
                    let quarantine = scene
                        .hits
                        .iter()
                        .find(|hit| hit.action == UiAction::QuarantineSelectedSmart)
                        .unwrap()
                        .rect;
                    let select_all = scene
                        .hits
                        .iter()
                        .find(|hit| hit.action == UiAction::ToggleSmartSelectAll)
                        .unwrap()
                        .rect;
                    let action_y = bar.y + if compact { 56.0 } else { 14.0 };
                    let button_width = if compact { 240.0 } else { 174.0 };
                    let select_x = if compact { 262.0 } else { 196.0 };
                    assert_eq!(
                        quarantine,
                        Rect::new(bar.x + 14.0, action_y, button_width, 34.0)
                    );
                    assert_eq!(
                        select_all,
                        Rect::new(bar.x + select_x, action_y, 76.0, 34.0)
                    );
                    assert_eq!(quarantine.intersect(button_label), Some(button_label));
                    assert_eq!(select_all.intersect(select_label), Some(select_label));
                    for item in [head, guide, coverage_rect] {
                        assert_eq!(bar.intersect(item), Some(item));
                        assert!(item.intersect(quarantine).is_none());
                        assert!(item.intersect(select_all).is_none());
                    }
                    assert!(head.intersect(guide).is_none());
                    assert!(guide.intersect(coverage_rect).is_none());
                    assert!(quarantine.intersect(select_all).is_none());
                    if compact {
                        let unknown = fit(&mut d2d, text(&scene, UNKNOWN), true);
                        assert_eq!(bar.intersect(unknown), Some(unknown));
                        assert!(coverage_rect.intersect(unknown).is_none());
                        assert!(!scene.cmds.iter().any(|cmd| matches!(
                            cmd,
                            DrawCmd::Text { text, .. } if text == &selection_detail
                        )));
                    } else {
                        let detail = fit(&mut d2d, text(&scene, &selection_detail), false);
                        assert_eq!(
                            detail,
                            Rect::new(bar.x + 14.0, bar.y + 56.0, bar.w - 28.0, 22.0)
                        );
                        assert_eq!(coverage_rect.y, bar.y + 82.0);
                        for item in [head, guide, quarantine, select_all, coverage_rect] {
                            assert!(detail.intersect(item).is_none());
                        }
                    }

                    state.set_current_scroll(scene.reveal_smart_evidence(&first).unwrap());
                    let scene = build_scene(&state, width, height, None, None);
                    let row = scene.smart_evidence_rect(&first).unwrap();
                    let name = fit(&mut d2d, text(&scene, NAME), false);
                    let reason_rect = fit(&mut d2d, text(&scene, reason), compact);
                    let checkbox = Rect::new(row.right() - 34.0, row.y + 21.0, 20.0, 20.0);
                    assert_eq!(scene.content_viewport.intersect(row), Some(row));
                    assert_eq!(row.h, if compact { 124.0 } else { 62.0 });
                    for item in [name, reason_rect] {
                        assert_eq!(row.intersect(item), Some(item));
                        assert!(item.intersect(checkbox).is_none());
                    }
                    assert!(name.intersect(reason_rect).is_none());
                    assert_eq!(
                        scene.hit_test(name.x + 1.0, name.y + 1.0),
                        Some(&UiAction::ToggleSmartFinding("smart-fixture-0".into()))
                    );
                    let second = scene.step_smart_evidence(&first, false).unwrap();
                    let observation = scene.smart_evidence_rect(second).unwrap();
                    let name = rect(text(&scene, OBSERVATION));
                    assert_eq!(observation.intersect(name), Some(name));
                    assert_eq!(scene.hit_test(name.x + 1.0, name.y + 1.0), None);
                    assert!(scene
                        .keyboard_target(&UiAction::ToggleSmartSelectAll)
                        .is_none());
                    assert_eq!(state.selected_smart_ids, snapshot);
                    state.cleaner_busy = true;
                    let busy = build_scene(&state, width, height, None, None);
                    assert!(busy.smart_evidence_edge(false).is_none());
                    assert!(!busy.hits.iter().any(|hit| matches!(
                        hit.action,
                        UiAction::ToggleSmartFinding(_)
                            | UiAction::ToggleSmartSelectAll
                            | UiAction::QuarantineSelectedSmart
                    )));
                    assert_eq!(state.selected_smart_ids, snapshot);

                    // Refuse the entire nonempty stale selection. The new
                    // warning stays in the existing header geometry.
                    state.cleaner_busy = false;
                    state.selected_smart_ids.insert("stale-selection".into());
                    state.set_current_scroll(0.0);
                    let initial = build_scene(&state, width, height, None, None);
                    let start = rect(text(&initial, &heading));
                    state.set_current_scroll((start.y - 16.0).clamp(0.0, initial.max_scroll));
                    let invalid = build_scene(&state, width, height, None, None);
                    let disabled = fit(&mut d2d, text(&invalid, "أعد الاختيار"), false);
                    let warning = fit(&mut d2d, text(&invalid, "أعد تحديد العناصر."), false);
                    assert_eq!(quarantine.intersect(disabled), Some(disabled));
                    assert_eq!(guide, warning);
                    assert!(!invalid
                        .hits
                        .iter()
                        .any(|hit| hit.action == UiAction::QuarantineSelectedSmart));
                    if !compact {
                        let detail = fit(
                            &mut d2d,
                            text(&invalid, "الاختيار اتغيّر؛ أعد تحديد العناصر."),
                            false,
                        );
                        assert_eq!(
                            detail,
                            Rect::new(bar.x + 14.0, bar.y + 56.0, bar.w - 28.0, 22.0)
                        );
                    }
                    state.selected_smart_ids = snapshot.clone();

                    // Wide zero selection has the same header geometry without
                    // an actionable quarantine button and with exact zero values.
                    if !compact {
                        state.selected_smart_ids.clear();
                        state.set_current_scroll(0.0);
                        let first = build_scene(&state, width, height, None, None);
                        let start = rect(text(&first, &heading));
                        state.set_current_scroll((start.y - 16.0).clamp(0.0, first.max_scroll));
                        let zero = build_scene(&state, width, height, None, None);
                        let detail = fit(
                            &mut d2d,
                            text(&zero, "المختار: 0 • الحجم المنطقي: 0 B"),
                            false,
                        );
                        assert_eq!(
                            detail,
                            Rect::new(bar.x + 14.0, bar.y + 56.0, bar.w - 28.0, 22.0)
                        );
                        let disabled = fit(&mut d2d, text(&zero, "حدد عناصر للحجر"), false);
                        assert_eq!(quarantine.intersect(disabled), Some(disabled));
                        assert!(zero.cmds.iter().any(|cmd| matches!(
                            cmd,
                            DrawCmd::FillRoundedRect { rect, radius, .. }
                                if *rect == bar && *radius == 12.0
                        )));
                        assert!(!zero
                            .hits
                            .iter()
                            .any(|hit| hit.action == UiAction::QuarantineSelectedSmart));
                        assert_eq!(
                            zero.hits
                                .iter()
                                .find(|hit| hit.action == UiAction::ToggleSmartSelectAll)
                                .unwrap()
                                .rect,
                            select_all
                        );
                        assert!(state.selected_smart_ids.is_empty());
                        state.selected_smart_ids = snapshot.clone();
                    }
                    // No-action headers must not leave a dead button or status band.
                    state
                        .inventory
                        .as_mut()
                        .unwrap()
                        .smart_findings
                        .retain(|finding| !finding.offers_manual_quarantine());
                    state.set_current_scroll(0.0);
                    let first = build_scene(&state, width, height, None, None);
                    let only_heading = "1 ملاحظة للعرض فقط";
                    let head = rect(text(&first, only_heading));
                    state.set_current_scroll((head.y - 16.0).clamp(0.0, first.max_scroll));
                    let only = build_scene(&state, width, height, None, None);
                    let head = fit(&mut d2d, text(&only, only_heading), false);
                    let guide = fit(
                        &mut d2d,
                        text(&only, "مفيش عناصر متاحة للحجر في الفحص ده."),
                        false,
                    );
                    let coverage_rect = fit(&mut d2d, text(&only, &coverage), compact);
                    let row = only
                        .smart_evidence_rect(only.smart_evidence_edge(false).unwrap())
                        .unwrap();
                    let bar = Rect::new(
                        head.x - 14.0,
                        head.y - 8.0,
                        row.w + 4.0,
                        if compact { 172.0 } else { 82.0 },
                    );
                    assert!(only.cmds.iter().any(|cmd| matches!(
                        cmd,
                        DrawCmd::FillRoundedRect { rect, radius, .. }
                            if *rect == bar && *radius == 12.0
                    )));
                    assert_eq!(coverage_rect.y, bar.y + 56.0);
                    for item in [head, guide, coverage_rect] {
                        assert_eq!(bar.intersect(item), Some(item));
                    }
                    if compact {
                        let note = fit(&mut d2d, text(&only, UNKNOWN), true);
                        assert_eq!(bar.intersect(note), Some(note));
                        assert!(coverage_rect.intersect(note).is_none());
                    }
                    assert!(!only.hits.iter().any(|hit| matches!(
                        hit.action,
                        UiAction::ToggleSmartFinding(_)
                            | UiAction::ToggleSmartSelectAll
                            | UiAction::QuarantineSelectedSmart
                    )));
                    assert!(!only.cmds.iter().any(|cmd| matches!(
                        cmd,
                        DrawCmd::Text { text, .. } if text.starts_with("المختار:")
                    )));
                    assert_eq!(state.selected_smart_ids, snapshot);
                }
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
    fn native_cleaner_recovery_fixed_warning_fits_directwrite_at_all_scrolls() {
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;

        const ACTIVE: &str = "طلبات الحجر والتراجع الجديدة متوقفة";
        const HELD: &str = "تقرير استرجاع • أجّل التنظيف";
        const RISK: &str = "الكتابة قد تقلل فرص الاسترجاع";
        const EPS: f32 = 0.75;
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("native DirectWrite resources");
        let mut checked = 0;
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
                for mode in 0..3 {
                    let mut state = AppState::demo_preview("synthetic".into(), false);
                    state.tab = ActiveTab::Cleaner;
                    state.theme = theme;
                    let report = state.undelete_report.take().unwrap();
                    state.undelete_source_drive = report.drive_letter.clone();
                    state.undelete_activity = None;
                    match mode {
                        0 => state.undelete_report = Some(report),
                        1 => {
                            state.undelete_activity = Some(UndeleteActivity::Scan {
                                source_drive: report.drive_letter,
                            });
                        }
                        _ => {
                            state.undelete_activity = Some(UndeleteActivity::Save {
                                destination: PathBuf::from("synthetic-destination"),
                                selected_source_letter: None,
                            });
                        }
                    }
                    let title = if mode == 0 { HELD } else { ACTIVE };
                    let top = build_scene(&state, width, height, None, None);
                    assert!(top.max_scroll > 0.0);
                    for scroll in [0.0, top.max_scroll] {
                        state.set_current_scroll(scroll);
                        let scene = build_scene(&state, width, height, None, None);
                        let mut previous_bottom = 64.0;
                        for expected in [title, RISK] {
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
                                    } if text == expected => Some((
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
                                .expect("fixed Cleaner Recovery warning text");
                            assert!(key.rtl && !key.wrap && key.size_tenths >= 115);
                            assert!(rect.x >= width - crate::layout::SIDEBAR_WIDTH);
                            assert!(rect.right() <= width && rect.y >= previous_bottom);
                            assert!(rect.bottom() <= 94.0);
                            previous_bottom = rect.bottom();
                            assert!(scene
                                .hits
                                .iter()
                                .all(|hit| hit.rect.intersect(rect).is_none()));
                            let format = d2d.text_format(key).expect("production warning format");
                            unsafe {
                                let text = to_utf16(expected);
                                let layout = d2d
                                    .dwrite_factory
                                    .CreateTextLayout(&text, &format, rect.w, rect.h)
                                    .expect("production warning layout");
                                let mut metrics = DWRITE_TEXT_METRICS::default();
                                layout.GetMetrics(&mut metrics).unwrap();
                                assert_eq!(metrics.lineCount, 1);
                                let mut line = [DWRITE_LINE_METRICS::default()];
                                let mut actual = 0;
                                layout.GetLineMetrics(Some(&mut line), &mut actual).unwrap();
                                assert_eq!(actual, 1);
                                assert_eq!(line[0].length as usize, text.len());
                                let ink = layout.GetOverhangMetrics().unwrap();
                                assert!(
                                    !line[0].isTrimmed.as_bool()
                                        && metrics.top >= -EPS
                                        && metrics.top + metrics.height <= rect.h + EPS
                                        && metrics.left >= -EPS
                                        && metrics.left + metrics.width <= rect.w + EPS
                                        && [ink.left, ink.top, ink.right, ink.bottom]
                                            .iter()
                                            .all(|edge| *edge <= EPS),
                                    "warning text overflow {expected}: {metrics:?} {ink:?}"
                                );
                            }
                            checked += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(checked, 48);
        println!("RECOVERY_CLEANER_ADVISORY_NATIVE exact_text_runs={checked} advisory_only=true");
    }

    #[test]
    fn native_recovery_save_selected_source_row_fits_frozen_and_unknown_receipts() {
        use crate::state::UndeleteSubTab;
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;

        const CAPTION: &str = "القرص المختار وقت طلب الحفظ";
        const EPS: f32 = 0.75;
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("native DirectWrite resources");
        let mut measured = 0;
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
                for (recorded, value, value_rtl) in
                    [("C", "C:", false), ("invalid", "غير مسجّل", true)]
                {
                    let mut state = AppState::demo_preview("synthetic".into(), false);
                    state.tab = ActiveTab::Undelete;
                    state.undelete_subtab = UndeleteSubTab::Recovery;
                    state.theme = theme;
                    state.undelete_source_drive = "C".into();
                    if !state.drives.iter().any(|drive| drive.letter == "H") {
                        let mut other = state.drives[0].clone();
                        other.letter = "H".into();
                        other.is_system_drive = false;
                        state.drives.push(other);
                    }
                    state.note_undelete_enqueue(
                        UndeleteActivity::save_request(
                            PathBuf::from(r"G:\SyntheticRecovered"),
                            recorded,
                        ),
                        true,
                    );
                    state.set_undelete_source_drive("H".into());
                    for completed in [false, true] {
                        if completed {
                            state.apply_event(WorkerEvent::UndeleteRecovered {
                                ok_cnt: 0,
                                uncertain_cnt: 0,
                                fail_cnt: 1,
                                first_error: Some("synthetic failure".into()),
                                single_saved_name: None,
                            });
                        }
                        state.set_current_scroll(0.0);
                        let initial = build_scene(&state, width, height, None, None);
                        let caption_rect = |scene: &Scene| {
                            scene
                                .cmds
                                .iter()
                                .find_map(|cmd| match cmd {
                                    DrawCmd::Text { text, rect, .. } if text == CAPTION => {
                                        Some(*rect)
                                    }
                                    _ => None,
                                })
                                .expect("selected request source caption")
                        };
                        let initial_caption = caption_rect(&initial);
                        state.set_current_scroll(
                            (initial_caption.bottom() + 8.0 - initial.content_viewport.bottom())
                                .clamp(0.0, initial.max_scroll),
                        );
                        let scene = build_scene(&state, width, height, None, None);
                        let caption = caption_rect(&scene);
                        assert_eq!(state.undelete_source_drive, "H");
                        assert_eq!(scene.content_viewport.intersect(caption), Some(caption));
                        for (expected, rtl) in [(CAPTION, true), (value, value_rtl)] {
                            let (rect, key) = scene
                                .cmds
                                .iter()
                                .find_map(|cmd| match cmd {
                                    DrawCmd::Text {
                                        text,
                                        rect,
                                        size,
                                        weight,
                                        rtl: direction,
                                        align,
                                        valign,
                                        wrap,
                                        ..
                                    } if text == expected
                                        && rect.y == caption.y
                                        && *direction == rtl =>
                                    {
                                        Some((
                                            *rect,
                                            TextFormatKey {
                                                size_tenths: (*size * 10.0).round() as u32,
                                                weight: *weight,
                                                rtl: *direction,
                                                align: *align,
                                                valign: *valign,
                                                wrap: *wrap,
                                            },
                                        ))
                                    }
                                    _ => None,
                                })
                                .expect("exact source row run, not the current source picker");
                            assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
                            assert!(scene
                                .hits
                                .iter()
                                .all(|hit| hit.rect.intersect(rect).is_none()));
                            assert!(!key.wrap);
                            if expected != CAPTION {
                                assert!(rect.right() < caption.x);
                            }
                            let format =
                                d2d.text_format(key).expect("production source row format");
                            unsafe {
                                let text = to_utf16(expected);
                                let layout = d2d
                                    .dwrite_factory
                                    .CreateTextLayout(&text, &format, rect.w, rect.h)
                                    .expect("production source row layout");
                                let mut metrics = DWRITE_TEXT_METRICS::default();
                                layout.GetMetrics(&mut metrics).unwrap();
                                assert_eq!(metrics.lineCount, 1);
                                let mut line = [DWRITE_LINE_METRICS::default()];
                                let mut actual = 0;
                                layout.GetLineMetrics(Some(&mut line), &mut actual).unwrap();
                                assert_eq!(actual, 1);
                                assert_eq!(line[0].length as usize, text.len());
                                let ink = layout.GetOverhangMetrics().unwrap();
                                assert!(
                                    !line[0].isTrimmed.as_bool()
                                        && metrics.left >= -EPS
                                        && metrics.left + metrics.width <= rect.w + EPS
                                        && metrics.top >= -EPS
                                        && metrics.top + metrics.height <= rect.h + EPS
                                        && [ink.left, ink.top, ink.right, ink.bottom]
                                            .iter()
                                            .all(|edge| *edge <= EPS),
                                    "selected-source row overflow {expected}: {metrics:?} {ink:?}"
                                );
                            }
                            measured += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(measured, 32);
    }

    #[test]
    fn compact_recovery_filter_scope_count_and_warning_fit_in_directwrite() {
        use crate::state::{UndeleteCategoryFilter, UndeleteSubTab, UNDELETE_VISIBLE_CAP};
        use fadda_undelete::Recoverability;

        const LABEL: &str = "المحدد من المعروض فقط";
        const WARNING: &str = "تغيير التصنيف يلغي التحديد والمعاينة.";
        const RATIO: &str = "250/250";
        let rect_for = |scene: &Scene, expected: &str, expected_rtl: bool| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl,
                    wrap: false,
                    ..
                } if text == expected && *rtl == expected_rtl => Some(*rect),
                _ => None,
            })
        };

        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
                let mut state = AppState::demo_preview("synthetic".into(), false);
                state.tab = ActiveTab::Undelete;
                state.undelete_source_drive = "C".into();
                state.undelete_subtab = UndeleteSubTab::Recovery;
                state.undelete_filter = UndeleteCategoryFilter::All;
                state.theme = theme;
                let report = state.undelete_report.as_mut().unwrap();
                let seed = report.files[0].clone();
                report.files = (0..=UNDELETE_VISIBLE_CAP)
                    .map(|i| {
                        let mut entry = seed.clone();
                        entry.id = format!("filter-scope-fit-{i:03}");
                        entry.recoverability = Recoverability::Recoverable;
                        entry.source_drive = "C".into();
                        entry
                    })
                    .collect();
                state.selected_undelete_ids.clear();
                state.toggle_visible_undelete_entries();
                let selected = state.selected_undelete_ids.clone();
                assert_eq!(selected.len(), UNDELETE_VISIBLE_CAP);

                let top = build_scene(&state, width, height, None, None);
                let label = rect_for(&top, LABEL, true).unwrap();
                state.set_current_scroll((label.y - 8.0).clamp(0.0, top.max_scroll));
                let shown = build_scene(&state, width, height, None, None);
                for (text, rtl) in [(LABEL, true), (RATIO, false), (WARNING, true)] {
                    assert_ordered_text_fits(
                        &shown,
                        "Recovery category selection scope",
                        &[(text, rtl)],
                        false,
                    );
                    let rect = rect_for(&shown, text, rtl).unwrap();
                    assert!(shown
                        .hits
                        .iter()
                        .all(|hit| hit.rect.intersect(rect).is_none()));
                }
                let filters: Vec<_> = shown
                    .hits
                    .iter()
                    .filter_map(|hit| match &hit.action {
                        UiAction::SetUndeleteFilter(filter) => Some((*filter, hit.rect)),
                        _ => None,
                    })
                    .collect();
                assert_eq!(
                    filters
                        .iter()
                        .map(|(filter, _)| *filter)
                        .collect::<Vec<_>>(),
                    UndeleteCategoryFilter::ALL
                );
                let warning = rect_for(&shown, WARNING, true).unwrap();
                for (filter, rect) in filters {
                    assert!(warning.bottom() < rect.y);
                    assert_eq!(shown.content_viewport.intersect(rect), Some(rect));
                    assert_eq!(
                        shown.hit_test(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5),
                        Some(&UiAction::SetUndeleteFilter(filter))
                    );
                    assert!(shown
                        .keyboard_target(&UiAction::SetUndeleteFilter(filter))
                        .is_none());
                }
                assert_eq!(state.selected_undelete_ids, selected);

                // An unbound failed new scan is not a current disclosure.
                // The existing category controls still carry their warning.
                state.note_undelete_enqueue(
                    UndeleteActivity::Scan {
                        source_drive: "C".into(),
                    },
                    false,
                );
                state.set_current_scroll(0.0);
                let top = build_scene(&state, width, height, None, None);
                assert!(rect_for(&top, LABEL, true).is_none());
                assert!(rect_for(&top, RATIO, false).is_none());
                let warning = rect_for(&top, WARNING, true).unwrap();
                state.set_current_scroll((warning.y - 8.0).clamp(0.0, top.max_scroll));
                let shown = build_scene(&state, width, height, None, None);
                assert_ordered_text_fits(
                    &shown,
                    "Recovery category warning without current numeric scope",
                    &[(WARNING, true)],
                    false,
                );
                assert_eq!(state.selected_undelete_ids, selected);
            }
        }
    }

    #[test]
    fn compact_recovery_recorded_unavailable_and_sample_ceiling_copy_fit_in_directwrite() {
        use crate::recovery_recorded_text::RECORDED_TEXT_BYTE_BUDGET;
        use crate::state::{UndeleteCategoryFilter, UndeleteSubTab};
        use fadda_undelete::PayloadLocation;

        const SAMPLE: &str = "عيّنة حتى 160 بايت؛ من غير مقارنة بالأصل.";
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_filter = UndeleteCategoryFilter::All;
        state.undelete_report.as_mut().unwrap().files.truncate(1);
        let id = state.undelete_report.as_ref().unwrap().files[0].id.clone();
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for (w, h) in [(640.0, 460.0), (820.0, 560.0)] {
                for (raw, note) in [
                    (
                        Some("x".repeat(RECORDED_TEXT_BYTE_BUDGET + 1)),
                        Some("النص أطول من حد العرض الكامل."),
                    ),
                    (Some("   ".into()), Some("النص المسجّل فارغ.")),
                    (None, None),
                    (Some("relative-text".into()), None),
                ] {
                    state.clear_undelete_preview();
                    state.set_current_scroll(0.0);
                    let entry = &mut state.undelete_report.as_mut().unwrap().files[0];
                    entry.original_path = raw;
                    entry.payload = PayloadLocation::Resident(vec![b'A'; 168]);
                    assert!(state.toggle_undelete_preview(id.clone()));
                    let initial = build_scene(&state, w, h, None, None);
                    state.set_current_scroll(initial.reveal_recovery_preview_card().unwrap());
                    let scene = build_scene(&state, w, h, None, None);
                    assert_ordered_text_fits(
                        &scene,
                        "Recovery embedded sample formatting ceiling",
                        &[(SAMPLE, true)],
                        true,
                    );
                    if let Some(note) = note {
                        assert_ordered_text_fits(
                            &scene,
                            "Recovery recorded text unavailable note",
                            &[(note, true)],
                            false,
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn recovery_recorded_path_summary_bounds_rows_and_preserves_reader_return() {
        use crate::recovery_recorded_text::RECORDED_TEXT_BYTE_BUDGET;
        use crate::state::{UndeleteCategoryFilter, UndeleteSubTab};
        use std::sync::mpsc::{self, TryRecvError};
        use RecoveryTextCommand::*;

        const NAME: &str = "bounded-recorded-path.txt";
        const UNAVAILABLE: &str = "النص أطول من حد العرض الكامل.";
        let samples = [
            (r"D:\ع".into(), r"D:\ع".into(), true),
            ("rel\u{061c}".into(), r"rel\u{61c}".into(), true),
            (
                "x\u{200e}\u{200f}".into(),
                r"x\u{200e}\u{200f}".into(),
                true,
            ),
            ("x\u{202e}.txt".into(), r"x\u{202e}.txt".into(), true),
            (
                format!("{}TAIL", "W".repeat(2048)),
                format!("{}…", "W".repeat(80)),
                false,
            ),
            (
                "z".repeat(RECORDED_TEXT_BYTE_BUDGET + 1),
                format!("{}…", "z".repeat(80)),
                false,
            ),
        ];
        let card_value = |scene: &Scene| {
            let heading = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } if text == "معاينة دليل الفحص" => {
                        Some(*rect)
                    }
                    _ => None,
                })
                .unwrap();
            let name = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. }
                        if text == NAME
                            && rect.y >= heading.bottom()
                            && rect.y <= heading.bottom() + 32.0 =>
                    {
                        Some(*rect)
                    }
                    _ => None,
                })
                .unwrap();
            Rect::new(name.x, name.y + 38.0, name.w, 18.0)
        };
        let _com = init_com();
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (_evt_tx, evt_rx) = mpsc::channel();
                let mut state = AppState::demo_preview("synthetic".into(), false);
                state.tab = ActiveTab::Undelete;
                state.undelete_subtab = UndeleteSubTab::Recovery;
                state.undelete_filter = UndeleteCategoryFilter::All;
                state.theme = theme;
                let report = state.undelete_report.as_mut().unwrap();
                report.files.truncate(1);
                report.files[0].name = NAME.into();
                let id = report.files[0].id.clone();
                let preview = UiAction::ToggleUndeletePreview(id.clone());
                let selected = state.selected_undelete_ids.clone();
                let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
                let (_window, _ptr) = attach_synthetic_focus_window(&mut host);
                host.width_dip = width;
                host.height_dip = height;

                for (raw, expected, measure) in &samples {
                    host.state.clear_undelete_preview();
                    host.state.set_current_scroll(0.0);
                    host.state.undelete_report.as_mut().unwrap().files[0].original_path =
                        Some(raw.clone());
                    assert!(expected.encode_utf16().count() <= 81);
                    let initial = host.cleaner_keyboard_scene();
                    host.focus_cleaner_target(&initial, &preview);
                    let mut row = host.cleaner_keyboard_scene();
                    let original = row.keyboard_target(&preview).unwrap().rect;
                    assert_eq!(
                        row.keyboard_activation(&preview, false),
                        Some(preview.clone())
                    );
                    if raw != expected {
                        assert!(!row.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::Text { text, .. } if text == raw
                        )));
                    }
                    row.cmds.retain(|cmd| {
                        matches!(
                            cmd, DrawCmd::Text { text, rtl: false, wrap: false, .. }
                                if text == expected
                        )
                    });
                    assert_eq!(row.cmds.len(), 1);
                    if *measure {
                        assert_ordered_text_fits(
                            &row,
                            "Recovery finite row path summary",
                            &[(expected.as_str(), false)],
                            false,
                        );
                    }

                    host.activate_cleaner_keyboard_focus(false);
                    assert_eq!(host.keyboard_focus.as_ref(), Some(&preview));
                    assert_eq!(host.state.undelete_preview_id.as_deref(), Some(id.as_str()));
                    assert_eq!(host.state.selected_undelete_ids, selected);
                    let anchor = host.state.undelete_preview_return.clone();
                    let over_budget = raw.len() > RECORDED_TEXT_BYTE_BUDGET;
                    let value_text = if over_budget {
                        UNAVAILABLE
                    } else {
                        expected.as_str()
                    };
                    let mut card = host.cleaner_keyboard_scene();
                    let value = card_value(&card);
                    let vp = card.content_viewport;
                    assert!(
                        value.x >= vp.x
                            && value.y >= vp.y
                            && value.right() <= vp.right()
                            && value.bottom() <= vp.bottom()
                    );
                    card.cmds.retain(|cmd| {
                        matches!(
                            cmd, DrawCmd::Text { text, rect, rtl, wrap: false, .. }
                                if text == value_text && *rtl == over_budget
                                    && (rect.x - value.x).abs() < 0.01
                                    && (rect.y - value.y).abs() < 0.01
                                    && (rect.w - value.w).abs() < 0.01
                                    && (rect.h - value.h).abs() < 0.01
                        )
                    });
                    assert_eq!(card.cmds.len(), 1);
                    if *measure || over_budget {
                        assert_ordered_text_fits(
                            &card,
                            "Recovery finite card path summary / unavailable note",
                            &[(value_text, over_budget)],
                            false,
                        );
                    }
                    let entry = host.state.visible_undelete_entries().next().unwrap();
                    assert_eq!(entry.original_path.as_deref(), Some(raw.as_str()));
                    if over_budget {
                        assert!(host.state.recovery_recorded_text_for_entry(entry).is_none());
                        assert!(host.state.recovery_text_action(Open).is_none());
                    } else {
                        assert!(host
                            .state
                            .recovery_recorded_text_for_entry(entry)
                            .is_some_and(|binding| binding.matches(&id, raw)));
                        let open = UiAction::RecoveryRecordedText(
                            host.state.recovery_text_action(Open).unwrap(),
                        );
                        host.move_cleaner_keyboard_focus(false);
                        assert_eq!(host.keyboard_focus.as_ref(), Some(&open));
                        host.activate_cleaner_keyboard_focus(false);
                        assert!(
                            matches!(host.keyboard_focus.as_ref(), Some(UiAction::RecoveryRecordedText(a)) if a.command == Back)
                        );
                        let entry = host.state.visible_undelete_entries().next().unwrap();
                        let page = host
                            .state
                            .recovery_recorded_text_for_entry(entry)
                            .unwrap()
                            .displayed_page()
                            .unwrap();
                        if expected.ends_with('…') {
                            assert!(page.1 > 1);
                            assert!(!page.2.ends_with('…'));
                            assert_eq!(page.2, "W".repeat(80));
                        } else {
                            assert_eq!(&page.2, expected);
                        }
                        host.activate_cleaner_keyboard_focus(false); // Back
                        assert!(
                            matches!(host.keyboard_focus.as_ref(), Some(UiAction::RecoveryRecordedText(a)) if a.command == Open)
                        );
                        host.move_cleaner_keyboard_focus(true); // canonical Close
                        assert_eq!(host.keyboard_focus.as_ref(), Some(&preview));
                        assert_eq!(host.state.undelete_preview_return, anchor);
                        let restored = host.cleaner_keyboard_scene();
                        let value = card_value(&restored);
                        assert!(restored.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::Text { text, rect, rtl: false, wrap: false, .. }
                                if text == expected && (rect.y - value.y).abs() < 0.01
                        )));
                    }
                    host.activate_cleaner_keyboard_focus(false); // Close
                    assert!(host.state.undelete_preview_id.is_none());
                    assert!(host.state.undelete_preview_return.is_none());
                    assert_eq!(host.keyboard_focus.as_ref(), Some(&preview));
                    assert_eq!(host.state.selected_undelete_ids, selected);
                    let returned = host.cleaner_keyboard_scene();
                    let rect = returned.keyboard_target(&preview).unwrap().rect;
                    assert!((rect.y - original.y).abs() < 0.5);
                    assert!(returned.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::Text { text, rtl: false, wrap: false, .. } if text == expected
                    )));
                    let entry = host.state.visible_undelete_entries().next().unwrap();
                    assert_eq!(entry.original_path.as_deref(), Some(raw.as_str()));
                }
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            }
        }
    }

    #[test]
    fn compact_recorded_text_pages_fit_actual_preview_body_in_directwrite() {
        use crate::state::{UndeleteCategoryFilter, UndeleteSubTab};
        use RecoveryTextCommand::*;
        const NAME: &str = "recorded-reader-fixture.txt";

        let samples = [
            format!("{}TAIL", "W".repeat(80)),
            format!("{}TAIL", "界".repeat(80)),
            format!("{}TAIL", "🙂".repeat(40)),
            format!("relative\\{}ع\u{0651}TAIL", "x".repeat(79)),
            "ع\u{0651}\u{064e}TAIL".to_owned(),
            "ع\u{064e}\u{064e}TAIL".to_owned(),
            format!("ع{}\u{061c}\u{200e}\0TAIL", "\u{064e}".repeat(100)),
        ];
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_filter = UndeleteCategoryFilter::All;
        let report = state.undelete_report.as_mut().unwrap();
        report.files.truncate(1);
        report.files[0].name = NAME.into();
        let id = report.files[0].id.clone();
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for (w, h) in [(640.0, 460.0), (820.0, 560.0)] {
                for raw in &samples {
                    state.clear_undelete_preview();
                    state.set_current_scroll(0.0);
                    state.undelete_report.as_mut().unwrap().files[0].original_path =
                        Some(raw.clone());
                    assert!(state.toggle_undelete_preview(id.clone()));
                    let open = state.recovery_text_action(Open).unwrap();
                    assert!(state.apply_recovery_text_action(&open));
                    let initial = build_scene(&state, w, h, None, None);
                    state.set_current_scroll(initial.reveal_recovery_preview_card().unwrap());
                    loop {
                        let expected = state
                            .visible_undelete_entries()
                            .find(|entry| entry.id == id)
                            .and_then(|entry| state.recovery_recorded_text_for_entry(entry))
                            .unwrap()
                            .displayed_page()
                            .unwrap()
                            .2;
                        let mut scene = build_scene(&state, w, h, None, None);
                        let title = scene
                            .cmds
                            .iter()
                            .find_map(|cmd| match cmd {
                                DrawCmd::Text { text, rect, .. } if text == "المسار المسجّل" => {
                                    Some(*rect)
                                }
                                _ => None,
                            })
                            .unwrap();
                        let name = scene
                            .cmds
                            .iter()
                            .find_map(|cmd| match cmd {
                                DrawCmd::Text { text, rect, .. }
                                    if text == NAME
                                        && rect.y >= title.bottom()
                                        && rect.y <= title.bottom() + 32.0 =>
                                {
                                    Some(*rect)
                                }
                                _ => None,
                            })
                            .unwrap();
                        let body = Rect::new(name.x, name.y + 79.0, name.w, 97.0);
                        // Measure only the actual body run, not a sidebar/row collision.
                        scene.cmds.retain(|cmd| matches!(cmd,
                            DrawCmd::Text { text, rect, rtl: false, wrap: true, .. }
                                if text == &expected && (rect.x - body.x).abs() < 0.01
                                    && (rect.y - body.y).abs() < 0.01 && (rect.w - body.w).abs() < 0.01
                                    && (rect.h - body.h).abs() < 0.01
                        ));
                        assert_eq!(scene.cmds.len(), 1);
                        assert_ordered_text_fits(
                            &scene,
                            "Recovery recorded text bounded page body",
                            &[(&expected, false)],
                            true,
                        );
                        let Some(next) = state.recovery_text_action(Next) else {
                            break;
                        };
                        assert!(state.apply_recovery_text_action(&next));
                    }
                }
            }
        }
    }

    #[test]
    fn compact_recovery_pending_report_shows_frozen_scope_without_disabled_panel() {
        use crate::state::UndeleteSubTab;

        const EDITED: &str = r"D:\Edited";
        const SUBMITTED: &str = r"G:\نسخ\Q4";
        const SCAN: &str = "طلب فحص القرص للقراءة فقط قيد المعالجة";
        const SAVE: &str = "طلب حفظ الملفات المختارة قيد المعالجة";
        let pending_runs = |scene: &Scene, label: &str, scope: &str| {
            let (label_rect, wrap) = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: true,
                        wrap,
                        ..
                    } if text == label => Some((*rect, *wrap)),
                    _ => None,
                })
                .unwrap();
            let scope_rect = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: false,
                        wrap: scope_wrap,
                        ..
                    } if text == scope
                        && *scope_wrap == wrap
                        && (rect.y - label_rect.bottom() - 1.0).abs() < 0.01 =>
                    {
                        Some(*rect)
                    }
                    _ => None,
                })
                .unwrap();
            (label_rect, scope_rect, wrap)
        };

        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
                for has_report in [false, true] {
                    for saving in [false, true] {
                        let mut state = AppState::demo_preview("synthetic".into(), false);
                        state.tab = ActiveTab::Undelete;
                        state.undelete_subtab = UndeleteSubTab::Recovery;
                        state.theme = theme;
                        state.undelete_dest_dir = EDITED.into();
                        if !has_report {
                            state.undelete_report = None;
                        }
                        let selected = state.selected_undelete_ids.clone();
                        let (activity, label, scope) = if saving {
                            (
                                UndeleteActivity::Save {
                                    destination: SUBMITTED.into(),
                                    selected_source_letter: None,
                                },
                                SAVE,
                                SUBMITTED,
                            )
                        } else {
                            (
                                UndeleteActivity::Scan {
                                    source_drive: "C".into(),
                                },
                                SCAN,
                                "C:",
                            )
                        };
                        state.note_undelete_enqueue(activity, true);
                        let top = build_scene(&state, width, height, None, None);
                        let (_, scope_rect, _) = pending_runs(&top, label, scope);
                        state.set_current_scroll(
                            (scope_rect.bottom() + 8.0 - top.content_viewport.bottom())
                                .clamp(0.0, top.max_scroll),
                        );
                        let mut shown = build_scene(&state, width, height, None, None);
                        assert!(!shown.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::Text { text, .. }
                                if text == EDITED
                                    || text == "٣. اختار مجلد على قرص تاني"
                                    || text == "اختيار مجلد…"
                                    || text == "٤. المعاينة مش حفظ. حدّد المتاح."
                        )));
                        assert!(!shown.hits.iter().any(|hit| matches!(
                            hit.action,
                            UiAction::PickUndeleteFolder
                                | UiAction::QuickSetUndeleteDestDrive(_)
                                | UiAction::RunUndeleteRecover
                        )));
                        let (label_rect, scope_rect, wrap) = pending_runs(&shown, label, scope);
                        // The source pills can also say C:; measure the actual
                        // frozen scope run with its exact pending-body geometry.
                        shown.cmds.retain(|cmd| {
                            matches!(
                                cmd, DrawCmd::Text { text, rect, rtl, .. }
                                    if (text == label && *rtl && *rect == label_rect)
                                        || (text == scope && !*rtl && *rect == scope_rect)
                            )
                        });
                        assert_eq!(shown.cmds.len(), 2);
                        assert_ordered_text_fits(
                            &shown,
                            "Recovery pending frozen operation scope",
                            &[(label, true), (scope, false)],
                            wrap,
                        );
                        assert_eq!(state.selected_undelete_ids, selected);
                        assert_eq!(state.undelete_dest_dir, EDITED);
                        assert_eq!(state.scoped_undelete_report().is_some(), has_report);
                    }
                }
            }
        }
    }

    #[test]
    fn recovery_visible_pointer_preview_hands_first_forward_tab_to_local_open() {
        use crate::state::{UndeleteCategoryFilter, UndeleteSubTab};
        use std::sync::mpsc::{self, TryRecvError};
        use RecoveryTextCommand::*;

        let _com = init_com();
        for (w, h) in [(640.0, 460.0), (820.0, 560.0)] {
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let (_evt_tx, evt_rx) = mpsc::channel();
            let mut state = AppState::demo_preview("synthetic".into(), false);
            state.tab = ActiveTab::Undelete;
            state.undelete_subtab = UndeleteSubTab::Recovery;
            state.undelete_filter = UndeleteCategoryFilter::All;
            let report = state.undelete_report.as_mut().unwrap();
            let seed = report.files[0].clone();
            report.files = (0..40)
                .map(|i| {
                    let mut row = seed.clone();
                    row.id = format!("handoff-{i}");
                    row.name = "same-name.txt".into();
                    row.original_path = Some(format!("relative\\{}TAIL-{i}", "x".repeat(260)));
                    row
                })
                .collect();
            state.selected_undelete_ids.clear();
            state.selected_undelete_ids.insert("handoff-1".into());
            let selected = state.selected_undelete_ids.clone();
            let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
            host.width_dip = w;
            host.height_dip = h;
            let (_window, _ptr) = attach_synthetic_focus_window(&mut host);

            let id = "handoff-35";
            let initial = host.cleaner_keyboard_scene();
            host.state
                .set_current_scroll(initial.restore_recovery_preview_row(id, 120.0).unwrap());
            let preview = UiAction::ToggleUndeletePreview(id.into());
            let initial_opener = initial.keyboard_target(&preview).unwrap().rect;
            assert_eq!((initial_opener.w, initial_opener.h), (58.0, 28.0));
            assert!(initial.keyboard_activation(&preview, false).is_none());
            let (x, y) = stale_pointer_fixture_hit(&mut host, &preview);
            let clicked = host
                .matching_pointer_release(Some(preview), x, y)
                .expect("same current pointer opener");
            host.handle_action(clicked);
            assert!(host.keyboard_focus.is_none());
            let anchor = host.state.undelete_preview_return.clone();
            let preview_scroll = host.state.current_scroll();
            let open =
                UiAction::RecoveryRecordedText(host.state.recovery_text_action(Open).unwrap());
            let scene = host.cleaner_keyboard_scene();
            let target = scene.keyboard_target(&open).unwrap().rect;
            assert_eq!(target.intersect(scene.content_viewport), Some(target));
            assert_eq!(scene.reveal_keyboard_target(&open), Some(preview_scroll));

            // Backward Tab retains the old ordinary endpoint even with the
            // current, visible Open target. Reset to the pointer-opened state.
            let backward = scene
                .next_keyboard_target(None, true)
                .unwrap()
                .action
                .clone();
            host.move_cleaner_keyboard_focus(true);
            assert_eq!(host.keyboard_focus.as_ref(), Some(&backward));
            host.keyboard_focus = None;
            host.state.set_current_scroll(preview_scroll);

            host.move_cleaner_keyboard_focus(false);
            assert_eq!(host.keyboard_focus.as_ref(), Some(&open));
            assert_eq!(host.state.current_scroll(), preview_scroll);
            assert_eq!(host.state.undelete_preview_return, anchor);
            assert_eq!(host.state.undelete_preview_id.as_deref(), Some(id));
            assert_eq!(host.state.selected_undelete_ids, selected);
            assert!(host.state.recovery_text_action(Open).is_some());
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

            // Focus is not an activation, nor is a held Enter. A distinct
            // non-repeated Enter follows the existing local reader authority.
            host.activate_cleaner_keyboard_focus(true);
            assert!(host.state.recovery_text_action(Open).is_some());
            host.activate_cleaner_keyboard_focus(false);
            assert!(
                matches!(host.keyboard_focus.as_ref(), Some(UiAction::RecoveryRecordedText(a)) if a.command == Back)
            );
            assert!(host.state.recovery_text_action(Back).is_some());
            host.activate_cleaner_keyboard_focus(false);
            let fresh_open =
                UiAction::RecoveryRecordedText(host.state.recovery_text_action(Open).unwrap());
            assert_eq!(host.keyboard_focus.as_ref(), Some(&fresh_open));
            assert_eq!(host.state.undelete_preview_return, anchor);
            assert_eq!(host.state.selected_undelete_ids, selected);

            // A deliberate distant scroll must not pull the viewport back to
            // a hidden preview. With no ordinary focus, the old cycle wins.
            let far = host.cleaner_keyboard_scene().max_scroll;
            host.state.set_current_scroll(far);
            host.keyboard_focus = None;
            let away = host.cleaner_keyboard_scene();
            let hidden = away.keyboard_target(&fresh_open).unwrap().rect;
            assert_ne!(hidden.intersect(away.content_viewport), Some(hidden));
            let ordinary = away
                .next_keyboard_target(None, false)
                .unwrap()
                .action
                .clone();
            assert_ne!(ordinary, fresh_open);
            host.move_cleaner_keyboard_focus(false);
            assert_eq!(host.keyboard_focus.as_ref(), Some(&ordinary));
            assert_eq!(host.state.undelete_preview_return, anchor);
            assert_eq!(host.state.selected_undelete_ids, selected);

            // A replaced recorded value cannot inherit the old Open target.
            host.state.set_current_scroll(preview_scroll);
            host.keyboard_focus = None;
            host.state
                .undelete_report
                .as_mut()
                .unwrap()
                .files
                .iter_mut()
                .find(|entry| entry.id == id)
                .unwrap()
                .original_path = Some("changed-preview-value".into());
            assert!(host.state.recovery_text_action(Open).is_none());
            let stale = host.cleaner_keyboard_scene();
            assert!(stale.keyboard_target(&fresh_open).is_none());
            let ordinary = stale
                .next_keyboard_target(None, false)
                .unwrap()
                .action
                .clone();
            host.move_cleaner_keyboard_focus(false);
            assert_eq!(host.keyboard_focus.as_ref(), Some(&ordinary));
            assert_eq!(host.state.selected_undelete_ids, selected);
            assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        }
    }

    #[test]
    fn recovery_preview_page_keys_move_current_roving_focus_without_activation() {
        use crate::state::{UndeleteCategoryFilter, UndeleteSubTab, UNDELETE_VISIBLE_CAP};
        use fadda_undelete::Recoverability;
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let action = |i: usize| UiAction::ToggleUndeletePreview(format!("page-focus-{i:03}"));
        let first = action(0);
        let last = action(UNDELETE_VISIBLE_CAP - 1);
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for (width, height, step) in [(640.0, 460.0, 5usize), (820.0, 560.0, 9usize)] {
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (_evt_tx, evt_rx) = mpsc::channel();
                let mut state = AppState::demo_preview("synthetic".into(), false);
                state.tab = ActiveTab::Undelete;
                state.undelete_subtab = UndeleteSubTab::Recovery;
                state.undelete_filter = UndeleteCategoryFilter::All;
                state.theme = theme;
                let report = state.undelete_report.as_mut().unwrap();
                let seed = report.files[0].clone();
                report.files = (0..=UNDELETE_VISIBLE_CAP)
                    .map(|i| {
                        let mut entry = seed.clone();
                        entry.id = format!("page-focus-{i:03}");
                        entry.name = "same-name.txt".into();
                        entry.recoverability = Recoverability::Recoverable;
                        entry.source_drive = "C".into();
                        entry
                    })
                    .collect();
                state.selected_undelete_ids.clear();
                state.selected_undelete_ids.insert("page-focus-000".into());
                let selected = state.selected_undelete_ids.clone();
                let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
                let (_window, ptr) = attach_synthetic_focus_window(&mut host);
                host.width_dip = width;
                host.height_dip = height;
                let key = |vk: u16| unsafe {
                    wnd_proc((*ptr).hwnd, WM_KEYDOWN, WPARAM(vk as usize), LPARAM(0));
                };

                let scene = host.cleaner_keyboard_scene();
                assert!(scene
                    .keyboard_target(&action(UNDELETE_VISIBLE_CAP))
                    .is_none());
                host.focus_cleaner_target(&scene, &first);
                key(VK_PRIOR.0);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&first));
                key(VK_NEXT.0);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&action(step)));
                let shown = host.cleaner_keyboard_scene();
                assert_eq!(
                    shown.keyboard_activation(&action(step), false),
                    Some(action(step))
                );
                key(VK_NEXT.0);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&action(step * 2)));
                key(VK_PRIOR.0);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&action(step)));
                key(VK_DOWN.0);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&action(step + 1)));
                assert!(host.state.undelete_preview_id.is_none());
                assert_eq!(host.state.selected_undelete_ids, selected);

                let scene = host.cleaner_keyboard_scene();
                host.focus_cleaner_target(&scene, &action(UNDELETE_VISIBLE_CAP - 2));
                key(VK_NEXT.0);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&last));
                key(VK_NEXT.0);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&last));
                key(VK_PRIOR.0);
                assert_eq!(
                    host.keyboard_focus.as_ref(),
                    Some(&action(UNDELETE_VISIBLE_CAP - 1 - step))
                );
                assert!(host.state.undelete_preview_id.is_none());

                // Explicit local Enter opens one card. Page navigation moves
                // focus only, leaving that preview bound to its original row.
                let scene = host.cleaner_keyboard_scene();
                let opened = action(120);
                host.focus_cleaner_target(&scene, &opened);
                host.activate_cleaner_keyboard_focus(false);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&opened));
                assert_eq!(
                    host.state.undelete_preview_id.as_deref(),
                    Some("page-focus-120")
                );
                let anchor = host.state.undelete_preview_return.clone();
                let card = host.cleaner_keyboard_scene();
                assert_eq!(card.keyboard_target(&opened).unwrap().rect.w, 74.0);
                key(VK_NEXT.0);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&action(120 + step)));
                assert_eq!(
                    host.state.undelete_preview_id.as_deref(),
                    Some("page-focus-120")
                );
                assert_eq!(host.state.undelete_preview_return, anchor);
                key(VK_PRIOR.0);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&opened));
                assert_eq!(
                    host.state.undelete_preview_id.as_deref(),
                    Some("page-focus-120")
                );
                host.activate_cleaner_keyboard_focus(false); // explicit local Close
                assert!(host.state.undelete_preview_id.is_none());
                assert_eq!(host.state.selected_undelete_ids, selected);

                // Stale pending/route positions consume the key and retire,
                // without jumping the inactive viewport or dispatching work.
                let scene = host.cleaner_keyboard_scene();
                host.focus_cleaner_target(&scene, &first);
                host.state.note_undelete_enqueue(
                    UndeleteActivity::Scan {
                        source_drive: "C".into(),
                    },
                    true,
                );
                let scroll = host.state.current_scroll();
                key(VK_NEXT.0);
                assert!(host.keyboard_focus.is_none());
                assert_eq!(host.state.current_scroll(), scroll);
                assert_eq!(host.state.selected_undelete_ids, selected);
                host.state.undelete_activity = None;
                host.keyboard_focus = Some(first.clone());
                host.state.undelete_subtab = UndeleteSubTab::Protection;
                let scroll = host.state.current_scroll();
                key(VK_PRIOR.0);
                assert!(host.keyboard_focus.is_none());
                assert_eq!(host.state.current_scroll(), scroll);
                host.state.undelete_subtab = UndeleteSubTab::Recovery;

                // Outside the Preview group, the original 240-DIP scroll
                // gesture and ordinary focus behavior are still in force.
                let ordinary = UiAction::RunUndeleteQuick;
                let scene = host.cleaner_keyboard_scene();
                host.focus_cleaner_target(&scene, &ordinary);
                host.state.set_current_scroll(0.0);
                let drawn = host.prepare_paint_scene();
                let max = drawn.max_scroll;
                host.publish_pointer_scene(Some(drawn));
                key(VK_NEXT.0);
                assert_eq!(host.state.current_scroll(), 240.0f32.min(max));
                assert_eq!(host.keyboard_focus.as_ref(), Some(&ordinary));
                key(VK_PRIOR.0);
                assert_eq!(host.state.current_scroll(), 0.0);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&ordinary));
                assert_eq!(host.state.selected_undelete_ids, selected);
                assert!(host.state.undelete_preview_id.is_none());
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            }
        }
    }

    #[test]
    fn recovery_preview_roving_group_uses_current_local_hits_and_retires_scope() {
        use crate::state::{UndeleteCategoryFilter, UndeleteSubTab, UNDELETE_VISIBLE_CAP};
        use fadda_undelete::{PayloadLocation, Recoverability};
        use std::sync::mpsc::{self, TryRecvError};
        use RecoveryTextCommand::*;

        let _com = init_com();
        let action = |index: usize| UiAction::ToggleUndeletePreview(format!("roving-{index:03}"));
        let first = action(0);
        let second = action(1);
        let last = action(UNDELETE_VISIBLE_CAP - 1);
        let picker = UiAction::PickUndeleteFolder;

        for theme in [
            crate::state::ThemeMode::Light,
            crate::state::ThemeMode::Dark,
        ] {
            for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (evt_tx, evt_rx) = mpsc::channel();
                let mut state = AppState::demo_preview("synthetic".into(), false);
                state.tab = ActiveTab::Undelete;
                state.undelete_subtab = UndeleteSubTab::Recovery;
                state.undelete_filter = UndeleteCategoryFilter::All;
                state.undelete_source_drive = "C".into();
                state.theme = theme;
                let report = state.undelete_report.as_mut().unwrap();
                report.drive_letter = "C".into();
                let seed = report.files[0].clone();
                let row = |i: usize| {
                    let mut entry = seed.clone();
                    entry.id = format!("roving-{i:03}");
                    entry.name = "same-name.txt".into();
                    entry.source_drive = "C".into();
                    entry.category = "Documents".into();
                    entry.recoverability = Recoverability::Recoverable;
                    entry.payload = PayloadLocation::Missing;
                    entry.original_path = Some(format!("relative\\{}TAIL-{i}", "x".repeat(260)));
                    entry
                };
                let mut foreign = row(UNDELETE_VISIBLE_CAP + 2);
                foreign.source_drive = "Z".into();
                let mut rejected = row(UNDELETE_VISIBLE_CAP + 3);
                rejected.recoverability = Recoverability::Unrecoverable;
                let mut duplicate = row(0);
                duplicate.name = "different occurrence of same ID".into();
                report.files = vec![foreign, rejected, row(0), duplicate];
                report.files.extend((1..UNDELETE_VISIBLE_CAP + 2).map(row));
                state.selected_undelete_ids.clear();
                state.selected_undelete_ids.insert("roving-000".into());
                let selected = state.selected_undelete_ids.clone();
                let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
                let (_window, ptr) = attach_synthetic_focus_window(&mut host);
                host.width_dip = width;
                host.height_dip = height;

                let scene = host.cleaner_keyboard_scene();
                assert!(scene.keyboard_target(&last).is_some());
                for hidden in UNDELETE_VISIBLE_CAP..UNDELETE_VISIBLE_CAP + 4 {
                    assert!(scene.keyboard_target(&action(hidden)).is_none());
                }
                assert_eq!(
                    scene
                        .step_recovery_preview_target(&first, false)
                        .unwrap()
                        .action,
                    second
                );
                let first_ordinary = scene
                    .next_keyboard_target(None, false)
                    .unwrap()
                    .action
                    .clone();
                assert_eq!(
                    scene
                        .next_keyboard_target(Some(&picker), false)
                        .unwrap()
                        .action,
                    first_ordinary
                );
                assert!(scene
                    .keyboard_target(&UiAction::ToggleUndeleteSelect("roving-001".into()))
                    .is_none());
                assert!(scene
                    .keyboard_target(&UiAction::ToggleUndeleteSelectAll)
                    .is_none());
                assert!(scene
                    .keyboard_target(&UiAction::RunUndeleteRecover)
                    .is_none());

                // Enter one logical group from the ordinary wrap. Up/down
                // changes only the focused Preview button, not selection/card.
                host.focus_cleaner_target(&scene, &picker);
                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&first));
                assert!(host.step_recovery_preview_focus(true));
                assert_eq!(host.keyboard_focus.as_ref(), Some(&first));
                unsafe {
                    wnd_proc(
                        (*ptr).hwnd,
                        WM_KEYDOWN,
                        WPARAM(VK_DOWN.0 as usize),
                        LPARAM(0),
                    );
                }
                assert_eq!(host.keyboard_focus.as_ref(), Some(&second));
                assert!(host.state.undelete_preview_id.is_none());
                assert_eq!(host.state.selected_undelete_ids, selected);

                let shown = host.cleaner_keyboard_scene();
                let opener = shown.keyboard_target(&second).unwrap().rect;
                assert_eq!((opener.w, opener.h), (58.0, 28.0));
                assert_eq!(
                    shown.keyboard_activation(&second, false),
                    Some(second.clone())
                );
                assert_eq!(
                    shown.hit_test(opener.x + opener.w * 0.5, opener.y + opener.h * 0.5),
                    Some(&second)
                );
                assert!(matches!(
                    shown.keyboard_focus_overlay(&second, theme),
                    Some(DrawCmd::StrokeRoundedRect { rect, .. }) if rect == opener
                ));
                host.activate_cleaner_keyboard_focus(true);
                assert!(host.state.undelete_preview_id.is_none());
                host.state.set_current_scroll(0.0);
                let hidden = host.cleaner_keyboard_scene();
                assert!(hidden.keyboard_activation(&second, false).is_none());
                assert!(hidden.keyboard_focus_overlay(&second, theme).is_none());
                host.activate_cleaner_keyboard_focus(false); // reveal only
                assert!(host.state.undelete_preview_id.is_none());
                let original = host
                    .cleaner_keyboard_scene()
                    .keyboard_target(&second)
                    .unwrap()
                    .rect;
                host.activate_cleaner_keyboard_focus(false);
                assert_eq!(
                    host.state.undelete_preview_id.as_deref(),
                    Some("roving-001")
                );
                assert_eq!(host.keyboard_focus.as_ref(), Some(&second));
                let opened = host.cleaner_keyboard_scene();
                let close = opened.keyboard_target(&second).unwrap().rect;
                assert_eq!((close.w, close.h), (74.0, 26.0));
                assert_eq!(
                    opened.keyboard_activation(&second, false),
                    Some(second.clone())
                );
                let anchor = host.state.undelete_preview_return.clone();
                assert_eq!(host.state.selected_undelete_ids, selected);

                // A canonical card Close is one group stop. Tab leads into
                // the existing current recorded-text reader, not a checkbox.
                let open =
                    UiAction::RecoveryRecordedText(host.state.recovery_text_action(Open).unwrap());
                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&open));
                host.activate_cleaner_keyboard_focus(false);
                assert!(
                    matches!(host.keyboard_focus.as_ref(), Some(UiAction::RecoveryRecordedText(a)) if a.command == Back)
                );
                unsafe {
                    wnd_proc(
                        (*ptr).hwnd,
                        WM_KEYDOWN,
                        WPARAM(VK_ESCAPE.0 as usize),
                        LPARAM(0),
                    );
                }
                assert!(
                    matches!(host.keyboard_focus.as_ref(), Some(UiAction::RecoveryRecordedText(a)) if a.command == Open)
                );
                assert_eq!(host.state.undelete_preview_return, anchor);
                host.move_cleaner_keyboard_focus(true);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&second));
                host.activate_cleaner_keyboard_focus(false);
                assert!(host.state.undelete_preview_id.is_none());
                assert!(host.state.undelete_preview_return.is_none());
                assert_eq!(host.keyboard_focus.as_ref(), Some(&second));
                let returned = host
                    .cleaner_keyboard_scene()
                    .keyboard_target(&second)
                    .unwrap()
                    .rect;
                assert!((returned.y - original.y).abs() < 0.5);
                assert_eq!(host.state.selected_undelete_ids, selected);

                // One Tab leaves the group. Reverse wrap reaches the final
                // capped row, with no extra stop for the duplicate identifier.
                host.move_cleaner_keyboard_focus(true);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&picker));
                let scene = host.cleaner_keyboard_scene();
                host.focus_cleaner_target(&scene, &first_ordinary);
                host.move_cleaner_keyboard_focus(true);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&last));
                assert!(host.step_recovery_preview_focus(false));
                assert_eq!(host.keyboard_focus.as_ref(), Some(&last));
                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&first_ordinary));
                assert_eq!(host.state.selected_undelete_ids, selected);

                let scene = host.cleaner_keyboard_scene();
                host.focus_cleaner_target(&scene, &second);
                host.handle_action(UiAction::SetUndeleteFilter(
                    UndeleteCategoryFilter::Documents,
                ));
                assert!(host.keyboard_focus.is_none());
                assert!(host
                    .cleaner_keyboard_scene()
                    .keyboard_target(&second)
                    .is_some());
                host.activate_cleaner_keyboard_focus(false);
                assert!(host.state.undelete_preview_id.is_none());
                // Filter changes preserve their pre-existing selection policy.
                assert!(host.state.selected_undelete_ids.is_empty());

                let scene = host.cleaner_keyboard_scene();
                host.focus_cleaner_target(&scene, &second);
                host.handle_action(UiAction::SetUndeleteSubTab(UndeleteSubTab::Protection));
                assert!(host.keyboard_focus.is_none());
                assert!(host
                    .cleaner_keyboard_scene()
                    .keyboard_target(&second)
                    .is_none());
                host.handle_action(UiAction::SetUndeleteSubTab(UndeleteSubTab::Recovery));

                let scene = host.cleaner_keyboard_scene();
                host.focus_cleaner_target(&scene, &second);
                host.state.note_undelete_enqueue(
                    UndeleteActivity::Scan {
                        source_drive: "C".into(),
                    },
                    true,
                );
                assert!(host
                    .cleaner_keyboard_scene()
                    .keyboard_target(&second)
                    .is_none());
                host.activate_cleaner_keyboard_focus(false);
                assert!(host.keyboard_focus.is_none());
                assert!(host.state.undelete_preview_id.is_none());

                // A held same-ID logical focus must not revive across the
                // accepted typed scan replacement, even if the ID still exists.
                let mut replacement = host.state.undelete_report.as_ref().unwrap().clone();
                replacement
                    .files
                    .iter_mut()
                    .find(|entry| entry.id == "roving-001")
                    .unwrap()
                    .name = "replacement".into();
                host.keyboard_focus = Some(second.clone());
                evt_tx
                    .send(DesktopWorkerMessage::Event {
                        event: Box::new(WorkerEvent::UndeleteScanned(Ok(replacement))),
                        archive_written_prefix: None,
                        archive_stop_evidence: None,
                        analyze_ready_at: None,
                    })
                    .unwrap();
                host.poll_worker();
                assert!(host.keyboard_focus.is_none());
                assert!(host
                    .cleaner_keyboard_scene()
                    .keyboard_target(&second)
                    .is_some());
                host.activate_cleaner_keyboard_focus(false);
                assert!(host.state.undelete_preview_id.is_none());

                // A different busy activity keeps existing pointer presentation,
                // but contributes no local keyboard group or activation.
                host.state.undelete_activity = Some(UndeleteActivity::DiskHealth);
                assert!(host
                    .cleaner_keyboard_scene()
                    .keyboard_target(&second)
                    .is_none());
                host.keyboard_focus = Some(second.clone());
                assert!(host.step_recovery_preview_focus(false));
                assert!(host.keyboard_focus.is_none());
                host.state.undelete_activity = None;
                host.state.undelete_report.as_mut().unwrap().drive_letter = "Z".into();
                assert!(host
                    .cleaner_keyboard_scene()
                    .keyboard_target(&second)
                    .is_none());
                host.state.undelete_report = None;
                host.keyboard_focus = Some(second.clone());
                host.activate_cleaner_keyboard_focus(false);
                assert!(host.keyboard_focus.is_none());
                assert!(host.state.undelete_preview_id.is_none());
                assert!(host.state.selected_undelete_ids.is_empty());
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            }
        }
    }

    #[test]
    fn recovery_recorded_reader_local_keyboard_exit_preserves_original_preview_return() {
        use crate::state::{UndeleteCategoryFilter, UndeleteSubTab};
        use std::sync::mpsc::{self, TryRecvError};
        use RecoveryTextCommand::*;

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_filter = UndeleteCategoryFilter::All;
        let report = state.undelete_report.as_mut().unwrap();
        let seed = report.files[0].clone();
        report.files = (0..40)
            .map(|i| {
                let mut row = seed.clone();
                row.id = format!("reader-{i}");
                row.name = "same-name.txt".into();
                row.original_path = Some(format!("relative\\{}TAIL-{i}", "x".repeat(260)));
                row
            })
            .collect();
        state.selected_undelete_ids.clear();
        state.selected_undelete_ids.insert("reader-1".into());
        let selected = state.selected_undelete_ids.clone();
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        let (_window, ptr) = attach_synthetic_focus_window(&mut host);
        for (w, h) in [(640.0, 460.0), (820.0, 560.0)] {
            host.width_dip = w;
            host.height_dip = h;
            let id = "reader-35";
            let initial = host.cleaner_keyboard_scene();
            host.state
                .set_current_scroll(initial.restore_recovery_preview_row(id, 120.0).unwrap());
            let preview = UiAction::ToggleUndeletePreview(id.into());
            let original = host
                .cleaner_keyboard_scene()
                .hits
                .iter()
                .find(|hit| hit.action == preview)
                .unwrap()
                .rect;
            host.handle_action(preview.clone());
            let anchor = host.state.undelete_preview_return.clone();
            let open =
                UiAction::RecoveryRecordedText(host.state.recovery_text_action(Open).unwrap());
            let scene = host.cleaner_keyboard_scene();
            host.focus_cleaner_target(&scene, &open);
            host.activate_cleaner_keyboard_focus(false);
            assert!(
                matches!(host.keyboard_focus.as_ref(), Some(UiAction::RecoveryRecordedText(a)) if a.command == Back)
            );
            let next =
                UiAction::RecoveryRecordedText(host.state.recovery_text_action(Next).unwrap());
            let scene = host.cleaner_keyboard_scene();
            host.focus_cleaner_target(&scene, &next);
            host.activate_cleaner_keyboard_focus(false);
            assert!(
                matches!(host.keyboard_focus.as_ref(), Some(UiAction::RecoveryRecordedText(a)) if a.command == Next)
            );
            let focus = host.keyboard_focus.clone();
            host.handle_action(next); // same page action can no longer activate
            assert_eq!(host.keyboard_focus, focus);
            assert_eq!(host.state.undelete_preview_return, anchor);
            assert_eq!(host.state.selected_undelete_ids, selected);

            // Page boundaries retain a fresh, reachable page control instead
            // of focusing the exit. These transitions never change selection.
            let activate_page = |host: &mut WindowHost,
                                 command: RecoveryTextCommand,
                                 expected: RecoveryTextCommand| {
                let action = UiAction::RecoveryRecordedText(
                    host.state.recovery_text_action(command).unwrap(),
                );
                let scene = host.cleaner_keyboard_scene();
                host.focus_cleaner_target(&scene, &action);
                host.activate_cleaner_keyboard_focus(false);
                let Some(UiAction::RecoveryRecordedText(focus)) = host.keyboard_focus.as_ref()
                else {
                    panic!("expected current local page focus");
                };
                assert_eq!(focus.command, expected);
                assert!(host.state.can_recovery_text_action(focus));
                assert!(host
                    .cleaner_keyboard_scene()
                    .keyboard_target(&UiAction::RecoveryRecordedText(focus.clone()))
                    .is_some());
                action
            };
            let stale_last = activate_page(&mut host, Last, Previous);
            assert!(host.state.recovery_text_action(Next).is_none());
            let focus = host.keyboard_focus.clone();
            host.handle_action(stale_last);
            assert_eq!(host.keyboard_focus, focus);

            activate_page(&mut host, Previous, Previous);
            activate_page(&mut host, Next, Previous);
            assert!(host.state.recovery_text_action(Next).is_none());

            activate_page(&mut host, First, Next);
            assert!(host.state.recovery_text_action(Previous).is_none());
            activate_page(&mut host, Next, Next);
            activate_page(&mut host, Previous, Next);
            assert!(host.state.recovery_text_action(Previous).is_none());
            assert_eq!(host.state.undelete_preview_return, anchor);
            assert_eq!(host.state.selected_undelete_ids, selected);
            unsafe {
                wnd_proc(
                    (*ptr).hwnd,
                    WM_KEYDOWN,
                    WPARAM(VK_ESCAPE.0 as usize),
                    LPARAM(0),
                );
            }
            assert!(
                matches!(host.keyboard_focus.as_ref(), Some(UiAction::RecoveryRecordedText(a)) if a.command == Open)
            );
            assert_eq!(host.state.undelete_preview_return, anchor);
            host.handle_action(preview.clone());
            let returned = host
                .cleaner_keyboard_scene()
                .hits
                .iter()
                .find(|hit| hit.action == preview)
                .unwrap()
                .rect;
            assert!((returned.y - original.y).abs() < 0.5);
            assert!(host.state.undelete_preview_id.is_none());
            assert!(host.keyboard_focus.is_none());
            assert_eq!(host.state.selected_undelete_ids, selected);
        }
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn compact_recovery_preview_identity_fits_and_remains_read_only_in_directwrite() {
        use crate::state::{UndeleteCategoryFilter, UndeleteSubTab, UNDELETE_VISIBLE_CAP};

        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_source_drive = "C".into();
        state.undelete_filter = UndeleteCategoryFilter::All;
        let report = state.undelete_report.as_mut().unwrap();
        let seed = report.files[0].clone();
        report.files = (0..UNDELETE_VISIBLE_CAP)
            .map(|i| {
                let mut entry = seed.clone();
                entry.id = format!("review-{i}");
                entry.size_bytes = u64::MAX;
                entry
            })
            .collect();
        let id = format!("review-{}", UNDELETE_VISIBLE_CAP - 1);
        state.undelete_preview_id = Some(id.clone());
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for (w, h) in [(640.0, 460.0), (820.0, 560.0)] {
                for selected in [false, true] {
                    state.selected_undelete_ids.clear();
                    if selected {
                        state.selected_undelete_ids.insert(id.clone());
                    }
                    let snapshot = state.selected_undelete_ids.clone();
                    state.set_current_scroll(0.0);
                    let initial = build_scene(&state, w, h, None, None);
                    state.set_current_scroll(initial.reveal_recovery_preview_card().unwrap());
                    let scene = build_scene(&state, w, h, None, None);
                    let selection = if selected {
                        "ضمن الاختيار الحالي"
                    } else {
                        "مش ضمن الاختيار الحالي"
                    };
                    assert_ordered_text_fits(
                        &scene,
                        "Recovery preview identity labels",
                        &[
                            ("الموضع ضمن المعروض", true),
                            ("الحجم المسجّل (بايت)", true),
                            (selection, true),
                        ],
                        false,
                    );
                    assert_ordered_text_fits(
                        &scene,
                        "Recovery preview identity exact values",
                        &[("250/250", false), ("18446744073709551615", false)],
                        false,
                    );
                    assert_eq!(state.selected_undelete_ids, snapshot);
                }
            }
        }
    }

    #[test]
    fn native_data_rescue_evidence_reading_focus_never_dispatches_work() {
        use crate::state::{archive_test_drive, TransferSubTab};
        use fadda_mover::OfflineProfileEntry;
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        for (width, height) in [
            (640.0, 460.0),
            (787.0, 460.0),
            (788.0, 460.0),
            (820.0, 560.0),
        ] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let (evt_tx, evt_rx) = mpsc::channel();
                let mut state = AppState::new("synthetic".into(), false, false, false);
                state.tab = ActiveTab::Transfer;
                state.transfer_subtab = TransferSubTab::DataRescue;
                state.transfer_loaded = true;
                state.apply_drives(
                    ["C", "D", "E", "G", "H"]
                        .into_iter()
                        .map(archive_test_drive)
                        .collect(),
                    false,
                );
                state.rescue_source_drive = "E".into();
                state.theme = theme;
                state.offline_profiles = (0u64..12)
                    .map(|i| {
                        let n = if i == 2 { 1 } else { i };
                        let drive = if n == 0 { "D" } else { "E" };
                        let user = format!("أحمد-{n}");
                        OfflineProfileEntry {
                            id: format!("profile-{n}"),
                            drive_letter: drive.into(),
                            username: user.clone(),
                            folder_label_ar: format!("{user} / المستندات"),
                            source_path: PathBuf::from(format!(r"{drive}:\Users\{user}\Documents")),
                            size_bytes: 4096 + n,
                            file_count: 1 + n,
                        }
                    })
                    .collect();
                let snapshot = |state: &AppState| {
                    state
                        .offline_profiles
                        .iter()
                        .map(|entry| {
                            (
                                entry.id.clone(),
                                entry.source_path.as_os_str().to_os_string(),
                                entry.size_bytes,
                                entry.file_count,
                            )
                        })
                        .collect::<Vec<_>>()
                };
                let original = snapshot(&state);
                let copy = UiAction::RescueOfflineProfile(1);
                let stale_copy = UiAction::RescueOfflineProfile(0);
                let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
                let (window, _ptr) = attach_synthetic_focus_window(&mut host);
                host.width_dip = width;
                host.height_dip = height;

                let initial = host.cleaner_keyboard_scene();
                let first = initial.rescue_evidence_edge(false).unwrap().clone();
                let last = initial.rescue_evidence_edge(true).unwrap().clone();
                let second = initial.step_rescue_evidence(&first, false).unwrap().clone();
                assert_ne!(
                    first, second,
                    "ordinal distinguishes duplicate evidence rows"
                );
                let mut count = 1;
                let mut current = &first;
                while let Some(next) = initial.step_rescue_evidence(current, false) {
                    if next == current {
                        break;
                    }
                    count += 1;
                    current = next;
                }
                assert_eq!(
                    count, 11,
                    "only the selected mounted source has reading focus"
                );
                assert_eq!(current, &last);
                assert_eq!(initial.step_rescue_evidence(&first, true), Some(&first));
                assert_eq!(initial.step_rescue_evidence(&last, false), Some(&last));
                assert!(initial.keyboard_target(&copy).is_none());
                assert!(initial.keyboard_target(&stale_copy).is_none());
                assert!(initial
                    .keyboard_target(&UiAction::ScanOfflineDrive)
                    .is_none());
                assert!(initial
                    .keyboard_target(&UiAction::SelectRescueSourceDrive("D".into()))
                    .is_none());
                assert!(initial.smart_evidence_edge(false).is_none());
                assert!(initial.tree_evidence_edge(false).is_none());

                let ordinary_first = initial
                    .next_keyboard_target(None, false)
                    .unwrap()
                    .action
                    .clone();
                let ordinary_last = initial
                    .next_keyboard_target(None, true)
                    .unwrap()
                    .action
                    .clone();
                host.keyboard_focus = Some(ordinary_last.clone());
                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.rescue_evidence_focus.as_ref(), Some(&first));
                assert!(host.keyboard_focus.is_none());
                let base = host.cleaner_keyboard_scene();
                let row = base.rescue_evidence_rect(&first).unwrap();
                let row_height = if width < 788.0 { 116.0 } else { 62.0 };
                assert_eq!(row.h, row_height + 54.0);
                assert_eq!(base.content_viewport.intersect(row), Some(row));
                assert_eq!(base.hit_test(row.x + 30.0, row.y + 20.0), Some(&copy));
                let painted = host.prepare_paint_scene();
                let hit_map = |scene: &Scene| {
                    scene
                        .hits
                        .iter()
                        .map(|hit| (hit.action.clone(), hit.rect))
                        .collect::<Vec<_>>()
                };
                assert_eq!(hit_map(&base), hit_map(&painted));
                assert_eq!(base.content_height, painted.content_height);
                assert_eq!(base.cmds.len() + 3, painted.cmds.len());
                assert!(matches!(
                    painted.cmds.get(painted.cmds.len() - 2),
                    Some(DrawCmd::StrokeRoundedRect { rect, width, .. })
                        if *rect == Rect::new(row.x + 1.0, row.y + 1.0, row.w - 2.0, row.h - 2.0)
                            && *width == 2.0
                ));
                for vk in [VK_RETURN.0, VK_SPACE.0] {
                    for repeat in [0, 1 << 30] {
                        unsafe {
                            wnd_proc(window.0, WM_KEYDOWN, WPARAM(vk as usize), LPARAM(repeat));
                        }
                    }
                }
                assert_eq!(host.rescue_evidence_focus.as_ref(), Some(&first));
                assert!(host.step_rescue_evidence_focus(true));
                assert_eq!(host.rescue_evidence_focus.as_ref(), Some(&first));
                unsafe {
                    wnd_proc(window.0, WM_KEYDOWN, WPARAM(VK_DOWN.0 as usize), LPARAM(0));
                }
                assert_eq!(host.rescue_evidence_focus.as_ref(), Some(&second));
                assert_eq!(snapshot(&host.state), original);
                assert_eq!(host.state.rescue_source_drive, "E");
                assert!(!host.state.transfer_busy);
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));

                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&ordinary_first));
                assert!(host.rescue_evidence_focus.is_none());
                host.move_cleaner_keyboard_focus(true);
                assert_eq!(host.rescue_evidence_focus.as_ref(), Some(&last));
                assert!(host.step_rescue_evidence_focus(false));
                let bottom = host.cleaner_keyboard_scene();
                let row = bottom.rescue_evidence_rect(&last).unwrap();
                assert_eq!(row.h, row_height + 54.0);
                assert_eq!(bottom.content_viewport.intersect(row), Some(row));
                host.move_cleaner_keyboard_focus(true);
                assert_eq!(host.keyboard_focus.as_ref(), Some(&ordinary_last));
                assert!(host.rescue_evidence_focus.is_none());

                // A valid recorded source is readable even with no displayed G.
                host.move_cleaner_keyboard_focus(false);
                assert_eq!(host.rescue_evidence_focus.as_ref(), Some(&first));
                let drives = host.state.drives.clone();
                host.state.drives.retain(|drive| drive.letter != "G");
                host.activate_cleaner_keyboard_focus(false);
                assert!(host.rescue_evidence_focus.is_none());
                let no_g = host.cleaner_keyboard_scene();
                let no_g_key = no_g.rescue_evidence_edge(false).unwrap().clone();
                assert_ne!(no_g_key, first, "the displayed preview was retired");
                host.focus_rescue_evidence(&no_g, &no_g_key);
                let no_g = host.cleaner_keyboard_scene();
                let row = no_g.rescue_evidence_rect(&no_g_key).unwrap();
                assert_eq!(row.h, row_height);
                assert_eq!(no_g.content_viewport.intersect(row), Some(row));
                assert_eq!(no_g.hit_test(row.x + 30.0, row.y + 20.0), None);
                host.activate_cleaner_keyboard_focus(false);
                host.activate_cleaner_keyboard_focus(true);
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
                host.state.drives = drives;
                host.prepare_paint_scene();
                assert!(host.rescue_evidence_focus.is_none());

                // Current row identity and mount/scope gates are checked anew.
                let fresh = host.cleaner_keyboard_scene();
                host.focus_rescue_evidence(&fresh, &first);
                host.state.offline_profiles[1].size_bytes += 1;
                host.activate_cleaner_keyboard_focus(false);
                assert!(host.rescue_evidence_focus.is_none());
                host.state.offline_profiles[1].size_bytes -= 1;
                let fresh = host.cleaner_keyboard_scene();
                host.focus_rescue_evidence(&fresh, &first);
                host.state.rescue_source_drive = "D".into();
                host.activate_cleaner_keyboard_focus(true);
                assert!(host.rescue_evidence_focus.is_none());
                let changed = host.cleaner_keyboard_scene();
                assert!(changed.rescue_evidence_edge(false).is_some());
                assert_eq!(
                    changed.rescue_evidence_edge(false),
                    changed.rescue_evidence_edge(true)
                );
                host.state.rescue_source_drive = "E".into();
                let fresh = host.cleaner_keyboard_scene();
                host.focus_rescue_evidence(&fresh, &first);
                host.state.transfer_busy = true;
                assert!(host
                    .cleaner_keyboard_scene()
                    .rescue_evidence_edge(false)
                    .is_none());
                assert!(host.step_rescue_evidence_focus(false));
                assert!(host.rescue_evidence_focus.is_none());
                host.state.transfer_busy = false;
                let drives = host.state.drives.clone();
                host.state.drives.retain(|drive| drive.letter != "E");
                assert!(host
                    .cleaner_keyboard_scene()
                    .rescue_evidence_edge(false)
                    .is_none());
                host.state.drives = drives;

                // Even an identical synthetic replacement retires the reading position.
                let fresh = host.cleaner_keyboard_scene();
                host.focus_rescue_evidence(&fresh, &first);
                evt_tx
                    .send(DesktopWorkerMessage::Event {
                        event: Box::new(WorkerEvent::OfflineDriveScanned(
                            host.state.offline_profiles.clone(),
                        )),
                        archive_written_prefix: None,
                        archive_stop_evidence: None,
                        analyze_ready_at: None,
                    })
                    .unwrap();
                host.poll_worker();
                assert!(host.rescue_evidence_focus.is_none());
                assert_eq!(snapshot(&host.state), original);

                let fresh = host.cleaner_keyboard_scene();
                host.focus_rescue_evidence(&fresh, &first);
                host.publish_pointer_scene(None);
                assert!(host.rescue_evidence_focus.is_none());
                let fresh = host.cleaner_keyboard_scene();
                host.focus_rescue_evidence(&fresh, &first);
                let drawn = host.prepare_paint_scene();
                host.publish_pointer_scene(Some(drawn));
                host.scroll_by(48.0);
                assert!(host.rescue_evidence_focus.is_none());
                let fresh = host.cleaner_keyboard_scene();
                host.focus_rescue_evidence(&fresh, &first);
                let resized_width = if width < 788.0 { 788 } else { 787 };
                host.on_resize(resized_width, height as u32);
                assert!(host.rescue_evidence_focus.is_none());
                assert!(host.last_scene.is_none());
                host.on_resize(width as u32, height as u32);
                let fresh = host.cleaner_keyboard_scene();
                host.focus_rescue_evidence(&fresh, &first);
                unsafe {
                    wnd_proc(window.0, WM_KILLFOCUS, WPARAM(0), LPARAM(0));
                }
                assert!(host.rescue_evidence_focus.is_none());
                let fresh = host.cleaner_keyboard_scene();
                host.focus_rescue_evidence(&fresh, &first);
                unsafe {
                    wnd_proc(window.0, WM_LBUTTONDOWN, WPARAM(0), LPARAM(0));
                }
                assert!(host.rescue_evidence_focus.is_none());
                let fresh = host.cleaner_keyboard_scene();
                host.focus_rescue_evidence(&fresh, &first);
                host.state.transfer_subtab = TransferSubTab::BackupRestore;
                assert!(host
                    .cleaner_keyboard_scene()
                    .rescue_evidence_edge(false)
                    .is_none());
                host.activate_cleaner_keyboard_focus(false);
                assert!(host.rescue_evidence_focus.is_none());
                assert!(host.keyboard_focus.is_none());
                assert_eq!(snapshot(&host.state), original);
                assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
            }
        }
    }

    #[test]
    fn native_data_rescue_identity_rows_fit_and_keep_copy_targets() {
        use crate::state::{archive_test_drive, format_bytes_human, TransferSubTab};

        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::DataRescue;
        state.appmove_target_drive = "H".into();
        state.rescue_source_drive = "E".into();
        state.drives = ["C", "D", "E", "G", "H"]
            .into_iter()
            .map(archive_test_drive)
            .collect();
        let text_rect = |scene: &Scene, label: &str| {
            scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } if text == label => Some(*rect),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing Data Rescue row text: {label}"))
        };
        let current = UiAction::RescueOfflineProfile(1);
        let stale = UiAction::RescueOfflineProfile(0);
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for (username, label) in [
                ("أحمد", "أحمد / المستندات"),
                ("أحمد عبد الرحمن", "أحمد عبد الرحمن / المستندات"),
            ] {
                state.offline_profiles = vec![
                    fadda_mover::OfflineProfileEntry {
                        id: "stale".into(),
                        drive_letter: "D".into(),
                        username: "ليلى".into(),
                        folder_label_ar: "ليلى / الصور".into(),
                        source_path: PathBuf::from(r"D:\Users\ليلى\Pictures"),
                        size_bytes: 6,
                        file_count: 1,
                    },
                    fadda_mover::OfflineProfileEntry {
                        id: "current".into(),
                        drive_letter: "E".into(),
                        username: username.into(),
                        folder_label_ar: label.into(),
                        source_path: PathBuf::from(r"E:\Users").join(username).join("Documents"),
                        size_bytes: 4096,
                        file_count: 23,
                    },
                ];
                let target = Path::new(fadda_mover::RESCUE_DESTINATION_ROOT)
                    .join(username)
                    .join("Documents");
                let target_text = target.to_string_lossy();
                assert_eq!(state.rescue_copy_target(&state.offline_profiles[0]), None);
                assert_eq!(
                    state.rescue_copy_target(&state.offline_profiles[1]),
                    Some("G")
                );
                for (width, inner, row_h) in [
                    (640.0, 352.0, 116.0),
                    (787.0, 499.0, 116.0),
                    (788.0, 500.0, 62.0),
                ] {
                    let compact = inner < 500.0;
                    state.set_current_scroll(0.0);
                    let scene = build_scene(&state, width, 720.0, None, None);
                    let summary = |entry: &fadda_mover::OfflineProfileEntry| {
                        format!(
                            "{} ({} ملف)",
                            format_bytes_human(entry.size_bytes),
                            entry.file_count
                        )
                    };
                    let first = text_rect(&scene, &summary(&state.offline_profiles[0]));
                    let card = Rect::new(28.0, first.y, inner, 2.0 * row_h + 54.0);
                    assert!(scene.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::FillRoundedRect { rect, .. } if *rect == card
                    )));
                    let within = |rect: Rect, outer: Rect| {
                        const EDGE_EPS: f32 = 0.001;
                        rect.x >= outer.x - EDGE_EPS
                            && rect.y >= outer.y - EDGE_EPS
                            && rect.right() <= outer.right() + EDGE_EPS
                            && rect.bottom() <= outer.bottom() + EDGE_EPS
                    };
                    for (i, entry) in state.offline_profiles.iter().enumerate() {
                        let ry = card.y + i as f32 * row_h;
                        let row = Rect::new(card.x, ry, card.w, row_h);
                        let count = summary(entry);
                        let raw = entry.source_path.to_string_lossy();
                        let name_rect = text_rect(&scene, &entry.folder_label_ar);
                        let source_rect = text_rect(&scene, raw.as_ref());
                        let expected_name = if compact {
                            Rect::new(card.x + 14.0, ry + 56.0, card.w - 28.0, 22.0)
                        } else {
                            Rect::new(card.x + 288.0, ry + 10.0, card.w - 304.0, 22.0)
                        };
                        let expected_source = if compact {
                            Rect::new(card.x + 14.0, ry + 80.0, card.w - 28.0, 32.0)
                        } else {
                            Rect::new(card.x + 288.0, ry + 34.0, card.w - 304.0, 18.0)
                        };
                        assert_eq!(name_rect, expected_name);
                        assert_eq!(source_rect, expected_source);
                        let button = Rect::new(card.x + 14.0, ry + 15.0, 118.0, 32.0);
                        let count_rect = text_rect(&scene, &count);
                        assert_eq!(
                            count_rect,
                            Rect::new(
                                card.x + 140.0,
                                ry,
                                140.0,
                                if compact { 54.0 } else { row_h }
                            )
                        );
                        let pieces = [button, count_rect, name_rect, source_rect];
                        for (idx, &rect) in pieces.iter().enumerate() {
                            assert!(within(rect, row));
                            assert!(within(rect, scene.content_viewport));
                            assert!(pieces[..idx]
                                .iter()
                                .all(|other| rect.intersect(*other).is_none()));
                        }
                        assert_eq!(
                            scene.hit_test(button.x + 2.0, button.y + 2.0),
                            (i == 1).then_some(&current)
                        );
                        for rect in [name_rect, source_rect, count_rect] {
                            assert_eq!(scene.hit_test(rect.x + 2.0, rect.y + 2.0), None);
                        }

                        for (expected, rtl, expected_wrap) in [
                            ("نسخ إلى G:", true, false),
                            (count.as_str(), true, false),
                            (entry.folder_label_ar.as_str(), true, false),
                            (raw.as_ref(), false, compact),
                        ] {
                            let cmd = scene
                                .cmds
                                .iter()
                                .find(|cmd| {
                                    matches!(
                                        cmd, DrawCmd::Text { text, rect, .. }
                                            if text == expected && within(*rect, row)
                                    )
                                })
                                .expect("exact emitted row label");
                            let mut one = scene.clone();
                            one.cmds = vec![cmd.clone()];
                            let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                                unreachable!("text only");
                            };
                            assert!(within(*rect, scene.content_viewport));
                            rect.x = 0.0;
                            rect.y = 0.0;
                            one.content_viewport = *rect;
                            assert_ordered_text_fits(
                                &one,
                                "Data Rescue recorded identity",
                                &[(expected, rtl)],
                                expected_wrap,
                            );
                        }
                    }
                    let preview = text_rect(&scene, target_text.as_ref());
                    let title = text_rect(&scene, "مسار الحفظ المقصود:");
                    assert_eq!(title.y, card.y + 2.0 * row_h);
                    assert_eq!(preview.y, title.y + 19.0);
                    assert!(within(preview, card));
                    assert!(within(preview, scene.content_viewport));
                    assert_eq!(scene.hit_test(preview.x + 2.0, preview.y + 2.0), None);
                    for (expected, rtl, wrap) in [
                        ("مسار الحفظ المقصود:", true, false),
                        (target_text.as_ref(), false, true),
                    ] {
                        let cmd = scene
                            .cmds
                            .iter()
                            .find(|cmd| {
                                matches!(
                                    cmd, DrawCmd::Text { text, .. } if text == expected
                                )
                            })
                            .unwrap();
                        let mut one = scene.clone();
                        one.cmds = vec![cmd.clone()];
                        let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                            unreachable!("text only");
                        };
                        assert!(within(*rect, scene.content_viewport));
                        rect.x = 0.0;
                        rect.y = 0.0;
                        one.content_viewport = *rect;
                        assert_ordered_text_fits(
                            &one,
                            "Data Rescue planned destination",
                            &[(expected, rtl)],
                            wrap,
                        );
                    }
                    assert!(!scene.hits.iter().any(|hit| hit.action == stale));
                    assert!(scene.keyboard_target(&current).is_none());
                    assert!(scene.keyboard_target(&stale).is_none());
                    let unscrolled = build_scene(&state, width, 460.0, None, None);
                    let unscrolled_target = text_rect(&unscrolled, target_text.as_ref());
                    let scroll = (unscrolled_target.bottom() + 8.0
                        - unscrolled.content_viewport.bottom())
                    .max(0.0);
                    assert!(scroll <= unscrolled.max_scroll);
                    state.set_current_scroll(scroll);
                    let revealed = build_scene(&state, width, 460.0, None, None);
                    let hit = revealed
                        .hits
                        .iter()
                        .find(|hit| hit.action == current)
                        .expect("exact current profile reachable");
                    assert_eq!(hit.rect.y, card.y + row_h + 15.0 - scroll);
                    assert_eq!(
                        revealed.hit_test(hit.rect.x + 2.0, hit.rect.y + 2.0),
                        Some(&current)
                    );
                    let source = text_rect(
                        &revealed,
                        state.offline_profiles[1]
                            .source_path
                            .to_string_lossy()
                            .as_ref(),
                    );
                    let preview = text_rect(&revealed, target_text.as_ref());
                    assert!(within(source, revealed.content_viewport));
                    assert!(within(preview, revealed.content_viewport));
                    assert_eq!(revealed.hit_test(source.x + 2.0, source.y + 2.0), None);
                    assert_eq!(revealed.hit_test(preview.x + 2.0, preview.y + 2.0), None);
                    assert!(!revealed.hits.iter().any(|hit| hit.action == stale));
                }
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
    fn native_appmove_inline_review_scope_precedes_existing_confirm_and_cancel() {
        use crate::state::{archive_test_drive, AppSubTab};

        const HEADING: &str = "٣. اتأكد من البرنامج والوجهة";
        const SCOPE: &str = "نقل مجلد البرنامج على نفس الجهاز فقط.";
        const LIMIT: &str = "تشغيله وتفعيله بعد النقل مش مضمونين.";
        const NAME: &str = "Fixture Tool";
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::AppMove;
        state.app_subtab = AppSubTab::Move;
        state.drives = ["C", "G", "H"]
            .into_iter()
            .map(archive_test_drive)
            .collect();
        let template = state.apps[0].clone();
        state.apps = ["Other Tool", NAME]
            .into_iter()
            .enumerate()
            .map(|(i, name)| fadda_mover::DetectedApp {
                id: format!("synthetic-{i}"),
                name: name.into(),
                drive_letter: "C".into(),
                install_path: PathBuf::from(format!(r"C:\Fixture\Tool{i}")),
                is_moved: false,
                ..template.clone()
            })
            .collect();
        let find = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } if text == expected => Some(*rect),
                _ => None,
            })
        };
        let confirm_action = UiAction::ConfirmMoveApp(1);
        let cancel_action = UiAction::CancelMoveApp;
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for width in [640.0, 820.0, 1060.0] {
                for selected in ["G", "H"] {
                    state.appmove_target_drive = selected.into();
                    state.apps_busy = false;
                    state.pending_move_idx = None;
                    state.set_current_scroll(0.0);
                    let ready = build_scene(&state, width, 460.0, None, None);
                    assert!(find(&ready, SCOPE).is_none() && find(&ready, LIMIT).is_none());
                    assert!(!ready
                        .hits
                        .iter()
                        .any(|hit| matches!(hit.action, UiAction::ConfirmMoveApp(_))));
                    // Model the existing review-only selection; never dispatch a move.
                    state.pending_move_idx = Some(1);
                    for busy in [false, true] {
                        state.apps_busy = busy;
                        state.set_current_scroll(0.0);
                        let unscrolled = build_scene(&state, width, 460.0, None, None);
                        let header = find(&unscrolled, HEADING).expect("selected inline review");
                        let card =
                            Rect::new(header.x - 14.0, header.y - 8.0, header.w + 28.0, 196.0);
                        let scroll =
                            (card.bottom() + 8.0 - unscrolled.content_viewport.bottom()).max(0.0);
                        assert!(scroll <= unscrolled.max_scroll);
                        state.set_current_scroll(scroll);
                        let scene = build_scene(&state, width, 460.0, None, None);
                        let header = find(&scene, HEADING).unwrap();
                        let card =
                            Rect::new(header.x - 14.0, header.y - 8.0, header.w + 28.0, 196.0);
                        assert!(scene.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::FillRoundedRect { rect, .. } if *rect == card
                        )));
                        let within = |rect: Rect, outer: Rect| {
                            const EDGE_EPS: f32 = 0.001;
                            rect.x >= outer.x - EDGE_EPS
                                && rect.y >= outer.y - EDGE_EPS
                                && rect.right() <= outer.right() + EDGE_EPS
                                && rect.bottom() <= outer.bottom() + EDGE_EPS
                        };
                        assert!(within(card, scene.content_viewport));
                        let name_rect =
                            Rect::new(card.x + 14.0, card.y + 32.0, card.w - 28.0, 22.0);
                        assert!(scene.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::Text { text, rect, rtl: false, .. }
                                if text == NAME && *rect == name_rect
                        )));
                        let scope = find(&scene, SCOPE).unwrap();
                        let limit = find(&scene, LIMIT).unwrap();
                        assert_eq!(
                            scope,
                            Rect::new(card.x + 14.0, card.y + 104.0, card.w - 28.0, 18.0)
                        );
                        assert_eq!(
                            limit,
                            Rect::new(card.x + 14.0, card.y + 124.0, card.w - 28.0, 18.0)
                        );
                        let target = format!("{selected}:");
                        let half = (card.w - 38.0) / 2.0;
                        assert!(scene.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::Text { text, rect, rtl: false, .. }
                                if text == &target && *rect == Rect::new(card.x + 14.0, card.y + 78.0, half, 20.0)
                        )));
                        assert!(scope.y > card.y + 98.0 && scope.bottom() <= limit.y);
                        let confirm = Rect::new(card.x + 14.0, card.y + 152.0, 108.0, 34.0);
                        let cancel = Rect::new(card.x + 130.0, card.y + 152.0, 82.0, 34.0);
                        assert!(limit.bottom() < confirm.y);
                        assert!(within(confirm, card) && within(cancel, card));
                        assert!(confirm.intersect(cancel).is_none());
                        assert_eq!(scene.hit_test(scope.x + 2.0, scope.y + 2.0), None);
                        assert_eq!(scene.hit_test(limit.x + 2.0, limit.y + 2.0), None);
                        assert_eq!(
                            scene.hit_test(confirm.x + 2.0, confirm.y + 2.0),
                            (!busy).then_some(&confirm_action)
                        );
                        assert_eq!(
                            scene.hit_test(cancel.x + 2.0, cancel.y + 2.0),
                            Some(&cancel_action)
                        );
                        let confirm_hits: Vec<_> = scene
                            .hits
                            .iter()
                            .filter(|hit| matches!(hit.action, UiAction::ConfirmMoveApp(_)))
                            .collect();
                        if busy {
                            assert!(confirm_hits.is_empty());
                        } else {
                            assert_eq!(confirm_hits.len(), 1);
                            assert_eq!(
                                (confirm_hits[0].action.clone(), confirm_hits[0].rect),
                                (confirm_action.clone(), confirm)
                            );
                        }
                        assert!(scene.keyboard_target(&confirm_action).is_none());
                        assert!(scene.keyboard_target(&cancel_action).is_none());

                        for (expected, rtl) in [
                            (SCOPE, true),
                            (LIMIT, true),
                            ("ابدأ النقل", true),
                            ("إلغاء", true),
                        ] {
                            let cmd = scene
                                .cmds
                                .iter()
                                .find(|cmd| {
                                    matches!(
                                        cmd, DrawCmd::Text { text, rect, .. }
                                            if text == expected && within(*rect, card)
                                    )
                                })
                                .expect("actual review-only scope or button");
                            let mut one = scene.clone();
                            one.cmds = vec![cmd.clone()];
                            let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                                unreachable!("text only");
                            };
                            assert!(within(*rect, scene.content_viewport));
                            rect.x = 0.0;
                            rect.y = 0.0;
                            one.content_viewport = *rect;
                            assert_ordered_text_fits(
                                &one,
                                "AppMove scoped confirmation",
                                &[(expected, rtl)],
                                false,
                            );
                        }
                        assert_eq!(state.pending_move_idx, Some(1));
                        assert_eq!(state.appmove_target_drive, selected);
                    }
                    state.apps_busy = false;
                    state.pending_move_idx = None;
                    state.set_current_scroll(0.0);
                    let cancelled = build_scene(&state, width, 460.0, None, None);
                    assert!(find(&cancelled, SCOPE).is_none() && find(&cancelled, LIMIT).is_none());
                    assert!(!cancelled.hits.iter().any(|hit| matches!(
                        hit.action,
                        UiAction::ConfirmMoveApp(_) | UiAction::CancelMoveApp
                    )));
                }
            }
        }
    }

    #[test]
    fn compact_local_app_fidelity_scope_and_unverified_launch_fit() {
        use crate::state::{appmove_test_outcome, archive_test_drive, AppSubTab};

        const MOVED: &str = "اتنقل مجلد البرنامج على الجهاز ده بس.";
        const RESTORED: &str = "رجع مجلد البرنامج على الجهاز ده بس.";
        const UNVERIFIED: &str = "تشغيل البرنامج وتفعيله ما اتختبروش.";
        let mut state = AppState::new("اختبار صناعي".into(), false, false, false);
        state.tab = ActiveTab::AppMove;
        state.app_subtab = AppSubTab::Move;
        let drives = || vec![archive_test_drive("C"), archive_test_drive("G")];
        for (event, scope) in [
            (
                WorkerEvent::AppMoved {
                    result: Ok(appmove_test_outcome(true)),
                    movable_apps: vec![],
                    all_apps: vec![],
                    drives: drives(),
                },
                MOVED,
            ),
            (
                WorkerEvent::AppRestored {
                    result: Ok(appmove_test_outcome(false)),
                    movable_apps: vec![],
                    all_apps: vec![],
                    drives: drives(),
                },
                RESTORED,
            ),
        ] {
            state.apply_event(event);
            let scene = build_scene(&state, 640.0, 720.0, None, None);
            assert_receipt_text_fits(
                &scene,
                "Local AppMove fidelity",
                &[(scope, true), (UNVERIFIED, true)],
            );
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
    fn compact_data_rescue_partial_error_retains_separate_readable_diagnostic() {
        use crate::state::TransferSubTab;

        const STOPPED: &str = "عملية النسخ ما اكتملتش.";
        let detail = format!(
            "النسخ ما اكتملش؛ ممكن تلاقي ملفات ناقصة في مجلد الحفظ: {}",
            "تفاصيل اختبار صناعي. ".repeat(4)
        );
        let mut state = AppState::new("اختبار صناعي".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::DataRescue;
        state.apply_event(WorkerEvent::RescueDone(Err(detail.clone())));
        let scene = build_scene(&state, 640.0, 720.0, None, None);
        assert_receipt_text_fits(
            &scene,
            "Data Rescue partial error",
            &[(STOPPED, true), (detail.as_str(), true)],
        );
        assert!(state.displayed_rescue_destination().is_none());
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, rtl: true, wrap: false, .. } if text == "تفاصيل التوقف"
        )));
    }

    #[test]
    fn native_archive_path_reader_compact_labels_and_piece_text_fit() {
        use crate::archive_path_reader::display_fragment;
        use crate::state::{
            archive_test_drive, ArchiveSourcePathIssue, ArchiveSourcePathObservation,
        };
        use std::sync::mpsc::{self, TryRecvError};

        let raw = format!(
            "D:\\{}ع\u{0651}tail\\{}\\{}\\{}",
            "x".repeat(191),
            "a".repeat(61),
            "b".repeat(61),
            "c".repeat(70)
        );
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("G")],
            false,
        );
        let (tx, rx) = mpsc::channel();
        state.request_archive_source_paths(&tx);
        let Ok(WorkerCmd::ReviewArchiveSourcePaths { request_id }) = rx.try_recv() else {
            panic!("expected fabricated observation request");
        };
        state.apply_event(WorkerEvent::ArchiveSourcePathsReviewed {
            request_id,
            rows: [
                ArchiveSourcePathObservation::ResolvedPathOnly(raw.clone()),
                ArchiveSourcePathObservation::Unresolved(ArchiveSourcePathIssue::LookupFailed),
                ArchiveSourcePathObservation::Unresolved(ArchiveSourcePathIssue::LookupFailed),
            ],
        });
        let row = ArchivePathRow::Documents;
        assert!(state.archive_path_reader_action(request_id, row, None, ArchivePathCommand::Open));
        let count = state.archive_path_viewer().unwrap().reader.page_count();
        assert!(count >= 3);
        let mut saw_combined_base = false;
        for page in 0..count {
            let initial = build_scene(&state, 640.0, 460.0, None, None);
            state.set_current_scroll(
                initial
                    .reveal_archive_path_reader(request_id, row, true)
                    .unwrap(),
            );
            let scene = build_scene(&state, 640.0, 460.0, None, None);
            let header = format!("المسار الكامل · جزء {} من {}", page + 1, count);
            let top = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } if *text == header => Some(rect.y),
                    _ => None,
                })
                .unwrap();
            let close = UiAction::ArchiveSourcePathReader {
                request_id,
                row,
                page: Some(page),
                command: ArchivePathCommand::Close,
            };
            let close_rect = scene.keyboard_target(&close).unwrap().rect;
            const EDGE_EPS: f32 = 0.001;
            let vp = scene.content_viewport;
            let within = |rect: Rect| {
                rect.x >= vp.x - EDGE_EPS
                    && rect.y >= vp.y - EDGE_EPS
                    && rect.right() <= vp.right() + EDGE_EPS
                    && rect.bottom() <= vp.bottom() + EDGE_EPS
            };
            assert!(within(close_rect));
            let bottom = close_rect.bottom();
            let runs: Vec<_> = scene
                .cmds
                .iter()
                .skip_while(|cmd| {
                    !matches!(cmd, DrawCmd::PushClip(rect) if *rect == scene.content_viewport)
                })
                .take_while(|cmd| !matches!(cmd, DrawCmd::PopClip))
                .filter_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl,
                        wrap,
                        ..
                    } if rect.y >= top && rect.bottom() <= bottom => {
                        Some((cmd, text.as_str(), *rtl, *wrap))
                    }
                    _ => None,
                })
                .collect();
            for label in ["أول", "السابق", "التالي", "آخر", "إغلاق"] {
                assert_eq!(
                    runs.iter().filter(|(_, text, _, _)| *text == label).count(),
                    1
                );
            }
            let viewer = state.archive_path_viewer().unwrap();
            assert_eq!(viewer.reader.current(), page);
            for piece in &viewer.reader.page().pieces {
                let role = if piece.component == 0 {
                    "جذر المسار".into()
                } else if piece.part_count == 1 {
                    format!("الاسم {}", piece.component)
                } else {
                    format!(
                        "الاسم {} · جزء {} من {}",
                        piece.component,
                        piece.part + 1,
                        piece.part_count
                    )
                };
                assert!(runs
                    .iter()
                    .any(|(_, text, rtl, wrap)| *text == role && *rtl && !*wrap));
                let fragment = &raw[piece.start..piece.end];
                let display = display_fragment(fragment);
                if fragment.contains('ع') {
                    assert!(fragment.contains("ع\u{0651}"));
                    saw_combined_base = true;
                }
                assert!(runs
                    .iter()
                    .any(|(_, text, rtl, wrap)| *text == display && !*rtl && *wrap));
            }
            // The production renderer clips each DrawCmd::Text to its own
            // rectangle, so require every actual pager run to fit in both
            // that rectangle and the content viewport, including footer labels.
            for (cmd, text, rtl, wrap) in runs {
                let mut one = scene.clone();
                one.cmds = vec![cmd.clone()];
                let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                    unreachable!("filtered text only");
                };
                assert!(within(*rect), "pager text outside actual viewport");
                // Translation is immaterial to DirectWrite layout metrics.
                // Preserve exact width/height; avoid f32 subtraction in the
                // shared helper's strict rectangle intersection assertion.
                rect.x = 0.0;
                rect.y = 0.0;
                one.content_viewport = *rect;
                assert_ordered_text_fits(&one, "compact Archive reader", &[(text, rtl)], wrap);
            }
            if page + 1 < count {
                assert!(state.archive_path_reader_action(
                    request_id,
                    row,
                    Some(page),
                    ArchivePathCommand::Next
                ));
            }
        }
        assert!(saw_combined_base);
        assert_eq!(
            state.archive_source_path_rows().unwrap()[0].display_path(),
            Some(raw.as_str())
        );
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn compact_archive_destination_confirmation_cta_fits_one_untrimmed_rtl_line() {
        use crate::state::archive_test_drive;

        const CTA: &str = "اعتمد قرص الحفظ";
        const CREATE: &str = "إنشاء نسخة ملفات فقط";
        const SOURCE: &str =
            "بيجمع الملفات اللي يقدر يقراها تلقائيًا من المستندات وسطح المكتب والصور. انقل ملف النسخة بنفسك.";
        const FIDELITY: &str =
            "المحتوى الأساسي للملفات العادية بس. من غير تدفقات بيانات NTFS إضافية أو تواريخ تعديل.";
        const EMPTY: &str = "المجلدات الفاضية مش بتتحفظ.";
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
        assert_ordered_text_fits(
            &scene,
            "Archive source scope before approval",
            &[(SOURCE, true), (FIDELITY, true), (EMPTY, true)],
            true,
        );
        assert_ordered_text_fits(
            &scene,
            "Archive scope and drive approval",
            &[(CTA, true)],
            false,
        );

        state.confirm_archive_destination("H");
        let approved = build_scene(&state, 640.0, 460.0, None, None);
        assert_ordered_text_fits(
            &approved,
            "Archive file-only create",
            &[(CREATE, true)],
            false,
        );
    }

    #[test]
    fn compact_archive_stop_copy_fits_native_text_metrics() {
        use fadda_mover::{ArchiveRestoreError, ArchiveRestoreWritePrefix};

        const FILES: &str = "ملفات اكتمل طلب كتابتها";
        const BYTES: &str = "حجمها المنطقي فقط";
        const UNREAD: &str = "الناتج ما اتقراش؛ مش مؤكّد إنه ثبت على القرص.";
        const LATER: &str = "أي ملفات بعد نقطة التوقف ما اتحاولش حفظها.";
        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        for (files_written, logical_bytes) in [(0, 0), (1, 0), (2, 19)] {
            state.apply_event_with_archive_prefix(
                WorkerEvent::BackupRestoreFailed {
                    error: ArchiveRestoreError::DestinationOccupied(
                        "synthetic occupied leaf".into(),
                    ),
                    backups: vec![],
                },
                Some(ArchiveRestoreWritePrefix {
                    files_written,
                    logical_bytes,
                }),
            );
            let scene = build_scene(&state, 640.0, 460.0, None, None);
            let mut runs = vec![(FILES, true), (BYTES, true)];
            if files_written > 0 {
                runs.push((UNREAD, true));
            }
            runs.push((LATER, true));
            assert_ordered_text_fits(&scene, "Archive counted prefix", &runs, false);
        }

        // Verify each exact phase string using the same status-banner geometry.
        // Generic errors here intentionally have no counted evidence.
        for phase_copy in [
            "بصمة الملف التالي ما اتطابقتش؛ ما حاولناش نكتبه.",
            "كتابة الملف الحالي فشلت؛ قد يكون جزء منه اتكتب ومش داخل العدّ.",
        ] {
            state.apply_event(WorkerEvent::BackupRestoreFailed {
                error: ArchiveRestoreError::Other(phase_copy.into()),
                backups: vec![],
            });
            let scene = build_scene(&state, 640.0, 460.0, None, None);
            assert_ordered_text_fits(&scene, "Archive stop status", &[(phase_copy, true)], true);
            assert!(!scene.cmds.iter().any(|cmd| matches!(
                cmd, DrawCmd::Text { text, .. } if text == LATER
            )));
        }
    }

    #[test]
    fn compact_archive_publication_failure_receipts_fit_native_text_metrics() {
        // Synthetic completion events only. Existing archive list is historical,
        // not evidence a new publication succeeded.
        const FINAL: &str = "اسم النسخة موجود؛ ما اتبدّلش.\nقد يبقى ملف مؤقت؛ ما حاولناش نحذفه.";
        const STAGE: &str = "الملف المؤقت موجود؛ ما اتبدّلش.\nما حاولناش تثبيت النسخة.";
        const CAPTURE: &str =
            "ما حاولناش تثبيت النسخة.\nقد يبقى ملف مؤقت؛ ما حاولناش نحذفه.\nتفاصيل اختبار";
        const UNKNOWN: &str =
            "تثبيت النسخة غير مؤكّد.\nقد يبقى ملف مؤقت؛ ما حاولناش نحذفه.\nتفاصيل اختبار";
        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_loaded = true;
        let existing = fadda_mover::BackupArchiveSummary {
            archive_path: PathBuf::from(r"G:\Fixture\backups\existing.faddabak"),
            label: "نسخة موجودة".into(),
            created_unix: 1,
            entry_count: 1,
            archive_bytes: 32,
        };
        state.apply_event(WorkerEvent::BackupDone {
            result: Ok(fadda_mover::BackupOutcome {
                archive_path: existing.archive_path.clone(),
                files_processed: 1,
                total_bytes: 7,
                message_ar: "synthetic prior success".into(),
            }),
            backups: vec![existing.clone()],
        });
        assert_eq!(
            state.displayed_created_archive_path(),
            Some(existing.archive_path.as_path())
        );
        for receipt in [FINAL, STAGE, CAPTURE, UNKNOWN] {
            state.apply_event(WorkerEvent::BackupDone {
                result: Err(receipt.into()),
                backups: vec![existing.clone()],
            });
            assert!(state.displayed_created_archive_path().is_none());
            assert!(state.displayed_archive_logical_bytes().is_none());
            assert_eq!(state.backups.len(), 1);
            assert_eq!(state.backups[0].archive_path, existing.archive_path);
            assert_eq!(
                state.displayed_transfer_status().unwrap().tone,
                StatusTone::Error
            );
            let scene = build_scene(&state, 640.0, 460.0, None, None);
            assert_ordered_text_fits(
                &scene,
                "Archive publication refusal",
                &[(receipt, true)],
                true,
            );
        }
    }

    #[test]
    fn compact_archive_preleaf_stop_counts_and_limits_fit_native_text() {
        use fadda_mover::{ArchiveRestorePreLeafStopPhase, ArchiveRestoreWritePrefix};

        let mut state = AppState::new("synthetic-root".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        for (phase, expected) in [
            (
                ArchiveRestorePreLeafStopPhase::MemberInputRejectedBeforeLeaf,
                "تجهيز الملف التالي من النسخة ما اكتملش.\nما حاولناش نكتب بياناته.",
            ),
            (
                ArchiveRestorePreLeafStopPhase::ParentPreparationFailed,
                "تجهيز مجلدات الملف التالي وقف.\nقد تكون مجلدات اتعملت.\nما حاولناش نكتب بيانات الملف.",
            ),
            (
                ArchiveRestorePreLeafStopPhase::LeafOpenFailed,
                "فتح ملف الاستخراج الجديد ما نجحش.\nما بدأناش كتابة بياناته.\nوجود الملف مش متحقق.",
            ),
        ] {
            for (files_written, logical_bytes) in [(0, 0), (2, 19)] {
                state.apply_fabricated_archive_preleaf_failure_for_test(
                    phase,
                    ArchiveRestoreWritePrefix { files_written, logical_bytes },
                );
                assert!(state.displayed_archive_restore().is_none());
                for theme in [ThemeMode::Light, ThemeMode::Dark] {
                    state.theme = theme;
                    for (w, h) in [(640.0, 460.0), (820.0, 560.0)] {
                        state.set_current_scroll(0.0);
                        let top = build_scene(&state, w, h, None, None);
                        let rect = top.cmds.iter().find_map(|cmd| match cmd {
                            DrawCmd::Text { text, rect, .. } if text == expected => Some(*rect),
                            _ => None,
                        }).unwrap();
                        state.set_current_scroll((rect.y - 12.0).clamp(0.0, top.max_scroll));
                        let shown = build_scene(&state, w, h, None, None);
                        assert_ordered_text_fits(&shown, "handled Archive pre-leaf stop", &[(expected, true)], true);

                        let count = files_written.to_string();
                        let bytes = format!("{logical_bytes} B");
                        let note = "الناتج ما اتقراش؛ مش مؤكّد إنه ثبت على القرص.";
                        let runs = [
                            ("ملفات اكتمل طلب كتابتها", true),
                            (count.as_str(), false),
                            ("حجمها المنطقي فقط", true),
                            (bytes.as_str(), false),
                        ];
                        assert_ordered_text_fits(&shown, "prior write label", &[runs[0]], false);
                        assert_ordered_text_fits(&shown, "prior logical bytes label", &[runs[2]], false);
                        assert!(shown.cmds.iter().any(|cmd| matches!(
                            cmd,
                            DrawCmd::Text { text, .. } if text == &count
                        )));
                        assert!(shown.cmds.iter().any(|cmd| matches!(
                            cmd,
                            DrawCmd::Text { text, .. } if text == &bytes
                        )));
                        assert_eq!(shown.cmds.iter().any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == note)), files_written > 0);
                        let later = "أي ملفات بعد نقطة التوقف ما اتحاولش حفظها.";
                        assert_ordered_text_fits(
                            &shown,
                            "Archive counted pre-leaf later members note",
                            &[(later, true)],
                            false,
                        );
                    }
                }
            }
        }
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
        assert_receipt_text_fits(
            &scene,
            "Archive restore",
            &[
                (UNREAD, true),
                ("نسخة ملفات فقط؛ المجلدات الفاضية مش محفوظة.", true),
                (DEST, false),
            ],
        );
    }

    #[test]
    fn compact_archive_created_file_only_scope_receipt_fits_native_text() {
        const SAVED: &str = r"G:\Fixture\saved.faddabak";
        const NOTE: &str = "نسخة ملفات فقط؛ المجلدات الفاضية مش محفوظة.";
        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.apply_event(WorkerEvent::BackupDone {
            result: Ok(fadda_mover::BackupOutcome {
                archive_path: PathBuf::from(SAVED),
                files_processed: 2,
                total_bytes: 16,
                message_ar: "اتحفظت ملفات تجريبية.".into(),
            }),
            backups: vec![],
        });
        let scene = build_scene(&state, 640.0, 460.0, None, None);
        assert_receipt_text_fits(
            &scene,
            "Archive created file-only receipt",
            &[(NOTE, true), (SAVED, false)],
        );
    }

    #[test]
    fn compact_archive_created_omission_receipt_fits_without_claiming_empty_sources() {
        const SAVED: &str = r"G:\Fixture\saved.faddabak";
        const NOTE: &str = "نسخة ملفات فقط؛ المجلدات الفاضية مش محفوظة.";
        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        for retained_alias in [false, true] {
            let alias = if retained_alias {
                " النسخة المؤقتة قد تبقى باسم تاني؛ فضّي ما حاولش يحذفها."
            } else {
                ""
            };
            let receipt = format!(
                "اتحفظت نسخة ملفات محلية غير مشفّرة (3 ملف). فضّي ما بعتهاش لجهاز تاني، ومش بتثبّت برامج.{alias}\nالمجلدات الفاضية مش محفوظة في الأرشيف؛ دي مش نسخة مطابقة للمجلدات.\nمصادر لم تسجّل ملفات عادية: 2.\nروابط رمزية مرصودة لم تُضمّ: 3.\nعناصر أخرى مرصودة غير عادية لم تُضمّ: 3."
            );
            state.apply_event(WorkerEvent::BackupDone {
                result: Ok(fadda_mover::BackupOutcome {
                    archive_path: PathBuf::from(SAVED),
                    files_processed: 3,
                    total_bytes: 16,
                    message_ar: receipt.clone(),
                }),
                backups: vec![],
            });
            assert_eq!(
                state.displayed_created_archive_path(),
                Some(Path::new(SAVED))
            );
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                state.theme = theme;
                for (w, height) in [(640.0, 460.0), (820.0, 560.0)] {
                    state.set_current_scroll(0.0);
                    let top = build_scene(&state, w, height, None, None);
                    let rect = top
                        .cmds
                        .iter()
                        .find_map(|cmd| match cmd {
                            DrawCmd::Text { text, rect, .. } if text == &receipt => Some(*rect),
                            _ => None,
                        })
                        .unwrap();
                    state.set_current_scroll((rect.y - 12.0).clamp(0.0, top.max_scroll));
                    let shown = build_scene(&state, w, height, None, None);
                    assert_ordered_text_fits(
                        &shown,
                        "Archive Create observed omissions receipt",
                        &[(receipt.as_str(), true)],
                        true,
                    );
                    assert!(shown.cmds.iter().any(|cmd| matches!(
                        cmd,
                        DrawCmd::Text { text, .. } if text == NOTE
                    )));
                }
            }
        }
        state.apply_event(WorkerEvent::BackupDone {
            result: Err("النسخة ما اكتملتش.".into()),
            backups: vec![],
        });
        assert!(state.displayed_created_archive_path().is_none());
        assert!(!state
            .displayed_transfer_status()
            .unwrap()
            .text
            .contains("مرصودة"));
    }

    #[test]
    fn compact_archive_destination_issue_guidance_fits_without_new_selection_or_write_hits() {
        use crate::state::archive_test_drive;
        use fadda_mover::BackupArchiveSummary;

        let _com = init_com();
        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.appmove_target_drive = "C".into();
        let inventory = || vec![archive_test_drive("C"), archive_test_drive("H")];
        state.apply_drives(inventory(), false);
        let row = BackupArchiveSummary {
            archive_path: PathBuf::from(r"G:\Fixture\backups\existing.faddabak"),
            label: "نسخة تجريبية".into(),
            created_unix: 1,
            entry_count: 1,
            archive_bytes: 128,
        };
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![row.clone()],
            keys: vec![],
        });

        for mode in 0..3 {
            match mode {
                // A refresh of the same fabricated inventory keeps C selected.
                0 => state.apply_drives(inventory(), false),
                1 => state.drives_busy = true,
                _ => {
                    state.drives_busy = false;
                    state.apply_drives(vec![archive_test_drive("C")], false);
                }
            }
            let issue = state.archive_destination_issue().unwrap();
            let (caption, hint) = issue.caption_and_hint();
            let guidance = state.archive_list_guidance();
            if mode == 0 {
                assert_eq!(state.appmove_target_drive, "C");
                assert!(guidance.contains("البرامج والمجلدات"));
                assert!(hint.contains("البرامج والمجلدات"));
            }
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                state.theme = theme;
                for (w, height) in [(640.0, 460.0), (820.0, 560.0)] {
                    for (text, wrap) in [(caption, false), (hint, false), (guidance, true)] {
                        state.set_current_scroll(0.0);
                        let top = build_scene(&state, w, height, None, None);
                        assert!(!top.hits.iter().any(|hit| matches!(
                            &hit.action,
                            UiAction::ConfirmArchiveTarget(_)
                                | UiAction::CreatePersonalBackup(_)
                                | UiAction::RestoreBackup(_, _)
                                | UiAction::SelectAppMoveTarget(_)
                        )));
                        let rect = top
                            .cmds
                            .iter()
                            .find_map(|cmd| match cmd {
                                DrawCmd::Text {
                                    text: actual, rect, ..
                                } if actual == text => Some(*rect),
                                _ => None,
                            })
                            .unwrap();
                        state.set_current_scroll((rect.y - 12.0).clamp(0.0, top.max_scroll));
                        let shown = build_scene(&state, w, height, None, None);
                        assert!(!shown.hits.iter().any(|hit| matches!(
                            &hit.action,
                            UiAction::ConfirmArchiveTarget(_)
                                | UiAction::CreatePersonalBackup(_)
                                | UiAction::RestoreBackup(_, _)
                                | UiAction::SelectAppMoveTarget(_)
                        )));
                        assert_ordered_text_fits(
                            &shown,
                            "Archive destination choice explanation",
                            &[(text, true)],
                            wrap,
                        );
                    }
                }
            }
        }

        // The existing valid-letter path still requires explicit confirmation.
        state.apply_drives(inventory(), false);
        state.appmove_target_drive = "H".into();
        state.set_current_scroll(0.0);
        let unreviewed = build_scene(&state, 820.0, 560.0, None, None);
        assert!(unreviewed
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::ConfirmArchiveTarget("H".into())));
        assert!(!unreviewed.hits.iter().any(|hit| matches!(
            &hit.action,
            UiAction::CreatePersonalBackup(_) | UiAction::RestoreBackup(_, _)
        )));
        state.confirm_archive_destination("H");
        let reviewed = build_scene(&state, 820.0, 560.0, None, None);
        assert!(reviewed
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::CreatePersonalBackup("H".into())));
        // Pointer hits are clipped to the viewport. Reveal the existing
        // Restore control before checking its unchanged admission.
        let restore = UiAction::RestoreBackup(row.archive_path, "H".into());
        let restore_text = reviewed
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } if text == "استعادة النسخة" => {
                    Some(*rect)
                }
                _ => None,
            })
            .unwrap();
        state.set_current_scroll((restore_text.y - 24.0).clamp(0.0, reviewed.max_scroll));
        let revealed = build_scene(&state, 820.0, 560.0, None, None);
        assert!(revealed.hits.iter().any(|hit| hit.action == restore));
    }

    #[test]
    fn compact_archive_handoff_and_current_pc_directory_labels_fit_native_text() {
        const TITLE: &str = "لو هتنقل النسخة لجهاز تاني";
        const ROWS: [(&str, bool); 4] = [
            ("انسخ ملف النسخة اللي اتحفظ فوق لوسيط تخزين موثوق. سيب الأصل؛ الملف غير مشفّر.", true),
            ("في فضّي على الجهاز التاني، حط نسخة في «مجلد البحث عن النسخ» المعروض هناك، من غير استبدال.", true),
            ("حدّث الأقراص لما الزر يبقى متاح. لو ظهرت النسخة، اعتمد قرص الحفظ واستعدها.", true),
            ("البرامج والإعدادات مش ضمن النسخة؛ تثبيت البرامج وتجهيز الإعدادات خطوة منفصلة.", true),
        ];
        const SEARCH_LABEL: &str = "مجلد البحث عن النسخ (على الجهاز ده)";
        const RESTORE_LABEL: &str = "مكان الحفظ المقترح للاستعادة";
        let mut st = AppState::new(r"G:\ReceiverFixture".into(), false, false, false);
        st.tab = ActiveTab::Transfer;
        st.transfer_loaded = true;
        st.appmove_target_drive = "H".into();
        st.apply_drives(
            vec![
                crate::state::archive_test_drive("C"),
                crate::state::archive_test_drive("H"),
            ],
            false,
        );
        st.confirm_archive_destination("H");
        st.apply_event(WorkerEvent::BackupDone {
            result: Ok(fadda_mover::BackupOutcome {
                archive_path: PathBuf::from(r"K:\SourceFixture\saved.faddabak"),
                files_processed: 1,
                total_bytes: 128,
                message_ar: "اتحفظت نسخة ملفات.".into(),
            }),
            backups: vec![fadda_mover::BackupArchiveSummary {
                archive_path: PathBuf::from(r"G:\ReceiverFixture\backups\existing.faddabak"),
                label: "نسخة تجريبية".into(),
                created_unix: 1,
                entry_count: 1,
                archive_bytes: 128,
            }],
        });
        let find_rect = |scene: &Scene, value: &str| {
            scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } if text == value => Some(*rect),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing handoff or local folder text: {value}"))
        };
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            st.theme = theme;
            for (w, h) in [(640.0, 460.0), (800.0, 500.0), (1060.0, 720.0)] {
                st.set_current_scroll(0.0);
                let top = build_scene(&st, w, h, None, None);
                let title = find_rect(&top, TITLE);
                st.set_current_scroll((title.y - 16.0).clamp(0.0, top.max_scroll));
                let scene = build_scene(&st, w, h, None, None);
                assert_ordered_text_fits(&scene, "archive handoff title", &[(TITLE, true)], false);
                assert_ordered_text_fits(&scene, "archive manual handoff steps", &ROWS, true);

                st.set_current_scroll(0.0);
                let top = build_scene(&st, w, h, None, None);
                let search = find_rect(&top, SEARCH_LABEL);
                st.set_current_scroll((search.y - 16.0).clamp(0.0, top.max_scroll));
                let scene = build_scene(&st, w, h, None, None);
                assert_ordered_text_fits(
                    &scene,
                    "local search vs restore directory labels",
                    &[(SEARCH_LABEL, true), (RESTORE_LABEL, true)],
                    false,
                );
                assert_ordered_text_fits(
                    &scene,
                    "local search vs restore directory values",
                    &[
                        (r"G:\ReceiverFixture\backups", false),
                        (r"H:\FaddaRestored", false),
                    ],
                    true,
                );
            }
        }

        // The short-path compaction must not truncate or elide the configured
        // directory when an ordinary longer display path needs wrapping.
        st.storage_root_display =
            r"G:\ReceiverFixture\folder one\folder two\مجلد تجريبي\long local folder\more folders"
                .into();
        let expected = format!(r"{}\backups", st.storage_root_display);
        st.set_current_scroll(0.0);
        let top = build_scene(&st, 640.0, 460.0, None, None);
        let search = find_rect(&top, SEARCH_LABEL);
        let path = find_rect(&top, &expected);
        assert!(path.h > 20.0);
        st.set_current_scroll((search.y - 16.0).clamp(0.0, top.max_scroll));
        let scene = build_scene(&st, 640.0, 460.0, None, None);
        assert_ordered_text_fits(
            &scene,
            "long current-PC search folder",
            &[(expected.as_str(), false)],
            true,
        );
        assert_ordered_text_fits(
            &scene,
            "separate current-PC search and prospective output labels",
            &[(SEARCH_LABEL, true), (RESTORE_LABEL, true)],
            false,
        );
    }

    #[test]
    fn native_archive_list_detail_keeps_restore_geometry_and_retires_last_row_focus() {
        use crate::state::archive_test_drive;
        use fadda_mover::BackupArchiveSummary;
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new(r"G:\ReceiverFixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.appmove_target_drive = "H".into();
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("H")],
            false,
        );
        state.transfer_loaded = true;
        state.confirm_archive_destination("H");
        let rows: Vec<_> = (0..128)
            .map(|i| BackupArchiveSummary {
                archive_path: PathBuf::from(format!(r"G:\ReceiverFixture\backups\{i:03}.faddabak")),
                label: "اسم متكرر".into(),
                created_unix: 1,
                entry_count: 2,
                archive_bytes: 100 + i,
            })
            .collect();
        // Old preview shape has the same rows but no current list receipt.
        state.backups = rows.clone();
        let restore = UiAction::RestoreBackup(rows[0].archive_path.clone(), "H".into());
        let baseline = build_scene(&state, 820.0, 600.0, None, None);
        let old_rect = baseline
            .hits
            .iter()
            .find(|hit| hit.action == restore)
            .unwrap()
            .rect;
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: rows.clone(),
            keys: vec![],
        });
        let current = build_scene(&state, 820.0, 600.0, None, None);
        let first_rect = current
            .hits
            .iter()
            .find(|hit| hit.action == restore)
            .unwrap()
            .rect;
        assert_eq!(first_rect, old_rect);
        assert_eq!((first_rect.w, first_rect.h), (118.0, 32.0));
        assert_eq!(
            current.hit_test(first_rect.x + 4.0, first_rect.y + 4.0),
            Some(&restore)
        );
        assert_eq!(current.max_scroll, baseline.max_scroll);
        let generation = state.archive_list_detail_generation(127).unwrap();
        let open = UiAction::ReviewListedArchive {
            generation,
            ordinal: 127,
            open: true,
        };
        let close = UiAction::ReviewListedArchive {
            generation,
            ordinal: 127,
            open: false,
        };
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let (_window, _ptr) = attach_synthetic_focus_window(&mut host);
        let scene = host.cleaner_keyboard_scene();
        for ordinal in 0..128 {
            assert!(scene
                .keyboard_target(&UiAction::ReviewListedArchive {
                    generation,
                    ordinal,
                    open: true,
                })
                .is_some());
        }
        host.focus_cleaner_target(&scene, &open);
        let (x, y) = stale_pointer_fixture_hit(&mut host, &open);
        host.pressed = Some(open.clone());
        host.activate_cleaner_keyboard_focus(false);
        assert!(host.last_scene.is_none() && host.pressed.is_none());
        assert_eq!(
            host.matching_pointer_release(Some(open.clone()), x, y),
            None
        );
        assert_eq!(host.keyboard_focus.as_ref(), Some(&close));
        let (g, i, selected) = host.state.displayed_archive_list_detail().unwrap();
        assert_eq!((g, i), (generation, 127));
        assert_eq!(selected.archive_path, rows[127].archive_path);
        assert_eq!(selected.archive_bytes, 227);
        assert_eq!(host.state.archive_reviewed_target(), Some("H"));
        assert!(host.state.displayed_archive_logical_bytes().is_none());
        let opened = host.cleaner_keyboard_scene();
        assert_eq!(
            opened.keyboard_activation(&close, false),
            Some(close.clone())
        );
        host.activate_cleaner_keyboard_focus(false);
        assert!(host.state.displayed_archive_list_detail().is_none());
        assert_eq!(host.keyboard_focus.as_ref(), Some(&open));
        host.activate_cleaner_keyboard_focus(false);
        assert_eq!(host.keyboard_focus.as_ref(), Some(&close));
        let (x, y) = stale_pointer_fixture_hit(&mut host, &close);
        host.pressed = Some(close.clone());

        // Only a fabricated replacement through the native event inbox.
        let mut replacement = rows;
        replacement[127].archive_path =
            PathBuf::from(r"G:\ReceiverFixture\backups\replacement.faddabak");
        evt_tx
            .send(DesktopWorkerMessage::Event {
                event: Box::new(WorkerEvent::TransferHubLoaded {
                    backups: replacement,
                    keys: vec![],
                }),
                archive_written_prefix: None,
                archive_stop_evidence: None,
                analyze_ready_at: None,
            })
            .unwrap();
        host.poll_worker();
        assert!(host.state.displayed_archive_list_detail().is_none());
        assert!(host.keyboard_focus.is_none() && host.last_scene.is_none());
        assert_eq!(host.matching_pointer_release(Some(close), x, y), None);
        assert!(!crate::layout::first_screen_read_only_key(
            &host.state,
            &open
        ));
        let fresh = host.state.archive_list_detail_generation(127).unwrap();
        assert_ne!(fresh, generation);
        host.handle_action(UiAction::SwitchTab(ActiveTab::Cleaner));
        host.handle_action(UiAction::SwitchTab(ActiveTab::Transfer));
        let route_stale = UiAction::ReviewListedArchive {
            generation: fresh,
            ordinal: 127,
            open: true,
        };
        host.handle_action(route_stale);
        assert!(host.state.displayed_archive_list_detail().is_none());
        assert_eq!(host.state.archive_reviewed_target(), Some("H"));
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_created_archive_list_spelling_fits_without_moving_existing_hits() {
        use crate::state::archive_test_drive;
        use fadda_mover::{BackupArchiveSummary, BackupListObservation, BackupOutcome};

        const SEEN: &str = "على الجهاز ده: نفس كتابة مسار النسخة المحفوظة ظهرت في القائمة الحالية. ده مش فحص للمحتوى.";
        const UNSEEN: &str = "على الجهاز ده: كتابة مسار النسخة المحفوظة مش ضمن الصفوف الظاهرة في القائمة الحالية. ده مش دليل إن الملف مش موجود.";
        let mut initial = AppState::new(r"G:\ReceiverFixture".into(), false, false, false);
        initial.tab = ActiveTab::Transfer;
        initial.appmove_target_drive = "H".into();
        initial.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("H")],
            false,
        );
        initial.confirm_archive_destination("H");
        let directory = Path::new(&initial.storage_root_display).join("backups");
        let saved = directory.join("saved.faddabak");
        let find = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } if text == expected => Some(*rect),
                _ => None,
            })
        };
        for (listed, note) in [
            (saved.clone(), SEEN),
            (directory.join("SAVED.faddabak"), UNSEEN),
        ] {
            let create = || WorkerEvent::BackupDone {
                result: Ok(BackupOutcome {
                    archive_path: saved.clone(),
                    files_processed: 1,
                    total_bytes: 128,
                    message_ar: "اتحفظت نسخة ملفات.".into(),
                }),
                backups: vec![BackupArchiveSummary {
                    archive_path: listed.clone(),
                    label: "نسخة تجريبية".into(),
                    created_unix: 1,
                    entry_count: 1,
                    archive_bytes: 256,
                }],
            };
            let mut legacy = initial.clone();
            legacy.apply_event(create());
            let mut typed = initial.clone();
            typed.apply_event_with_archive_list_observation(
                create(),
                None,
                None,
                Some(BackupListObservation::Enumerated {
                    directory: directory.clone(),
                    accepted_rows: 1,
                    nonmatching_entries: 0,
                    iterator_errors: 0,
                    unread_headers: 0,
                    unsupported_versions: 0,
                    rejected_headers: 0,
                }),
            );
            let generation = legacy.archive_list_detail_generation(0).unwrap();
            assert_eq!(typed.archive_list_detail_generation(0), Some(generation));

            for opened in [false, true] {
                if opened {
                    assert!(legacy.archive_list_detail_action(generation, 0, true));
                    assert!(typed.archive_list_detail_action(generation, 0, true));
                }
                let detail = UiAction::ReviewListedArchive {
                    generation,
                    ordinal: 0,
                    open: !opened,
                };
                for theme in [ThemeMode::Light, ThemeMode::Dark] {
                    legacy.theme = theme;
                    typed.theme = theme;
                    for (w, h) in [(640.0, 460.0), (820.0, 560.0)] {
                        legacy.set_current_scroll(0.0);
                        typed.set_current_scroll(0.0);
                        let before = build_scene(&legacy, w, h, None, None);
                        let after = build_scene(&typed, w, h, None, None);
                        assert!(find(&before, SEEN).is_none() && find(&before, UNSEEN).is_none());
                        let note_rect = find(&after, note).unwrap();
                        assert!(find(&after, if note == SEEN { UNSEEN } else { SEEN }).is_none());
                        assert!(after.max_scroll > before.max_scroll);
                        let restore_label = find(&before, "استعادة النسخة").unwrap();
                        let restore_scroll = (restore_label.y - 12.0).clamp(0.0, before.max_scroll);
                        for scroll in [0.0, restore_scroll, before.max_scroll] {
                            legacy.set_current_scroll(scroll);
                            typed.set_current_scroll(scroll);
                            let old = build_scene(&legacy, w, h, None, None);
                            let new = build_scene(&typed, w, h, None, None);
                            assert_eq!(new.hits.len(), old.hits.len());
                            for (a, b) in new.hits.iter().zip(&old.hits) {
                                assert_eq!((&a.action, a.rect), (&b.action, b.rect));
                            }
                            for action in [
                                UiAction::RefreshTransferHub,
                                UiAction::ReviewArchiveSourcePaths,
                                detail.clone(),
                            ] {
                                assert_eq!(
                                    new.keyboard_target(&action).map(|target| target.rect),
                                    old.keyboard_target(&action).map(|target| target.rect)
                                );
                            }
                            if scroll == restore_scroll {
                                let restore = UiAction::RestoreBackup(listed.clone(), "H".into());
                                assert!(new.hits.iter().any(|hit| hit.action == restore));
                            }
                        }
                        typed.set_current_scroll((note_rect.y - 12.0).clamp(0.0, after.max_scroll));
                        let scene = build_scene(&typed, w, h, None, None);
                        assert_ordered_text_fits(
                            &scene,
                            "created/listed spelling relation",
                            &[(note, true)],
                            true,
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn compact_archive_list_detail_fits_native_text_and_marks_limits() {
        use fadda_mover::BackupArchiveSummary;
        let mut state = AppState::new(r"G:\ReceiverFixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        let leaf = "آخر-🙂.faddabak";
        let path = format!(r"G:\ReceiverFixture\{}{}", "مجلد\\".repeat(30), leaf);
        let exact = format!(r"G:\ReceiverFixture\{}ع\{}", "مجلد\\".repeat(44), leaf);
        let longer = format!(r"G:\ReceiverFixture\{}عع\{}", "مجلد\\".repeat(44), leaf);
        let escaped = format!(
            r"G:\ReceiverFixture\{}{}\{}",
            "مجلد\\".repeat(42),
            "ععع\u{200f}",
            leaf
        );
        let shown_escape = format!(
            r"G:\ReceiverFixture\{}ععع\u{{200f}}\{}",
            "مجلد\\".repeat(42),
            leaf
        );
        assert_eq!(path.encode_utf16().count(), 184);
        assert_eq!(exact.encode_utf16().count(), 256);
        assert_eq!(longer.encode_utf16().count(), 257);
        assert_eq!(shown_escape.encode_utf16().count(), 256);
        let shortened = longer.strip_suffix('k').unwrap();
        for (path, path_label, shown_path) in [
            (path.as_str(), "المسار المقروء من القائمة", path.as_str()),
            (exact.as_str(), "المسار المقروء من القائمة", exact.as_str()),
            (
                escaped.as_str(),
                "المسار المقروء من القائمة",
                shown_escape.as_str(),
            ),
            (
                longer.as_str(),
                "بداية المسار (مختصر؛ البقية مش ظاهرة)",
                shortened,
            ),
        ] {
            let row = BackupArchiveSummary {
                archive_path: PathBuf::from(path),
                label: "ع".repeat(140),
                created_unix: 123,
                entry_count: 42,
                archive_bytes: 123_456,
            };
            state.apply_event(WorkerEvent::TransferHubLoaded {
                backups: vec![row],
                keys: vec![],
            });
            let generation = state.archive_list_detail_generation(0).unwrap();
            assert!(state.archive_list_detail_action(generation, 0, true));
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                state.theme = theme;
                for (w, h) in [(640.0, 460.0), (820.0, 560.0)] {
                    let label = "ع".repeat(128);
                    for (text, rtl) in [
                        ("الاسم المقروء من الترويسة (مختصر)", true),
                        (label.as_str(), false),
                        ("اسم ملف النسخة", true),
                        (leaf, false),
                        (path_label, true),
                        (shown_path, false),
                        ("طول ملف النسخة عند الحصر (بايت)", true),
                        ("123456", false),
                        ("عدد سجلات الملفات المعلن في الترويسة", true),
                        ("وقت الإنشاء المعلن (ثواني Unix UTC)", true),
                    ] {
                        state.set_current_scroll(0.0);
                        let top = build_scene(&state, w, h, None, None);
                        let rect = top
                            .cmds
                            .iter()
                            .find_map(|cmd| match cmd {
                                DrawCmd::Text {
                                    text: actual,
                                    rect,
                                    wrap: true,
                                    ..
                                } if actual == text => Some(*rect),
                                _ => None,
                            })
                            .expect("current bounded detail field");
                        state.set_current_scroll((rect.y - 12.0).clamp(0.0, top.max_scroll));
                        let scene = build_scene(&state, w, h, None, None);
                        assert_ordered_text_fits(
                            &scene,
                            "archive list detail",
                            &[(text, rtl)],
                            true,
                        );
                    }
                }
            }
        }

        // A malformed surrogate is not rendered as an exact replacement path.
        let mut raw: Vec<u16> = r"G:\Synthetic\".encode_utf16().collect();
        raw.push(0xd800);
        raw.extend(".faddabak".encode_utf16());
        let path = PathBuf::from(OsString::from_wide(&raw));
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![BackupArchiveSummary {
                archive_path: path,
                label: "اسم تجريبي".into(),
                created_unix: 1,
                entry_count: 1,
                archive_bytes: 128,
            }],
            keys: vec![],
        });
        let fresh = state.archive_list_detail_generation(0).unwrap();
        assert!(state.archive_list_detail_action(fresh, 0, true));
        state.set_current_scroll(0.0);
        let scene = build_scene(&state, 640.0, 460.0, None, None);
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::Text { text, .. } if text == "تعذّر عرض اسم الملف بدقة."
        )));
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::Text { text, .. } if text == "تعذّر عرض المسار بدقة."
        )));
    }

    #[test]
    fn compact_archive_list_detail_warns_only_about_current_recorded_minimum_framing() {
        use crate::state::archive_test_drive;
        use fadda_mover::BackupArchiveSummary;

        const WARNING: &str = concat!(
            "الطول المسجّل أقل من الحد الأدنى للترويسة وعدد السجلات المعلن، حتى من غير بيانات الملفات.\n",
            "ممكن يكون الطول والترويسة اتقريوا في وقتين مختلفين؛ المحتوى مش متحقق."
        );
        let mut state = AppState::new(r"G:\ReceiverFixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.appmove_target_drive = "H".into();
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("H")],
            false,
        );
        state.confirm_archive_destination("H");
        let row = BackupArchiveSummary {
            archive_path: PathBuf::from(r"G:\ReceiverFixture\backups\listed.faddabak"),
            label: "نسخة تجريبية".into(),
            created_unix: 1,
            entry_count: 2,
            archive_bytes: 128,
        };
        let restore = UiAction::RestoreBackup(row.archive_path.clone(), "H".into());
        let warn_rect = |scene: &Scene| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: true,
                    wrap: true,
                    ..
                } if text == WARNING => Some(*rect),
                _ => None,
            })
        };
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![row.clone()],
            keys: vec![],
        });
        let closed = build_scene(&state, 820.0, 600.0, None, None);
        assert!(warn_rect(&closed).is_none());
        let restore_rect = closed
            .hits
            .iter()
            .find(|hit| hit.action == restore)
            .unwrap()
            .rect;
        let generation = state.archive_list_detail_generation(0).unwrap();
        assert!(state.archive_list_detail_action(generation, 0, true));
        let opened = build_scene(&state, 820.0, 600.0, None, None);
        assert_eq!(
            opened
                .hits
                .iter()
                .find(|hit| hit.action == restore)
                .unwrap()
                .rect,
            restore_rect
        );
        assert_eq!(
            opened.hit_test(restore_rect.x + 4.0, restore_rect.y + 4.0),
            Some(&restore)
        );
        // The warning is after the exact observed fields, not a new gate.
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for (w, h) in [(640.0, 460.0), (820.0, 560.0)] {
                state.set_current_scroll(0.0);
                let top = build_scene(&state, w, h, None, None);
                let rect = warn_rect(&top).unwrap();
                for expected in ["128", "2", "1"] {
                    assert!(top.cmds.iter().any(|cmd| matches!(
                        cmd,
                        DrawCmd::Text { text, rect: value, rtl: false, wrap: true, .. }
                            if text == expected && value.bottom() <= rect.y
                    )));
                }
                state.set_current_scroll((rect.y - 12.0).clamp(0.0, top.max_scroll));
                let scene = build_scene(&state, w, h, None, None);
                assert_ordered_text_fits(
                    &scene,
                    "recorded minimum framing warning",
                    &[(WARNING, true)],
                    true,
                );
            }
        }
        state.set_current_scroll(0.0);
        assert!(state.archive_list_detail_action(generation, 0, false));
        assert!(warn_rect(&build_scene(&state, 820.0, 600.0, None, None)).is_none());

        // Replace the receipt; exact lower-bound consistency is neutral,
        // including a nonempty header label (its byte length is not inferred).
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![BackupArchiveSummary {
                archive_bytes: 186,
                ..row
            }],
            keys: vec![],
        });
        assert!(!state.archive_list_detail_action(generation, 0, true));
        let fresh = state.archive_list_detail_generation(0).unwrap();
        assert!(state.archive_list_detail_action(fresh, 0, true));
        assert!(warn_rect(&build_scene(&state, 820.0, 600.0, None, None)).is_none());
    }

    #[test]
    fn native_archive_list_observation_stays_with_reply_and_fits_partial_footer() {
        use crate::state::archive_test_drive;
        use fadda_mover::{BackupArchiveSummary, BackupListObservation};
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let mut state = AppState::new(r"G:\ReceiverFixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.appmove_target_drive = "H".into();
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("H")],
            false,
        );
        state.confirm_archive_destination("H");
        let directory = PathBuf::from(r"G:\ReceiverFixture\backups");
        let row = BackupArchiveSummary {
            archive_path: directory.join("existing.faddabak"),
            label: "نسخة صناعية".into(),
            created_unix: 1,
            entry_count: 1,
            archive_bytes: 128,
        };
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![row.clone()],
            keys: vec![],
        });
        let restore = UiAction::RestoreBackup(row.archive_path.clone(), "H".into());
        let old = build_scene(&state, 820.0, 600.0, None, None);
        let old_rect = old
            .hits
            .iter()
            .find(|hit| hit.action == restore)
            .unwrap()
            .rect;
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        let (_window, _ptr) = attach_synthetic_focus_window(&mut host);
        evt_tx
            .send(DesktopWorkerMessage::ArchiveListEvent {
                event: Box::new(WorkerEvent::TransferHubLoaded {
                    backups: vec![row],
                    keys: vec![],
                }),
                archive_written_prefix: None,
                archive_stop_evidence: None,
                observation: BackupListObservation::Enumerated {
                    directory,
                    accepted_rows: 1,
                    nonmatching_entries: 2,
                    iterator_errors: 1,
                    unread_headers: 1,
                    unsupported_versions: 1,
                    rejected_headers: 1,
                },
            })
            .unwrap();
        host.poll_worker();
        let lines = host.state.displayed_archive_list_visibility_lines();
        assert_eq!(lines.iter().flatten().count(), 6);
        let current = build_scene(&host.state, 820.0, 600.0, None, None);
        let restore_rect = current
            .hits
            .iter()
            .find(|hit| hit.action == restore)
            .unwrap()
            .rect;
        assert_eq!(restore_rect, old_rect);
        assert_eq!(
            current.hit_test(restore_rect.x + 4.0, restore_rect.y + 4.0),
            Some(&restore)
        );

        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            host.state.theme = theme;
            for (w, h) in [(640.0, 460.0), (820.0, 560.0)] {
                for text in lines.into_iter().flatten() {
                    host.state.set_current_scroll(0.0);
                    let top = build_scene(&host.state, w, h, None, None);
                    let rect = top
                        .cmds
                        .iter()
                        .find_map(|cmd| match cmd {
                            DrawCmd::Text {
                                text: actual, rect, ..
                            } if actual == text => Some(*rect),
                            _ => None,
                        })
                        .unwrap();
                    host.state
                        .set_current_scroll((rect.y - 12.0).clamp(0.0, top.max_scroll));
                    let shown = build_scene(&host.state, w, h, None, None);
                    assert_ordered_text_fits(
                        &shown,
                        "typed partial list receipt",
                        &[(text, true)],
                        true,
                    );
                }
            }
        }
        // A legacy reply with no observation must replace, not inherit, the
        // previous typed status.
        evt_tx
            .send(DesktopWorkerMessage::Event {
                event: Box::new(WorkerEvent::TransferHubLoaded {
                    backups: vec![],
                    keys: vec![],
                }),
                archive_written_prefix: None,
                archive_stop_evidence: None,
                analyze_ready_at: None,
            })
            .unwrap();
        host.poll_worker();
        assert_eq!(
            host.state.displayed_archive_list_visibility_lines()[0],
            Some("رد القائمة وصل؛ مفيش نسخ ظاهرة.\nمش تأكيد إن المجلد فاضي أو مقروء.")
        );
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn native_archive_label_warning_follows_all_notes_without_moving_restore_hit() {
        use crate::state::archive_test_drive;
        use fadda_mover::{BackupArchiveSummary, BackupListObservation};

        let _com = init_com();
        let mut state = AppState::new(r"G:\ReceiverFixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.appmove_target_drive = "H".into();
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("H")],
            false,
        );
        state.confirm_archive_destination("H");
        let directory = PathBuf::from(r"G:\ReceiverFixture\backups");
        let row = BackupArchiveSummary {
            archive_path: directory.join("existing.faddabak"),
            label: "�a".into(),
            created_unix: 1,
            entry_count: 1,
            archive_bytes: 128,
        };
        let observation = BackupListObservation::Enumerated {
            directory,
            accepted_rows: 1,
            nonmatching_entries: 2,
            iterator_errors: 1,
            unread_headers: 1,
            unsupported_versions: 1,
            rejected_headers: 1,
        };
        let reply = || WorkerEvent::TransferHubLoaded {
            backups: vec![row.clone()],
            keys: vec![],
        };
        state.apply_event_with_archive_list_observation(
            reply(),
            None,
            None,
            Some(observation.clone()),
        );
        let restore = UiAction::RestoreBackup(row.archive_path.clone(), "H".into());
        let old = build_scene(&state, 820.0, 600.0, None, None);
        let old_rect = old
            .hits
            .iter()
            .find(|hit| hit.action == restore)
            .unwrap()
            .rect;
        let old_notes = state.displayed_archive_list_visibility_lines();
        assert_eq!(old_notes.iter().flatten().count(), 6);

        state.apply_fabricated_archive_label_list_for_test(
            reply(),
            Some(observation),
            Some((1, 1)),
        );
        let warning = state.displayed_archive_label_warning().unwrap();
        assert_eq!(state.displayed_archive_list_visibility_lines(), old_notes);
        let current = build_scene(&state, 820.0, 600.0, None, None);
        let restore_rect = current
            .hits
            .iter()
            .find(|hit| hit.action == restore)
            .unwrap()
            .rect;
        assert_eq!(restore_rect, old_rect);
        assert_eq!(
            current.hit_test(restore_rect.x + 4.0, restore_rect.y + 4.0),
            Some(&restore)
        );
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for (w, h) in [(640.0, 460.0), (820.0, 560.0)] {
                state.set_current_scroll(0.0);
                let top = build_scene(&state, w, h, None, None);
                let text_rect = |wanted: &str| {
                    top.cmds
                        .iter()
                        .find_map(|cmd| match cmd {
                            DrawCmd::Text { text, rect, .. } if text == wanted => Some(*rect),
                            _ => None,
                        })
                        .unwrap()
                };
                let warning_rect = text_rect(&warning);
                for note in old_notes.into_iter().flatten() {
                    assert!(warning_rect.y >= text_rect(note).bottom());
                }
                state.set_current_scroll((warning_rect.y - 12.0).clamp(0.0, top.max_scroll));
                let shown = build_scene(&state, w, h, None, None);
                assert_ordered_text_fits(
                    &shown,
                    "aggregate header-label warning",
                    &[(warning.as_str(), true)],
                    true,
                );
            }
        }
    }

    #[test]
    fn compact_archive_list_visibility_caveats_fit_native_text_after_rows() {
        const EMPTY: &str = "رد القائمة وصل؛ مفيش نسخ ظاهرة.\nمش تأكيد إن المجلد فاضي أو مقروء.";
        const ROWS: &str = "لو نسختك مش ظاهرة،\nده مش دليل إن الملف مش موجود.";
        const FILTER: &str =
            "بتظهر ملفات faddabak اللي ترويستها اتقرت بس.\nراجع المجلد وامتداد الملف.";
        let mut st = AppState::new(r"G:\ReceiverFixture".into(), false, false, false);
        st.tab = ActiveTab::Transfer;
        st.appmove_target_drive = "H".into();
        st.apply_drives(
            vec![
                crate::state::archive_test_drive("C"),
                crate::state::archive_test_drive("H"),
            ],
            false,
        );
        for nonempty in [false, true] {
            let backups = if nonempty {
                vec![fadda_mover::BackupArchiveSummary {
                    archive_path: PathBuf::from(r"G:\ReceiverFixture\backups\listed.faddabak"),
                    label: "نسخة تجريبية".into(),
                    created_unix: 1,
                    entry_count: 1,
                    archive_bytes: 128,
                }]
            } else {
                vec![]
            };
            st.apply_event(WorkerEvent::TransferHubLoaded {
                backups,
                keys: vec![],
            });
            let note = if nonempty { ROWS } else { EMPTY };
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                st.theme = theme;
                for (w, h) in [(640.0, 460.0), (800.0, 500.0), (1060.0, 720.0)] {
                    st.set_current_scroll(0.0);
                    let top = build_scene(&st, w, h, None, None);
                    let rect = top
                        .cmds
                        .iter()
                        .find_map(|cmd| match cmd {
                            DrawCmd::Text { text, rect, .. } if text == note => Some(*rect),
                            _ => None,
                        })
                        .expect("settled list visibility note");
                    st.set_current_scroll((rect.y - 16.0).clamp(0.0, top.max_scroll));
                    let scene = build_scene(&st, w, h, None, None);
                    assert_receipt_text_fits(
                        &scene,
                        "archive listing coverage caveat",
                        &[(note, true), (FILTER, true)],
                    );
                }
            }
        }
    }

    #[test]
    fn native_compact_overview_scope_banner_all_count_lines_fit() {
        use crate::layout::{overview_banner_fixture, OverviewBannerFixture};
        use OverviewBannerFixture::*;

        const EDGE_EPS: f32 = 0.001;
        for case in [
            BusyMixed,
            CancelledMixed,
            IncompleteMixed,
            Complete,
            UnclassifiedOnly,
            NoCounts,
        ] {
            for width in [640.0, 887.0, 888.0] {
                let compact = width < 888.0;
                for theme in [ThemeMode::Light, ThemeMode::Dark] {
                    let mut state = overview_banner_fixture(case);
                    state.theme = theme;
                    let counts = state.fast_overview.progress_summary();
                    let end = state.fast_overview.end();
                    let scene = build_scene(&state, width, 460.0, None, None);
                    let expected = case.expected(compact);
                    let draw = scene
                        .cmds
                        .iter()
                        .find(|cmd| {
                            matches!(
                                cmd,
                                DrawCmd::Text { text, rtl: true, wrap: true, .. }
                                    if text == &expected
                            )
                        })
                        .expect("exact Overview progress text");
                    let mut one = scene.clone();
                    one.cmds = vec![draw.clone()];
                    let DrawCmd::Text { rect, .. } = &mut one.cmds[0] else {
                        unreachable!("matched Overview banner");
                    };
                    let vp = scene.content_viewport;
                    assert!(
                        rect.x >= vp.x - EDGE_EPS
                            && rect.y >= vp.y - EDGE_EPS
                            && rect.right() <= vp.right() + EDGE_EPS
                            && rect.bottom() <= vp.bottom() + EDGE_EPS
                    );
                    assert_eq!(rect.h, case.height(compact) - 8.0);
                    rect.x = 0.0;
                    rect.y = 0.0;
                    one.content_viewport = *rect;
                    assert_ordered_text_fits(
                        &one,
                        "Overview scope and count banner",
                        &[(expected.as_str(), true)],
                        true,
                    );
                    assert_eq!(state.fast_overview.progress_summary(), counts);
                    assert_eq!(state.fast_overview.end(), end);
                }
            }
        }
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

    fn epic_guidance_native_fixture(mask: u8) -> AppState {
        use crate::state::archive_test_drive;
        use fadda_core::{DriveInventoryReport, FileCandidateCoverage, TreeNodeSummary};

        let mut state = stale_pointer_selected_cleaner_state();
        state.apply_drives(vec![archive_test_drive("G")], false);
        state.cleaner_drive = "G".into();
        state.cleaner_subtab = CleanerSubTab::Tree;
        let mut rows = vec![TreeNodeSummary {
            frn: 90,
            parent_frn: 7,
            name: "ordinary".into(),
            full_path: PathBuf::from(
                r"G:\Users\qa-native-card\AppData\Local\EpicGamesLauncher\Saved\ordinary",
            ),
            size_bytes: 123,
            pct_of_drive: None,
            file_count: 1,
            is_dir: true,
            mtime_secs: 0,
        }];
        for (i, name) in ["webcache", "webcache_4147", "webcache_4430"]
            .into_iter()
            .enumerate()
        {
            if mask & (1 << i) != 0 {
                rows.push(TreeNodeSummary {
                    frn: 91 + i as u64,
                    parent_frn: 7,
                    name: name.into(),
                    full_path: PathBuf::from(format!(
                        r"G:\Users\qa-native-card\AppData\Local\EpicGamesLauncher\Saved\{name}"
                    )),
                    size_bytes: 123,
                    pct_of_drive: None,
                    file_count: 1,
                    is_dir: true,
                    mtime_secs: 0,
                });
            }
        }
        let inventory = DriveInventoryReport {
            drive_letter: "G".into(),
            total_dirs: rows.len() as u64,
            total_files: rows.len() as u64,
            total_bytes: 1024,
            file_candidate_coverage: FileCandidateCoverage::RecordedBounded {
                retained: rows.len(),
            },
            ..Default::default()
        };
        let items = vec![];
        let summary = crate::UiSummary::from_items(&items, 1, false, None, None, None);
        let scan_id = state.begin_clean_scan();
        state.apply_event(WorkerEvent::Analyzed {
            drive: "G".into(),
            scan_id,
            summary,
            items,
            inventory: Some(inventory),
            has_quarantine: false,
        });
        state.tree_stack = vec![
            (2, "Users".into()),
            (3, "qa-native-card".into()),
            (4, "AppData".into()),
            (5, "Local".into()),
            (6, "EpicGamesLauncher".into()),
            (7, "Saved".into()),
        ];
        state.tree_nodes = rows;
        state.tree_tracked_count = Some(state.tree_nodes.len());
        state
            .selected_safe_paths
            .insert(PathBuf::from(r"G:\qa-only-selection"));
        state
            .selected_smart_ids
            .insert("qa-recorded-observation".into());
        state
    }

    fn epic_guidance_title_rect(scene: &Scene) -> Option<Rect> {
        scene.cmds.iter().find_map(|cmd| match cmd {
            DrawCmd::Text { text, rect, .. }
                if text == "مطابقة شكلية لتوثيق Epic • مش ترشيح حذف" =>
            {
                Some(*rect)
            }
            _ => None,
        })
    }

    #[test]
    fn epic_guidance_actual_card_native_text_fit_and_read_only_scene() {
        use crate::layout::{Palette, CONTENT_MAX_WIDTH, CONTENT_PAD_X, SIDEBAR_WIDTH};
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;

        const EPS: f32 = 0.75;
        const TITLE: &str = "مطابقة شكلية لتوثيق Epic • مش ترشيح حذف";
        const LEGACY: &str = "التوثيق للقديم ويشترط إغلاق المشغّل؛ الملكية والإصدار والإغلاق غير مؤكدة.";
        const PREVIEW: &str = "Preview له إجراء داخل التطبيق؛ الحاجة للاحتفاظ وإمكان إعادة البناء وتكلفته والاتصال غير مؤكدة.";
        const NAMES: [&str; 7] = [
            "webcache",
            "webcache_4147",
            "webcache, webcache_4147",
            "webcache_4430",
            "webcache, webcache_4430",
            "webcache_4147, webcache_4430",
            "webcache, webcache_4147, webcache_4430",
        ];
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("native DirectWrite resources");
        let mut cases = 0;
        let mut measured_runs = 0;
        for width in [640.0_f32, 800.0, 820.0, 1060.0, 1128.0] {
            let card_w =
                (width - SIDEBAR_WIDTH - CONTENT_PAD_X * 2.0).clamp(320.0, CONTENT_MAX_WIDTH);
            for height in [460.0, 640.0] {
                for theme in [ThemeMode::Light, ThemeMode::Dark] {
                    let p = Palette::for_theme(theme);
                    for (i, names) in NAMES.into_iter().enumerate() {
                        let mut state = epic_guidance_native_fixture((i + 1) as u8);
                        state.theme = theme;
                        state.set_current_scroll(0.0);
                        let recorded = state.tree_nodes.clone();
                        let safe_selection = state.selected_safe_paths.clone();
                        let smart_selection = state.selected_smart_ids.clone();
                        let initial = build_scene(&state, width, height, None, None);
                        let title = epic_guidance_title_rect(&initial).expect("actual card");
                        let mut retired = state.clone();
                        retired.completed_clean_scan = None;
                        let control = build_scene(&retired, width, height, None, None);
                        assert!(epic_guidance_title_rect(&control).is_none());
                        assert_eq!(initial.content_height, control.content_height + 168.0);
                        assert_eq!(
                            initial.max_scroll,
                            (initial.content_height - height).max(0.0)
                        );
                        let target = (title.y - 18.0).clamp(0.0, initial.max_scroll);
                        state.set_current_scroll(target);
                        let scene = build_scene(&state, width, height, None, None);
                        let title = epic_guidance_title_rect(&scene).expect("scrolled card");
                        let card = Rect::new(title.x - 14.0, title.y - 10.0, card_w, 156.0);
                        assert_eq!(scene.content_viewport.intersect(card), Some(card));
                        assert!(scene.hits.iter().all(|h| card.intersect(h.rect).is_none()));
                        assert!(scene
                            .hit_test(card.x + card.w / 2.0, card.y + card.h / 2.0)
                            .is_none());

                        let expected = [
                            (
                                TITLE,
                                10.0,
                                22.0,
                                13.0,
                                TextWeight::SemiBold,
                                p.ink,
                                true,
                                false,
                            ),
                            (
                                names,
                                35.0,
                                20.0,
                                12.0,
                                TextWeight::Regular,
                                p.ink,
                                false,
                                false,
                            ),
                            (
                                LEGACY,
                                58.0,
                                40.0,
                                12.0,
                                TextWeight::Regular,
                                p.muted,
                                true,
                                true,
                            ),
                            (
                                PREVIEW,
                                101.0,
                                40.0,
                                12.0,
                                TextWeight::Regular,
                                p.muted,
                                true,
                                true,
                            ),
                        ];
                        let mut previous_bottom = card.y;
                        for (text, y, h, size, weight, color, rtl, wrap) in expected {
                            let rect = Rect::new(card.x + 14.0, card.y + y, card.w - 28.0, h);
                            let matches = scene
                                .cmds
                                .iter()
                                .filter(|cmd| matches!(
                                    cmd,
                                    DrawCmd::Text { text: s, rect: r, size: sz, weight: wt, color: c,
                                        rtl: r_rtl, align, valign, wrap: r_wrap }
                                    if s == text && *r == rect && *sz == size && *wt == weight
                                        && *c == color && *r_rtl == rtl
                                        && *align == (if rtl { TextAlign::Right } else { TextAlign::Left })
                                        && *valign == VAlign::Center && *r_wrap == wrap
                                ))
                                .count();
                            assert_eq!(matches, 1, "exact measured production run {text}");
                            assert!(rect.y >= previous_bottom);
                            previous_bottom = rect.bottom();
                            assert_eq!(card.intersect(rect), Some(rect));
                            let format = d2d
                                .text_format(TextFormatKey {
                                    size_tenths: (size * 10.0_f32).round() as u32,
                                    weight,
                                    rtl,
                                    align: if rtl {
                                        TextAlign::Right
                                    } else {
                                        TextAlign::Left
                                    },
                                    valign: VAlign::Center,
                                    wrap,
                                })
                                .expect("actual production format");
                            let utf16 = to_utf16(text);
                            unsafe {
                                let layout = d2d
                                    .dwrite_factory
                                    .CreateTextLayout(&utf16, &format, rect.w, rect.h)
                                    .expect("native production run layout");
                                let mut m = DWRITE_TEXT_METRICS::default();
                                layout.GetMetrics(&mut m).unwrap();
                                let mut lines =
                                    vec![DWRITE_LINE_METRICS::default(); m.lineCount as usize];
                                let mut count = 0;
                                layout.GetLineMetrics(Some(&mut lines), &mut count).unwrap();
                                let ink = layout.GetOverhangMetrics().unwrap();
                                assert!(
                                    (if wrap {
                                        (1..=2).contains(&count)
                                    } else {
                                        count == 1
                                    }) && count == m.lineCount
                                        && lines.iter().map(|l| l.length as usize).sum::<usize>()
                                            == utf16.len()
                                        && lines.iter().all(|l| !l.isTrimmed.as_bool())
                                        && m.top >= -EPS
                                        && m.top + m.height <= rect.h + EPS
                                        && m.left >= -EPS
                                        && m.left + m.width <= rect.w + EPS
                                        && [ink.left, ink.top, ink.right, ink.bottom]
                                            .iter()
                                            .all(|v| *v <= EPS),
                                    "guidance run clipped client {width}x{height}, mask {}, {text}",
                                    i + 1
                                );
                            }
                            measured_runs += 1;
                        }
                        let mut key = scene.tree_evidence_edge(false).expect("first existing row");
                        let mut n = 0;
                        loop {
                            let rect = scene
                                .tree_evidence_rect(key)
                                .expect("existing evidence row");
                            assert!(card.intersect(rect).is_none());
                            n += 1;
                            let Some(next) = scene.step_tree_evidence(key, false) else {
                                break;
                            };
                            if next == key {
                                break;
                            }
                            key = next;
                        }
                        assert_eq!(n, recorded.len());
                        assert_eq!(state.tree_nodes, recorded);
                        assert_eq!(state.selected_safe_paths, safe_selection);
                        assert_eq!(state.selected_smart_ids, smart_selection);
                        cases += 1;
                    }
                }
            }
        }
        assert_eq!(cases, 140);
        assert_eq!(measured_runs, 560);
        println!("EPIC_GUIDANCE_PRODUCT_FIT cases={cases} layouts={measured_runs} fixed_h=156 no_card_hits=true");
    }

    #[test]
    fn epic_guidance_actual_card_stale_projection_scroll_focus_no_worker_messages() {
        use crate::state::CleanupSelection;
        use fadda_core::TreeChildrenProjection;
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let state = epic_guidance_native_fixture(7);
        let original_rows = state.tree_nodes.clone();
        let selected_safe = state.selected_safe_paths.clone();
        let selected_smart = state.selected_smart_ids.clone();
        let mut host = Box::new(synthetic_host(state, cmd_tx, evt_rx));
        host.width_dip = 640.0;
        host.height_dip = 460.0;
        let (_window, _ptr) = attach_synthetic_focus_window(&mut host);

        let initial = host.cleaner_keyboard_scene();
        assert!(epic_guidance_title_rect(&initial).is_some());
        let old_key = initial.tree_evidence_edge(false).unwrap().clone();
        host.focus_tree_evidence(&initial, &old_key);
        let focused = host.cleaner_keyboard_scene();
        assert!(epic_guidance_title_rect(&focused).is_some());
        let press = focused
            .hits
            .iter()
            .find(|h| matches!(h.action, UiAction::DrillTreeNode(_, _)))
            .expect("existing ordinary row drill")
            .clone();
        let x = press.rect.x + press.rect.w / 2.0;
        let y = press.rect.y + press.rect.h / 2.0;
        host.publish_pointer_scene(Some(focused));
        host.pressed = Some(press.action.clone());
        host.hovered = Some(press.action.clone());

        // Construct an existing request token only in memory, never enqueue a
        // real worker request. Both replies are fabricated in the test.
        let WorkerCmd::TreeChildren { request_id, .. } = host.state.request_tree_children(7) else {
            unreachable!()
        };
        let send_rows = |id| {
            evt_tx
                .send(DesktopWorkerMessage::Event {
                    event: Box::new(WorkerEvent::TreeChildrenLoaded {
                        request_id: id,
                        projection: TreeChildrenProjection {
                            rows: original_rows.clone(),
                            tracked_count: Some(original_rows.len()),
                        },
                    }),
                    archive_written_prefix: None,
                    archive_stop_evidence: None,
                    analyze_ready_at: None,
                })
                .unwrap();
        };
        assert!(epic_guidance_title_rect(&host.cleaner_keyboard_scene()).is_none());
        send_rows(request_id.wrapping_sub(1));
        host.poll_worker();
        assert!(host.state.tree_loading);
        assert!(epic_guidance_title_rect(&host.cleaner_keyboard_scene()).is_none());
        assert!(host.last_scene.is_none());
        assert!(host.pressed.is_none());
        assert!(host
            .matching_pointer_release(Some(press.action.clone()), x, y)
            .is_none());
        assert!(host.tree_evidence_focus.is_none());
        send_rows(request_id);
        host.poll_worker();
        assert_eq!(host.state.tree_nodes, original_rows);
        assert!(!host.state.tree_loading);
        let fresh = host.cleaner_keyboard_scene();
        assert!(epic_guidance_title_rect(&fresh).is_some());
        let key = fresh.tree_evidence_edge(false).unwrap().clone();
        assert_ne!(key, old_key);
        assert!(fresh.tree_evidence_rect(&old_key).is_none());
        host.focus_tree_evidence(&fresh, &key);
        host.state.set_current_scroll(fresh.max_scroll);
        let scan_id = host.state.clean_scan_id;
        host.state.completed_clean_scan = None;
        let shrunk = host.prepare_paint_scene();
        assert!(epic_guidance_title_rect(&shrunk).is_none());
        assert!(shrunk.tree_evidence_rect(&key).is_none());
        assert!(host.tree_evidence_focus.is_none());
        assert_eq!(fresh.content_height, shrunk.content_height + 168.0);
        assert_eq!(host.state.current_scroll(), shrunk.max_scroll);
        assert_eq!(shrunk.scroll_offset, shrunk.max_scroll);
        host.state.completed_clean_scan = Some(scan_id);
        assert!(epic_guidance_title_rect(&host.cleaner_keyboard_scene()).is_some());

        host.state.pending_clean = Some(CleanupSelection {
            scan_id,
            drive: "G".into(),
            paths: vec![],
            estimated_bytes: 0,
        });
        assert!(epic_guidance_title_rect(&host.cleaner_keyboard_scene()).is_none());
        host.state.pending_clean = None;
        host.state.cleaner_busy = true;
        assert!(epic_guidance_title_rect(&host.cleaner_keyboard_scene()).is_none());
        host.state.cleaner_busy = false;
        host.state.cleaner_subtab = CleanerSubTab::Smart;
        assert!(epic_guidance_title_rect(&host.cleaner_keyboard_scene()).is_none());
        assert_eq!(host.state.tree_nodes, original_rows);
        assert_eq!(host.state.selected_safe_paths, selected_safe);
        assert_eq!(host.state.selected_smart_ids, selected_smart);
        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
        println!("EPIC_GUIDANCE_STALE_SCOPE scroll_clamped=true old_pointer_retired=true worker_messages=0");
    }

    #[test]
    fn large_review_reason_native_compact_and_wide_fit_preserves_scene_authority() {
        use crate::state::archive_test_drive;
        use fadda_core::{
            DriveInventoryReport, FileCandidateCoverage, SmartFileCategory, SmartFinding,
            SmartReviewOrigin,
        };
        use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS;

        const EPS: f32 = 0.75;
        let _com = init_com();
        let mut d2d = D2dResources::new().expect("native DirectWrite resources");
        let mut cases = 0;
        for (width, compact) in [
            (640.0, true),
            (787.0, true),
            (788.0, false),
            (820.0, false),
            (1060.0, false),
        ] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                for age_days in [60u32, 365, 36_500, u32::MAX] {
                    let reason = format!("حجم منطقي كبير؛ تعديل {age_days} يوم؛ راجع");
                    let old_reason =
                        format!("ملف ضخم لم يُعدّل منذ {age_days} يوماً — راجعه لتوفير مساحة كبيرة");
                    let mut state = AppState::demo_preview("synthetic".into(), false);
                    state.tab = ActiveTab::Cleaner;
                    state.cleaner_subtab = CleanerSubTab::Smart;
                    state.theme = theme;
                    state.apply_drives(vec![archive_test_drive("G")], false);
                    state.cleaner_drive = "G".into();
                    let finding = SmartFinding {
                        id: "qa-large-reason".into(),
                        path: PathBuf::from(r"G:\qa-only\large.bin"),
                        name: "large.bin".into(),
                        size_bytes: 100 * 1024 * 1024,
                        file_count: 1,
                        age_days,
                        category: SmartFileCategory::LargeForgotten,
                        reason_ar: reason.clone(),
                        review_origin: SmartReviewOrigin::IndexedFileMetadata,
                        is_dir: false,
                        selected: false,
                    };
                    let inventory = DriveInventoryReport {
                        drive_letter: "G".into(),
                        total_files: 1,
                        total_bytes: finding.size_bytes,
                        file_candidate_coverage: FileCandidateCoverage::RecordedBounded {
                            retained: 1,
                        },
                        smart_findings: vec![finding.clone()],
                        ..Default::default()
                    };
                    let items = vec![];
                    let summary = crate::UiSummary::from_items(&items, 1, false, None, None, None);
                    let scan_id = state.begin_clean_scan();
                    state.apply_event(WorkerEvent::Analyzed {
                        drive: "G".into(),
                        scan_id,
                        summary,
                        items,
                        inventory: Some(inventory),
                        has_quarantine: false,
                    });
                    state.selected_smart_ids.insert(finding.id.clone());
                    state.set_current_scroll(0.0);
                    let initial = build_scene(&state, width, 460.0, None, None);
                    let initial_rect = initial
                        .cmds
                        .iter()
                        .find_map(|cmd| match cmd {
                            DrawCmd::Text { text, rect, .. } if text == &reason => Some(*rect),
                            _ => None,
                        })
                        .expect("actual Smart reason");
                    state.set_current_scroll((initial_rect.y - 8.0).clamp(0.0, initial.max_scroll));
                    let scene = build_scene(&state, width, 460.0, None, None);
                    let mut baseline_state = state.clone();
                    baseline_state.inventory.as_mut().unwrap().smart_findings[0].reason_ar =
                        old_reason.clone();
                    let baseline = build_scene(&baseline_state, width, 460.0, None, None);

                    let mut normalized = scene.cmds.clone();
                    let runs: Vec<_> = normalized
                        .iter_mut()
                        .filter_map(|cmd| match cmd {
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
                            } if text == &reason => {
                                *text = old_reason.clone();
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
                        .collect();
                    assert_eq!(runs.len(), 1);
                    let (rect, key) = runs[0];
                    assert_eq!(key.size_tenths, 110);
                    assert_eq!(key.weight, TextWeight::Regular);
                    assert!(key.rtl);
                    assert_eq!(key.align, TextAlign::Right);
                    assert_eq!(key.valign, VAlign::Center);
                    assert_eq!(key.wrap, compact);
                    assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
                    assert_eq!(normalized, baseline.cmds);
                    assert_eq!(scene.content_height, baseline.content_height);
                    assert_eq!(scene.max_scroll, baseline.max_scroll);
                    assert_eq!(
                        scene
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
                    for action in [
                        UiAction::ToggleSmartFinding(finding.id.clone()),
                        UiAction::ToggleSmartSelectAll,
                        UiAction::QuarantineSelectedSmart,
                    ] {
                        assert_eq!(
                            scene.keyboard_target(&action).map(|h| h.rect),
                            baseline.keyboard_target(&action).map(|h| h.rect)
                        );
                    }
                    let evidence = scene.smart_evidence_edge(false);
                    assert_eq!(evidence, baseline.smart_evidence_edge(false));
                    if let Some(key) = evidence {
                        assert_eq!(
                            scene.smart_evidence_rect(key),
                            baseline.smart_evidence_rect(key)
                        );
                    }
                    assert!(state.selected_smart_ids.contains(&finding.id));
                    assert_eq!(
                        state.inventory.as_ref().unwrap().smart_findings,
                        vec![finding]
                    );

                    let format = d2d.text_format(key).expect("actual Smart format");
                    let utf16 = to_utf16(&reason);
                    unsafe {
                        let layout = d2d
                            .dwrite_factory
                            .CreateTextLayout(&utf16, &format, rect.w, rect.h)
                            .expect("actual Smart reason layout");
                        let mut m = DWRITE_TEXT_METRICS::default();
                        layout.GetMetrics(&mut m).unwrap();
                        let mut lines = vec![DWRITE_LINE_METRICS::default(); m.lineCount as usize];
                        let mut count = 0;
                        layout.GetLineMetrics(Some(&mut lines), &mut count).unwrap();
                        let ink = layout.GetOverhangMetrics().unwrap();
                        let units = lines.iter().map(|l| l.length as usize).sum::<usize>();
                        let ok = (if compact {
                            (1..=2).contains(&count)
                        } else {
                            count == 1
                        }) && count == m.lineCount
                            && units == utf16.len()
                            && lines.iter().all(|l| !l.isTrimmed.as_bool())
                            && m.top >= -EPS
                            && m.top + m.height <= rect.h + EPS
                            && m.left >= -EPS
                            && m.left + m.width <= rect.w + EPS
                            && [ink.left, ink.top, ink.right, ink.bottom]
                                .iter()
                                .all(|v| *v <= EPS);
                        println!("LARGE_REVIEW_NATIVE width={width} theme={theme:?} age={age_days} compact={compact} rect={}x{} lines={count} units={units}/{} width_metric={} height_metric={} ok={ok}", rect.w, rect.h, utf16.len(), m.width, m.height);
                        assert!(ok, "complete reason did not fit at {width}, age {age_days}");
                    }
                    cases += 1;
                }
            }
        }
        assert_eq!(cases, 40);
        println!("LARGE_REVIEW_NATIVE_GATE cases=40 exact_other_draws=true hits_unchanged=true no_authority_change=true");
    }

    fn assert_published_nonpaint_exact(host: &WindowHost, before: &Scene) {
        assert!(
            !before.cmds.is_empty(),
            "synthetic submitted scene carried paint"
        );
        let cached = host.last_scene.as_ref().expect("successful publication");
        assert!(cached.cmds.is_empty());
        assert_eq!(cached.cmds.capacity(), 0);
        let mut expected = before.clone();
        expected.cmds = Vec::new();
        // Derived Debug covers every private Scene field as well as public
        // geometry. In particular, all evidence keys and keyboard targets
        // survive this one paint-payload retirement exactly.
        assert_eq!(format!("{cached:?}"), format!("{expected:?}"));
        assert_eq!(cached.hits.len(), before.hits.len());
        for (a, b) in cached.hits.iter().zip(&before.hits) {
            assert_eq!(a.rect, b.rect);
            assert_eq!(a.action, b.action);
            let target = |scene: &Scene| {
                scene
                    .keyboard_target(&a.action)
                    .map(|h| (h.rect, h.action.clone()))
            };
            assert_eq!(target(cached), target(before));
            let x = a.rect.x + a.rect.w * 0.5;
            let y = a.rect.y + a.rect.h * 0.5;
            assert_eq!(cached.hit_test(x, y), before.hit_test(x, y));
        }
        for row in 0..=8 {
            for col in 0..=12 {
                let x = -1.0 + before.width * col as f32 / 11.0;
                let y = -1.0 + before.height * row as f32 / 7.0;
                assert_eq!(cached.hit_test(x, y), before.hit_test(x, y));
            }
        }
    }

    #[test]
    fn native_published_scene_discards_paint_only_after_successful_publication() {
        use fadda_core::{
            DriveInventoryReport, FileCandidateCoverage, SmartFileCategory, SmartFinding,
            SmartReviewOrigin, TreeNodeSummary,
        };
        use std::sync::mpsc::{self, TryRecvError};

        let _com = init_com();
        let mut fixtures = 0;
        let mut normal_publications = 0;
        for (subtab, count) in [(CleanerSubTab::Smart, 150), (CleanerSubTab::Tree, 120)] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                for known in [true, false] {
                    for (width, height) in [(640.0, 460.0), (820.0, 560.0), (1060.0, 780.0)] {
                        let mut state = AppState::demo_preview("synthetic".into(), false);
                        state.tab = ActiveTab::Cleaner;
                        state.cleaner_subtab = subtab;
                        state.cleaner_drive = "G".into();
                        state.drives.retain(|drive| drive.letter == "G");
                        state.theme = theme;
                        let mut report = DriveInventoryReport {
                            drive_letter: "G".into(),
                            file_candidate_coverage: if known {
                                FileCandidateCoverage::RecordedBounded { retained: count }
                            } else {
                                FileCandidateCoverage::RequiresFullAnalysis
                            },
                            ..Default::default()
                        };
                        if subtab == CleanerSubTab::Smart {
                            report.smart_findings = (0..count)
                                .map(|i| SmartFinding {
                                    id: format!("synthetic-id-{}", i % 37),
                                    path: PathBuf::from(format!(r"G:\Fixture\row-{i}")),
                                    name: format!("مراجعة مصطنعة 🗂️ {i}"),
                                    size_bytes: (count - i) as u64 * 1_048_576,
                                    file_count: 1 + (i % 43) as u32,
                                    age_days: 30 + (i % 350) as u32,
                                    category: if i.is_multiple_of(3) {
                                        SmartFileCategory::ObservationOnly
                                    } else {
                                        SmartFileCategory::OldInstaller
                                    },
                                    reason_ar: "بيانات تجريبية فقط".into(),
                                    review_origin: SmartReviewOrigin::Unavailable,
                                    is_dir: i.is_multiple_of(2),
                                    selected: false,
                                })
                                .collect();
                        } else {
                            report.top_dirs = (0..count)
                                .map(|i| TreeNodeSummary {
                                    frn: 10 + i as u64,
                                    parent_frn: 5,
                                    name: format!("عنصر تجريبي Δ {i}"),
                                    full_path: PathBuf::from(format!(r"G:\Fixture\row-{i}")),
                                    size_bytes: (count - i) as u64 * 1_048_576,
                                    pct_of_drive: None,
                                    file_count: 1 + (i % 43) as u32,
                                    is_dir: i.is_multiple_of(2),
                                    mtime_secs: 0,
                                })
                                .collect();
                            report.top_dirs_tracked_count = Some(count);
                        }
                        let scan_id = state.begin_clean_scan();
                        state.apply_event(WorkerEvent::Analyzed {
                            drive: "G".into(),
                            scan_id,
                            summary: crate::UiSummary::from_items(&[], 1, false, None, None, None),
                            items: Vec::new(),
                            inventory: Some(report),
                            has_quarantine: false,
                        });
                        assert_eq!(state.completed_clean_scan, Some(scan_id));
                        let (cmd_tx, cmd_rx) = mpsc::channel();
                        let (_evt_tx, evt_rx) = mpsc::channel();
                        let mut host = synthetic_host(state, cmd_tx, evt_rx);
                        host.width_dip = width;
                        host.height_dip = height;
                        // Headless synthetic host: no HWND, render target,
                        // brush, worker invocation or actual draw/EndDraw.
                        assert_eq!(host.hwnd, HWND::default());
                        assert!(host.render_target.is_none() && host.brush.is_none());
                        let initial = host.prepare_paint_scene();
                        assert!(initial.max_scroll > 0.0);
                        if subtab == CleanerSubTab::Smart {
                            host.smart_evidence_focus = initial.smart_evidence_edge(false).cloned();
                            assert!(host.smart_evidence_focus.is_some());
                        } else {
                            host.tree_evidence_focus = initial.tree_evidence_edge(false).cloned();
                            assert!(host.tree_evidence_focus.is_some());
                        }

                        // Inject a normally successful publication only;
                        // no pointer action is executed. Verify the existing
                        // pointer latch consumes the exact preserved hits.
                        let first = host.prepare_paint_scene();
                        let hit = first
                            .hits
                            .iter()
                            .rev()
                            .find(|h| {
                                let x = h.rect.x + h.rect.w * 0.5;
                                let y = h.rect.y + h.rect.h * 0.5;
                                first.hit_test(x, y) == Some(&h.action)
                            })
                            .expect("visible pointer region");
                        let x = hit.rect.x + hit.rect.w * 0.5;
                        let y = hit.rect.y + hit.rect.h * 0.5;
                        let action = hit.action.clone();
                        host.pressed = Some(action.clone());
                        host.hovered = Some(action.clone());
                        host.scroll_continuation = Some(PointerScrollContinuation::Wheel {
                            max_scroll: first.max_scroll,
                        });
                        let smart_focus = host.smart_evidence_focus.clone();
                        let tree_focus = host.tree_evidence_focus.clone();
                        let keyboard_focus = host.keyboard_focus.clone();
                        let first_before = first.clone();
                        host.publish_pointer_scene(Some(first));
                        assert_published_nonpaint_exact(&host, &first_before);
                        assert_eq!(host.pressed, Some(action.clone()));
                        assert_eq!(host.hovered, Some(action.clone()));
                        assert_eq!(host.smart_evidence_focus, smart_focus);
                        assert_eq!(host.tree_evidence_focus, tree_focus);
                        assert_eq!(host.keyboard_focus, keyboard_focus);
                        assert!(host.scroll_continuation.is_none());
                        assert_eq!(
                            host.matching_pointer_release(Some(action.clone()), x, y),
                            Some(action)
                        );
                        assert!(host
                            .matching_pointer_release(host.pressed.clone(), -50.0, -50.0)
                            .is_none());
                        normal_publications += 1;

                        host.state
                            .set_current_scroll(first_before.max_scroll * 0.613);
                        let second = host.prepare_paint_scene();
                        let second_before = second.clone();
                        host.publish_pointer_scene(Some(second));
                        assert_published_nonpaint_exact(&host, &second_before);
                        normal_publications += 1;

                        // Existing mid-drag branch discards the complete
                        // drawn scene and keeps only inert drag extents.
                        let dragging = host.prepare_paint_scene();
                        let sb = dragging.scrollbar.as_ref().expect("drag scrollbar");
                        let expected_drag = PointerScrollContinuation::Drag {
                            max_scroll: sb.max_scroll,
                            travel: (sb.track.h - sb.thumb.h).max(1.0),
                        };
                        host.dragging_scrollbar = true;
                        host.publish_pointer_scene(Some(dragging));
                        assert!(host.last_scene.is_none());
                        assert!(host.pressed.is_none() && host.hovered.is_none());
                        assert!(host.dragging_scrollbar);
                        assert_eq!(host.scroll_continuation, Some(expected_drag));

                        // Failed publication always retires pointer/read
                        // focus. A success with no drag bar already
                        // follows the normal existing store path.
                        host.publish_pointer_scene(None);
                        assert!(host.last_scene.is_none());
                        assert!(!host.dragging_scrollbar && host.scroll_continuation.is_none());
                        assert!(host.pressed.is_none() && host.hovered.is_none());
                        assert!(host.smart_evidence_focus.is_none());
                        assert!(host.tree_evidence_focus.is_none());
                        assert!(host.rescue_evidence_focus.is_none());
                        assert!(host.appmove_evidence_focus.is_none());

                        let no_bar_state = AppState::new("synthetic".into(), false, false, false);
                        let no_bar = build_scene(&no_bar_state, 1060.0, 2000.0, None, None);
                        assert!(no_bar.scrollbar.is_none());
                        let no_bar_before = no_bar.clone();
                        host.dragging_scrollbar = true;
                        host.publish_pointer_scene(Some(no_bar));
                        assert!(!host.dragging_scrollbar && host.scroll_continuation.is_none());
                        assert_published_nonpaint_exact(&host, &no_bar_before);
                        normal_publications += 1;
                        host.publish_pointer_scene(None);
                        assert!(host.last_scene.is_none());
                        assert!(host.render_target.is_none() && host.brush.is_none());
                        assert_eq!(host.hwnd, HWND::default());
                        assert!(matches!(cmd_rx.try_recv(), Err(TryRecvError::Empty)));
                        fixtures += 1;
                    }
                }
            }
        }
        assert_eq!((fixtures, normal_publications), (24, 72));
        println!(
            "POST_PUBLISH_PAINT_GATE fixtures={fixtures}/24 normal={normal_publications}/72 \
             retained_cmd_len_cap_zero=true exact_nonpaint=true \
             drag_discard_failure_retire_preserved=true worker_messages=0 no_hwnd_render"
        );
    }
}
