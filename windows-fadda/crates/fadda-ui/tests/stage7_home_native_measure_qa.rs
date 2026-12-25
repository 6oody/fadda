//! Independent Windows-only integration QA. No production module registration,
//! D2dResources, HWND, OS text-size provider, file output, or worker commands.
//! The checked Segoe UI format mirrors the pinned stage7 production policy;
//! the actual private formatter and scene renderer are not exercised here.
#![cfg(windows)]

mod layout {
    pub use fadda_ui::layout::{Rect, TextAlign, TextWeight, UiAction};
}
mod state {
    pub use fadda_ui::state::HomeGoal;
}
#[path = "../src/measured_home_geometry.rs"]
mod measured_home_geometry;
#[path = "../src/measured_text_flow.rs"]
mod measured_text_flow;

use layout::{Rect, TextAlign, TextWeight, UiAction};
use measured_home_geometry::{measure_home_row, HomeRowInput, HomeRowKind, MeasuredHomeRow};
use measured_text_flow::{
    MeasureRequest, MeasuredTextRole, MeasuredTextStyle, TextMeasurement, TextScale,
};
use state::HomeGoal;
use windows::core::PCWSTR;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_LINE_METRICS, DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_READING_DIRECTION_LEFT_TO_RIGHT,
    DWRITE_READING_DIRECTION_RIGHT_TO_LEFT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapCacheOnDemand,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};

struct ComOwned;
impl Drop for ComOwned {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct NativeContext {
    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    wic: IWICImagingFactory,
}

fn native_context() -> (ComOwned, NativeContext) {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .expect("initialize COM for isolated WIC");
        let com = ComOwned;
        let d2d_factory =
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).expect("Direct2D factory");
        let dwrite_factory =
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DirectWrite factory");
        let wic = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
            .expect("WIC factory");
        (
            com,
            NativeContext {
                d2d_factory,
                dwrite_factory,
                wic,
            },
        )
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn d2d_rect(rect: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: rect.x,
        top: rect.y,
        right: rect.right(),
        bottom: rect.bottom(),
    }
}

fn checked_home_format(
    context: &mut NativeContext,
    style: MeasuredTextStyle,
) -> Result<IDWriteTextFormat, &'static str> {
    if !style.full_wrap || style.size_tenths == 0 {
        return Err("unsupported wrap or size");
    }
    let font = wide("Segoe UI");
    let locale = wide(if style.rtl { "ar-EG" } else { "en-US" });
    let weight = match style.weight {
        TextWeight::Regular => DWRITE_FONT_WEIGHT_NORMAL,
        TextWeight::SemiBold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
        TextWeight::Bold => DWRITE_FONT_WEIGHT_BOLD,
    };
    let alignment = match (style.rtl, style.align) {
        (true, TextAlign::Right) | (false, TextAlign::Left) => DWRITE_TEXT_ALIGNMENT_LEADING,
        (true, TextAlign::Left) | (false, TextAlign::Right) => DWRITE_TEXT_ALIGNMENT_TRAILING,
        (_, TextAlign::Center) => DWRITE_TEXT_ALIGNMENT_CENTER,
    };
    let direction = if style.rtl {
        DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
    } else {
        DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
    };
    unsafe {
        let format = context
            .dwrite_factory
            .CreateTextFormat(
                PCWSTR(font.as_ptr()),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                style.size_dip(),
                PCWSTR(locale.as_ptr()),
            )
            .map_err(|_| "test format unavailable")?;
        format
            .SetReadingDirection(direction)
            .map_err(|_| "direction failed")?;
        format
            .SetTextAlignment(alignment)
            .map_err(|_| "alignment failed")?;
        format
            .SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)
            .map_err(|_| "paragraph failed")?;
        format
            .SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)
            .map_err(|_| "wrap failed")?;
        if format.GetWordWrapping() != DWRITE_WORD_WRAPPING_WRAP
            || format.GetParagraphAlignment() != DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            || format.GetReadingDirection() != direction
            || format.GetTextAlignment() != alignment
            || format.GetFontWeight() != weight
            || (format.GetFontSize() - style.size_dip()).abs() > EPS
        {
            return Err("test format differs from requested style");
        }
        Ok(format)
    }
}

const PADDING_OPTIONS: [f32; 4] = [6.0, 8.0, 10.0, 12.0];
const LOGICAL_EXTENT: &str = "logical text extent exceeds final padded layout";
const INK_EXTENT: &str = "visible ink exceeds outer padding";
const INK_MARGIN: f32 = 0.5;
const EPS: f32 = 0.01;
const MAX_LAYOUT_DIP: f32 = 1_000_000.0;
const MAX_TEXT_UTF16: usize = 32_767;

/// The exact prepared layout is measured once, checked in its final box, and
/// drawn at the same origin inside a padded readout. Its outer box, not the
/// inner layout, is the clip: this reserves room for positive glyph overhangs
/// instead of silently clipping them at a left-/right-aligned layout edge.
struct PreparedRun {
    role: MeasuredTextRole,
    text: String,
    style: MeasuredTextStyle,
    outer_w: f32,
    outer_h: f32,
    ink_pad: f32,
    line_count: u32,
    utf16_count: usize,
    layout: IDWriteTextLayout,
}

impl PreparedRun {
    fn measurement(&self) -> TextMeasurement {
        TextMeasurement {
            // Conservative full outer-box extent, after checking logical
            // metrics and visible ink bounds inside it.
            used_width: self.outer_w,
            occupied_height: self.outer_h,
            complete: true,
        }
    }
}

fn prepare_native_run(
    d2d: &mut NativeContext,
    request: MeasureRequest<'_>,
) -> Result<PreparedRun, &'static str> {
    // Increase real inner inset and remeasure only when actual logical/ink
    // extents exceed it. Never change the safety margin, text, font size,
    // line completeness or trim requirement. A bounded exhaustion refuses.
    let mut last = LOGICAL_EXTENT;
    for pad in PADDING_OPTIONS {
        match prepare_with_padding(d2d, request, pad) {
            Ok(run) => {
                #[cfg(test)]
                if pad > PADDING_OPTIONS[0] {
                    println!(
                        "STANDALONE_NATIVE_ADAPTIVE_PADDING_PASS role={:?} pad={pad}",
                        request.role
                    );
                }
                return Ok(run);
            }
            Err(error) if error == LOGICAL_EXTENT || error == INK_EXTENT => {
                last = error;
            }
            Err(error) => return Err(error),
        }
    }
    Err(last)
}

fn prepare_with_padding(
    d2d: &mut NativeContext,
    request: MeasureRequest<'_>,
    ink_pad: f32,
) -> Result<PreparedRun, &'static str> {
    if !request.width.is_finite()
        || request.width <= ink_pad * 2.0 + 1.0
        || request.width > 8192.0
        || request.text.trim().is_empty()
    {
        return Err("invalid text box or blank text");
    }
    let utf16_count = request.text.encode_utf16().count();
    if utf16_count > MAX_TEXT_UTF16 {
        return Err("text exceeds native adapter bound");
    }
    let utf16: Vec<u16> = request.text.encode_utf16().collect();
    let format = checked_home_format(d2d, request.style)?;
    let inner_w = request.width - ink_pad * 2.0;

    unsafe {
        // First obtain the complete height without a short vertical box.
        let probe = d2d
            .dwrite_factory
            .CreateTextLayout(&utf16, &format, inner_w, MAX_LAYOUT_DIP)
            .map_err(|_| "initial layout failed")?;
        let mut initial = DWRITE_TEXT_METRICS::default();
        probe
            .GetMetrics(&mut initial)
            .map_err(|_| "initial metrics failed")?;
        if !initial.top.is_finite() || !initial.height.is_finite() || initial.height <= 0.0 {
            return Err("invalid initial metrics");
        }
        let outer_h = (initial.top.max(0.0) + initial.height + ink_pad * 2.0).ceil();
        if !outer_h.is_finite() || outer_h > MAX_LAYOUT_DIP {
            return Err("text height exceeds native adapter bound");
        }
        let inner_h = outer_h - ink_pad * 2.0;
        // Recreate with the final measured height. Keep this exact object
        // for drawing instead of trusting a separate, shorter draw layout.
        let layout = d2d
            .dwrite_factory
            .CreateTextLayout(&utf16, &format, inner_w, inner_h)
            .map_err(|_| "final layout failed")?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        layout
            .GetMetrics(&mut metrics)
            .map_err(|_| "final metrics failed")?;
        if ![
            metrics.left,
            metrics.top,
            metrics.width,
            metrics.widthIncludingTrailingWhitespace,
            metrics.height,
            metrics.layoutWidth,
            metrics.layoutHeight,
        ].iter().all(|v| v.is_finite())
            || metrics.width <= 0.0
            || metrics.height <= 0.0
            // The draw clips only to the padded outer readout. A small
            // alignment/formatting spill from the inner layout may use that
            // real padding, but must leave the same safety margin as ink.
            || metrics.left < -(ink_pad - INK_MARGIN)
            || metrics.top < -(ink_pad - INK_MARGIN)
            || metrics.left + metrics.width > inner_w + ink_pad - INK_MARGIN
            || metrics.top + metrics.height > inner_h + ink_pad - INK_MARGIN
            || (metrics.layoutWidth - inner_w).abs() > EPS
            || (metrics.layoutHeight - inner_h).abs() > EPS
        {
            #[cfg(test)]
            eprintln!("NATIVE_LOGICAL_EXTENT_REFUSED role={:?} inner={inner_w}x{inner_h} metrics={metrics:?}", request.role);
            return Err(LOGICAL_EXTENT);
        }
        if metrics.left < -EPS
            || metrics.top < -EPS
            || metrics.left + metrics.width > inner_w + EPS
            || metrics.top + metrics.height > inner_h + EPS
        {
            #[cfg(test)]
            println!("NATIVE_INNER_EXTENT_USES_PADDING role={:?} inner={inner_w}x{inner_h} metrics={metrics:?}", request.role);
        }

        // GetLineMetrics lengths include whitespace/newline positions. The
        // complete UTF-16 range must be represented, and no line trimmed.
        let line_count = metrics.lineCount as usize;
        if line_count == 0 || line_count > utf16.len() + 1 {
            return Err("invalid line count");
        }
        let mut lines = vec![DWRITE_LINE_METRICS::default(); line_count];
        let mut actual = 0;
        layout
            .GetLineMetrics(Some(&mut lines), &mut actual)
            .map_err(|_| "line metrics failed")?;
        if actual != metrics.lineCount
            || lines.iter().map(|line| line.length as usize).sum::<usize>() != utf16.len()
            || lines.iter().any(|line| {
                line.isTrimmed.as_bool()
                    || !line.height.is_finite()
                    || line.height <= 0.0
                    || !line.baseline.is_finite()
            })
        {
            return Err("incomplete or trimmed text");
        }
        let ink = layout
            .GetOverhangMetrics()
            .map_err(|_| "ink metrics failed")?;
        if [ink.left, ink.top, ink.right, ink.bottom]
            .iter()
            .any(|edge| !edge.is_finite() || *edge > ink_pad - INK_MARGIN)
        {
            #[cfg(test)]
            eprintln!(
                "NATIVE_INK_EXTENT_REFUSED role={:?} ink={ink:?}",
                request.role
            );
            return Err(INK_EXTENT);
        }

        Ok(PreparedRun {
            role: request.role,
            text: request.text.to_owned(),
            style: request.style,
            outer_w: request.width,
            outer_h,
            ink_pad,
            line_count: metrics.lineCount,
            utf16_count,
            layout,
        })
    }
}

fn measured_row<'a>(
    context: &mut NativeContext,
    input: HomeRowInput<'a>,
    percent: f32,
    width: f32,
    current: bool,
) -> (MeasuredHomeRow<'a>, Vec<PreparedRun>) {
    let mut runs = Vec::new();
    let mut failure = None;
    let row = measure_home_row(
        input,
        TextScale::from_percent(percent).unwrap(),
        12.0,
        12.0,
        width,
        current,
        &mut |request| match prepare_native_run(context, request) {
            Ok(run) => {
                let m = run.measurement();
                runs.push(run);
                Some(m)
            }
            Err(error) => {
                failure = Some((request.role, error));
                None
            }
        },
    )
    .unwrap_or_else(|error| panic!("native row {percent}% width {width}: {error:?}, {failure:?}"));
    assert_eq!(row.runs.len(), runs.len());
    for (placed, run) in row.runs.iter().zip(&runs) {
        assert_eq!(placed.text, run.text);
        assert_eq!(placed.role, run.role);
        assert_eq!(placed.style, run.style);
        assert_eq!(run.utf16_count, placed.text.encode_utf16().count());
        assert!(run.line_count > 0);
        assert_eq!((run.outer_w, run.outer_h), (placed.rect.w, placed.rect.h));
        assert_eq!(row.rect.intersect(placed.rect), Some(placed.rect));
    }
    (row, runs)
}

fn exact_run(placed: &measured_text_flow::PlacedText<'_>, run: &PreparedRun) -> bool {
    placed.text == run.text
        && placed.role == run.role
        && placed.style == run.style
        && (placed.rect.w - run.outer_w).abs() <= EPS
        && (placed.rect.h - run.outer_h).abs() <= EPS
        && placed.text.encode_utf16().count() == run.utf16_count
}

fn render_checked_row(
    context: &NativeContext,
    row: &MeasuredHomeRow<'_>,
    runs: &[PreparedRun],
) -> Result<Vec<u8>, String> {
    if row.runs.len() != runs.len()
        || !row
            .runs
            .iter()
            .zip(runs)
            .all(|(placed, run)| exact_run(placed, run))
    {
        return Err("missing or mismatched checked run".into());
    }
    let width = (row.rect.right() + 12.0).ceil() as u32;
    let height = (row.rect.bottom() + 12.0).ceil() as u32;
    if width == 0 || height == 0 || width > 2048 || height > 4096 {
        return Err("test bitmap bound".into());
    }
    let white = D2D1_COLOR_F {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    let ink = D2D1_COLOR_F {
        r: 0.08,
        g: 0.10,
        b: 0.14,
        a: 1.0,
    };
    unsafe {
        let bitmap = context
            .wic
            .CreateBitmap(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnDemand,
            )
            .map_err(|e| e.to_string())?;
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
        let target = context
            .d2d_factory
            .CreateWicBitmapRenderTarget(&bitmap, &props)
            .map_err(|e| e.to_string())?;
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let brush = target
            .CreateSolidColorBrush(&white, None)
            .map_err(|e| e.to_string())?;
        target.BeginDraw();
        target.FillRectangle(
            &d2d_rect(Rect::new(0.0, 0.0, width as f32, height as f32)),
            &brush,
        );
        brush.SetColor(&ink);
        for (placed, run) in row.runs.iter().zip(runs) {
            target.PushAxisAlignedClip(&d2d_rect(placed.rect), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            target.DrawTextLayout(
                D2D_POINT_2F {
                    x: placed.rect.x + run.ink_pad,
                    y: placed.rect.y + run.ink_pad,
                },
                &run.layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            target.PopAxisAlignedClip();
        }
        target.EndDraw(None, None).map_err(|e| e.to_string())?;
        let stride = width * 4;
        let mut pixels = vec![0u8; (stride * height) as usize];
        bitmap
            .CopyPixels(core::ptr::null(), stride, &mut pixels)
            .map_err(|e| e.to_string())?;
        assert_eq!(&pixels[..4], &[255, 255, 255, 255]);
        let mut seen = vec![false; runs.len()];
        for y in 0..height {
            for x in 0..width {
                let index = ((y * width + x) * 4) as usize;
                let px = &pixels[index..index + 4];
                assert_eq!(px[3], 255);
                if px[..3].iter().any(|c| *c < 200) {
                    let center_x = x as f32 + 0.5;
                    let center_y = y as f32 + 0.5;
                    let at = row
                        .runs
                        .iter()
                        .position(|p| p.rect.contains(center_x, center_y))
                        .expect("dark ink must be inside an original measured run");
                    seen[at] = true;
                }
            }
        }
        assert!(
            seen.into_iter().all(|v| v),
            "each measured run draws actual ink"
        );
        Ok(pixels)
    }
}

// Canonical stage7 Home text is supplied as an inert fixture, not a second
// product source or evidence of accessing drives/products.
fn canonical_goals() -> [(HomeGoal, &'static str, &'static str); 13] {
    use HomeGoal::*;
    [
        (Clean, "فضّي مساحة", "ترشيحات للقرص اللي تختاره."),
        (
            InspectDrives,
            "استعرض الأقراص",
            "حصر الأسماء عبر أقراص NTFS الثابتة.",
        ),
        (
            RecoverDeleted,
            "دوّر على ملفات اتحذفت",
            "فحص للمحذوف في ويندوز حتى لو برّه فضّي.",
        ),
        (
            ArchiveFiles,
            "اعمل نسخة أو استعد منها",
            "أرشيف محلي لملفاتك، مش للبرامج.",
        ),
        (
            MoveApps,
            "انقل برنامج لقرص تاني",
            "برامج ينفع تتنقل جوّه نفس الجهاز.",
        ),
        (
            BrowseIndexedFiles,
            "افتح شجرة الملفات",
            "شوف أحجام الملفات المفهرسة.",
        ),
        (
            VerifyDuplicates,
            "تحقّق من الملفات المتكررة",
            "قارن ملفات تختارها بنفسك.",
        ),
        (
            MoveFolders,
            "انقل مجلد شخصي",
            "زي مجلد التنزيلات أو المستندات.",
        ),
        (
            InspectDiskHealth,
            "راجع صحة الأقراص",
            "افتح معلومات حالة الأقراص.",
        ),
        (
            ProtectFiles,
            "افتح أدوات الحماية",
            "خيارات خزنة الملفات وصورة القرص.",
        ),
        (
            CopyFromOfflineDisk,
            "انسخ ملفات من قرص موصّل",
            "راجع ملفات الجهاز التاني.",
        ),
        (
            ProductKeys,
            "افتح صفحة مفاتيح المنتجات",
            "عرض وتصدير المفاتيح المتاحة.",
        ),
        (Settings, "افتح الإعدادات", "اضبط المظهر وخيارات فضّي."),
    ]
}

#[test]
fn stage7_home_standalone_native_all_goal_readouts_150_225() {
    let (_com, mut native) = native_context();
    for percent in [150.0, 225.0] {
        for width in [352.0, 532.0] {
            let mut count = 0;
            for (goal, title, detail) in canonical_goals() {
                let input = HomeRowInput {
                    kind: HomeRowKind::Goal(goal),
                    title,
                    detail,
                    disclosure_state: None,
                };
                let (row, runs) = measured_row(&mut native, input, percent, width, true);
                assert_eq!(row.identity(), Some(UiAction::OpenHomeGoal(goal)));
                assert_eq!(row.pointer_identity(row.rect), row.identity());
                assert!(row
                    .pointer_identity(Rect::new(
                        row.rect.x,
                        row.rect.y,
                        row.rect.w,
                        row.rect.h - 1.0
                    ))
                    .is_none());
                assert_eq!(runs[0].text, title);
                assert_eq!(runs[1].text, detail);
                assert!(runs.iter().all(|r| r.style.rtl && r.style.full_wrap));
                assert!(row.runs[0].rect.bottom() < row.runs[1].rect.y);
                render_checked_row(&native, &row, &runs).unwrap();
                count += 1;
            }
            assert_eq!(count, 13);
            println!("STANDALONE_HOME_GOAL_DWRITE_WIC_PASS percent={percent} width={width} goals={count}");
        }
    }
}

#[test]
fn stage7_home_standalone_native_disclosure_wrap_and_fail_closed() {
    let (_com, mut native) = native_context();
    for percent in [150.0, 225.0] {
        for width in [352.0, 532.0] {
            for disclosure_state in ["المهام الإضافية مفتوحة", "المهام الإضافية مخفية"]
            {
                let input=HomeRowInput{
                    kind:HomeRowKind::Disclosure,title:"مهام تانية",
                    detail:"الملفات المتكررة، حالة الأقراص، والإعدادات. نص صناعي طويل للمراجعة يلتف بالكامل من غير اختصار أو قصّ. هذه تفاصيل إضافية لا تؤدي لأي عملية.",
                    disclosure_state:Some(disclosure_state),
                };
                let (row, runs) = measured_row(&mut native, input, percent, width, true);
                assert_eq!(runs.len(), 3);
                assert!(runs[1].line_count > 1, "long Arabic detail must wrap");
                assert_eq!(row.identity(), Some(UiAction::ToggleHomeTasks));
                assert_eq!(runs[2].text, disclosure_state);
                render_checked_row(&native, &row, &runs).unwrap();
                assert!(render_checked_row(&native, &row, &runs[..2]).is_err());
                let (stale, stale_runs) = measured_row(&mut native, input, percent, width, false);
                assert!(stale.identity().is_none() && stale.pointer_identity(stale.rect).is_none());
                render_checked_row(&native, &stale, &stale_runs).unwrap();
                for reject in [
                    MeasuredTextRole::HomeDisclosureTitle,
                    MeasuredTextRole::HomeDisclosureDetail,
                    MeasuredTextRole::HomeDisclosureState,
                ] {
                    let stopped = measure_home_row(
                        input,
                        TextScale::from_percent(percent).unwrap(),
                        12.0,
                        12.0,
                        width,
                        true,
                        &mut |request| {
                            if request.role == reject {
                                return None;
                            }
                            prepare_native_run(&mut native, request)
                                .ok()
                                .map(|r| r.measurement())
                        },
                    );
                    assert_eq!(
                        stopped,
                        Err(measured_text_flow::FlowError::MeasurementUnavailable)
                    );
                }
                let (wrong, wrong_runs) = measured_row(
                    &mut native,
                    HomeRowInput {
                        detail: "تفاصيل مختلفة عن النص الأصلي.",
                        ..input
                    },
                    percent,
                    width,
                    true,
                );
                assert!(wrong.identity().is_some());
                assert!(render_checked_row(&native, &row, &wrong_runs).is_err());
            }
        }
    }
    println!("STANDALONE_HOME_DISCLOSURE_WRAP_FAIL_CLOSED_PASS");
}
