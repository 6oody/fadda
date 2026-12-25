//! Test-only native bridge from the held measured Transfer flow to DirectWrite.
//!
//! Uses the existing D2dResources font cache and format key. It does NOT
//! change the default renderer, native window, app settings, or Text Size
//! provider. All callers here use synthetic text and in-memory WIC bitmaps.

use super::*;
use crate::transfer_text_flow::{
    measure_safety_flow, FlowError, MeasureRequest, MeasuredSafetyFlow, SafetyAction, SafetyText,
    TextMeasurement, TextScale, TransferTextRole, TransferTextStyle,
};
use windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE;
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextLayout, DWRITE_LINE_METRICS, DWRITE_TEXT_METRICS,
};

const INK_PAD: f32 = 6.0;
const INK_MARGIN: f32 = 0.5;
const EPS: f32 = 0.01;
const MAX_LAYOUT_DIP: f32 = 1_000_000.0;
const MAX_TEXT_UTF16: usize = 32_767;

/// The exact prepared layout is measured once, checked in its final box, and
/// drawn at the same origin inside a padded readout. Its outer box, not the
/// inner layout, is the clip: this reserves room for positive glyph overhangs
/// instead of silently clipping them at a left-/right-aligned layout edge.
struct PreparedRun {
    role: TransferTextRole,
    text: String,
    style: TransferTextStyle,
    outer_w: f32,
    outer_h: f32,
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

fn checked_transfer_format(
    d2d: &mut D2dResources,
    style: TransferTextStyle,
) -> Result<IDWriteTextFormat, &'static str> {
    if !style.full_wrap || style.size_tenths == 0 {
        return Err("unsupported wrapping or font size");
    }
    let format = d2d
        .text_format(TextFormatKey {
            size_tenths: style.size_tenths,
            weight: style.weight,
            rtl: style.rtl,
            align: style.align,
            valign: VAlign::Top,
            wrap: true,
        })
        .ok_or("production format unavailable")?;
    let expected_weight = match style.weight {
        TextWeight::Regular => DWRITE_FONT_WEIGHT_NORMAL,
        TextWeight::SemiBold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
        TextWeight::Bold => DWRITE_FONT_WEIGHT_BOLD,
    };
    let expected_align = match (style.rtl, style.align) {
        (true, TextAlign::Right) | (false, TextAlign::Left) => DWRITE_TEXT_ALIGNMENT_LEADING,
        (true, TextAlign::Left) | (false, TextAlign::Right) => DWRITE_TEXT_ALIGNMENT_TRAILING,
        (_, TextAlign::Center) => DWRITE_TEXT_ALIGNMENT_CENTER,
    };
    let expected_direction = if style.rtl {
        DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
    } else {
        DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
    };
    // The existing production formatter does not propagate every setter
    // result. Validate the settings used by this candidate before measuring.
    unsafe {
        if format.GetWordWrapping() != DWRITE_WORD_WRAPPING_WRAP
            || format.GetParagraphAlignment() != DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            || format.GetReadingDirection() != expected_direction
            || format.GetTextAlignment() != expected_align
            || format.GetFontWeight() != expected_weight
            || (format.GetFontSize() - style.size_dip()).abs() > EPS
        {
            return Err("production format does not match requested style");
        }
    }
    Ok(format)
}

fn prepare_native_run(
    d2d: &mut D2dResources,
    request: MeasureRequest<'_>,
) -> Result<PreparedRun, &'static str> {
    if !request.width.is_finite()
        || request.width <= INK_PAD * 2.0 + 1.0
        || request.width > 8192.0
        || request.text.trim().is_empty()
    {
        return Err("invalid text box or blank text");
    }
    let utf16_count = request.text.encode_utf16().count();
    if utf16_count > MAX_TEXT_UTF16 {
        return Err("text exceeds native adapter bound");
    }
    let utf16 = to_utf16(request.text);
    let format = checked_transfer_format(d2d, request.style)?;
    let inner_w = request.width - INK_PAD * 2.0;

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
        let outer_h = (initial.top.max(0.0) + initial.height + INK_PAD * 2.0).ceil();
        if !outer_h.is_finite() || outer_h > MAX_LAYOUT_DIP {
            return Err("text height exceeds native adapter bound");
        }
        let inner_h = outer_h - INK_PAD * 2.0;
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
            || metrics.left < -(INK_PAD - INK_MARGIN)
            || metrics.top < -(INK_PAD - INK_MARGIN)
            || metrics.left + metrics.width > inner_w + INK_PAD - INK_MARGIN
            || metrics.top + metrics.height > inner_h + INK_PAD - INK_MARGIN
            || (metrics.layoutWidth - inner_w).abs() > EPS
            || (metrics.layoutHeight - inner_h).abs() > EPS
        {
            eprintln!("NATIVE_LOGICAL_EXTENT_REFUSED role={:?} inner={inner_w}x{inner_h} metrics={metrics:?}", request.role);
            return Err("logical text extent exceeds final padded layout");
        }
        if metrics.left < -EPS
            || metrics.top < -EPS
            || metrics.left + metrics.width > inner_w + EPS
            || metrics.top + metrics.height > inner_h + EPS
        {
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
            .any(|edge| !edge.is_finite() || *edge > INK_PAD - INK_MARGIN)
        {
            eprintln!(
                "NATIVE_INK_EXTENT_REFUSED role={:?} ink={ink:?}",
                request.role
            );
            return Err("visible ink exceeds outer padding");
        }

        Ok(PreparedRun {
            role: request.role,
            text: request.text.to_owned(),
            style: request.style,
            outer_w: request.width,
            outer_h,
            line_count: metrics.lineCount,
            utf16_count,
            layout,
        })
    }
}

fn draw_run(
    target: &ID2D1RenderTarget,
    brush: &ID2D1SolidColorBrush,
    run: &PreparedRun,
    rect: Rect,
) {
    assert!((rect.w - run.outer_w).abs() <= EPS);
    assert!((rect.h - run.outer_h).abs() <= EPS);
    unsafe {
        brush.SetColor(&to_d2d_color(Color::rgb(20, 25, 35)));
        target.PushAxisAlignedClip(&to_d2d_rect(rect), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        target.DrawTextLayout(
            to_d2d_pt(rect.x + INK_PAD, rect.y + INK_PAD),
            &run.layout,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
        );
        target.PopAxisAlignedClip();
    }
}

struct ComOwned;

impl Drop for ComOwned {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn headless() -> (ComOwned, D2dResources, IWICImagingFactory) {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .expect("initialize test COM");
        let com = ComOwned;
        let resources = D2dResources::new().expect("native DirectWrite resources");
        let wic = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
            .expect("headless WIC");
        (com, resources, wic)
    }
}

fn build_measured<'a>(
    d2d: &mut D2dResources,
    rows: &[SafetyText<'a>],
    action: SafetyAction<'a>,
    percent: f32,
    width: f32,
) -> (MeasuredSafetyFlow<'a>, Vec<PreparedRun>) {
    let mut runs = Vec::new();
    let mut failed = None;
    let flow = measure_safety_flow(
        rows,
        Some(action),
        TextScale::from_percent(percent).unwrap(),
        width,
        |request| match prepare_native_run(d2d, request) {
            Ok(run) => {
                let measurement = run.measurement();
                runs.push(run);
                Some(measurement)
            }
            Err(error) => {
                failed = Some((request.role, error));
                None
            }
        },
    )
    .unwrap_or_else(|error| panic!("native measure {percent}% {width} DIP: {error:?}, {failed:?}"));
    assert_eq!(runs.len(), rows.len() + 1);
    for (run, placed) in runs.iter().zip(&flow.text) {
        assert_eq!(
            (run.role, run.text.as_str(), run.style),
            (placed.role, placed.text, placed.style)
        );
        assert_eq!(run.utf16_count, placed.text.encode_utf16().count());
        assert_eq!((run.outer_w, run.outer_h), (placed.rect.w, placed.rect.h));
        assert!(run.line_count > 0);
    }
    let placed = flow.action.as_ref().unwrap();
    let action_run = runs.last().unwrap();
    assert_eq!(action_run.role, TransferTextRole::ActionLabel);
    assert_eq!(action_run.text, placed.label.text);
    assert_eq!(action_run.style, placed.label.style);
    assert_eq!(
        action_run.utf16_count,
        placed.label.text.encode_utf16().count()
    );
    assert_eq!(
        (action_run.outer_w, action_run.outer_h),
        (placed.label.rect.w, placed.label.rect.h)
    );
    (flow, runs)
}

/// Render the test-only candidate to an in-memory 96 DPI WIC bitmap. No
/// HWND, file, clipboard, OS setting, or production scene is changed.
fn render_candidate(
    d2d: &D2dResources,
    wic: &IWICImagingFactory,
    flow: &MeasuredSafetyFlow<'_>,
    runs: &[PreparedRun],
    height: u32,
    offset: f32,
) -> Vec<u8> {
    let width = flow.card.w as u32;
    let view = flow.view(height as f32, offset).unwrap();
    unsafe {
        let bitmap = wic
            .CreateBitmap(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnDemand,
            )
            .expect("synthetic WIC bitmap");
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
        let target = d2d
            .d2d_factory
            .CreateWicBitmapRenderTarget(&bitmap, &props)
            .expect("synthetic WIC render target");
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let brush = target
            .CreateSolidColorBrush(&to_d2d_color(Color::WHITE), None)
            .expect("synthetic brush");
        target.BeginDraw();
        target.FillRectangle(&to_d2d_rect(view.viewport), &brush);
        target.PushAxisAlignedClip(
            &to_d2d_rect(view.viewport),
            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
        for (index, placed) in flow.text.iter().enumerate() {
            if view.visible_text(index).is_some() {
                let rect = Rect::new(
                    placed.rect.x,
                    placed.rect.y - view.scroll,
                    placed.rect.w,
                    placed.rect.h,
                );
                draw_run(&target, &brush, &runs[index], rect);
            }
        }
        let action = flow.action.as_ref().unwrap();
        let label = action.label.rect;
        let rect = Rect::new(label.x, label.y - view.scroll, label.w, label.h);
        if view.viewport.intersect(rect).is_some() {
            draw_run(&target, &brush, runs.last().unwrap(), rect);
        }
        target.PopAxisAlignedClip();
        target
            .EndDraw(None, None)
            .expect("draw synthetic candidate");
        let stride = width * 4;
        let mut pixels = vec![0u8; (stride * height) as usize];
        bitmap
            .CopyPixels(core::ptr::null(), stride, &mut pixels)
            .expect("read synthetic pixels");
        pixels
    }
}

// This is a minimal rendered-ink sanity check, not glyph-by-glyph proof.
fn has_dark_ink(pixels: &[u8], width: u32, height: u32, rect: Rect) -> bool {
    let x0 = (rect.x.ceil().max(0.0) as u32).min(width);
    let x1 = (rect.right().floor().max(0.0) as u32).min(width);
    let y0 = (rect.y.ceil().max(0.0) as u32).min(height);
    let y1 = (rect.bottom().floor().max(0.0) as u32).min(height);
    (y0..y1).any(|y| {
        (x0..x1).any(|x| {
            let i = ((y * width + x) * 4) as usize;
            pixels[i + 3] == 255 && pixels[i..i + 3].iter().any(|c| *c < 160)
        })
    })
}

fn verify_readout_and_hits(
    d2d: &D2dResources,
    wic: &IWICImagingFactory,
    flow: &MeasuredSafetyFlow<'_>,
    runs: &[PreparedRun],
    viewport: u32,
    identity: &UiAction,
    enabled: bool,
) {
    let max = flow.view(viewport as f32, 0.0).unwrap().max_scroll;
    let mut covered: Vec<_> = flow.text.iter().map(|row| row.rect.y).collect();
    let mut ink_seen = vec![false; flow.text.len()];
    let mut offset = 0.0;
    loop {
        let view = flow.view(viewport as f32, offset).unwrap();
        let pixels = render_candidate(d2d, wic, flow, runs, viewport, offset);
        assert_eq!(&pixels[..4], &[255, 255, 255, 255]);
        for (i, end) in covered.iter_mut().enumerate() {
            if let Some(visible) = view.visible_text(i) {
                assert!(visible.y + view.scroll <= *end + EPS);
                *end = end.max(visible.bottom() + view.scroll);
                assert_eq!(
                    view.hit_test(visible.x + visible.w / 2.0, visible.y + visible.h / 2.0),
                    None
                );
                ink_seen[i] |= has_dark_ink(&pixels, flow.card.w as u32, viewport, visible);
            }
        }
        if let Some((rect, actual)) = view.pointer_target() {
            assert!(enabled);
            assert_eq!(actual, identity);
            assert_eq!(
                view.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
                Some(identity)
            );
        }
        if offset == max {
            break;
        }
        offset = (offset + viewport as f32 * 0.5).min(max);
    }
    for (row, end) in flow.text.iter().zip(covered) {
        assert!((row.rect.bottom() - end).abs() <= EPS);
    }
    assert!(ink_seen.into_iter().all(|seen| seen));

    let start = flow.view(viewport as f32, 0.0).unwrap();
    if enabled {
        let reveal = start.scroll_to_action().unwrap();
        let view = flow.view(viewport as f32, reveal).unwrap();
        let (rect, actual) = view.pointer_target().unwrap();
        assert_eq!(actual, identity);
        assert_eq!(
            view.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
            Some(identity)
        );
        let action = flow.action.as_ref().unwrap();
        let partial = action.rect.y + action.rect.h / 2.0 - viewport as f32;
        if partial >= 0.0 && partial <= max {
            let view = flow.view(viewport as f32, partial).unwrap();
            assert!(view.pointer_target().is_none());
            assert_eq!(
                view.hit_test(action.rect.x + 1.0, viewport as f32 - 1.0),
                None
            );
        }
    } else {
        assert!(start.scroll_to_action().is_none());
        assert!(flow
            .view(viewport as f32, max)
            .unwrap()
            .pointer_target()
            .is_none());
    }
}

fn row(role: TransferTextRole, text: &str) -> SafetyText<'_> {
    SafetyText { role, text }
}

#[test]
fn archive_native_measured_warnings_path_100_150_225_100() {
    use TransferTextRole::*;
    let (_com, mut native, wic) = headless();
    let path = format!(
        r"H:\FaddaData\backups\مَلَفّات مشروع عربي😀\{}",
        "LongSyntheticComponent".repeat(10)
    );
    let rows = [
        row(CardTitle, "اعمل نسخة من ملفاتك"),
        row(Body, "بيجمع الملفات اللي يقدر يقراها من المستندات وسطح المكتب والصور. انقل ملف النسخة بنفسك."),
        row(ArchiveFidelityNote, "المحتوى الأساسي للملفات العادية بس. من غير تدفقات بيانات NTFS إضافية، أو تواريخ تعديل، أو مجلدات فاضية."),
        row(ArchivePrivacyWarning, "ملف النسخة غير مشفّر. احفظه في مكان خاص."),
        row(ArchivePathLabel, "مكان حفظ النسخة الجاية"),
        row(ArchivePath, &path),
    ];
    let create = UiAction::CreatePersonalBackup("H".into());
    let confirm = UiAction::ConfirmArchiveTarget("H".into());
    for (width, viewport) in [(532.0, 560), (352.0, 460)] {
        for (identity, label) in [
            (&create, "إنشاء نسخة ملفات"),
            (&confirm, "اعتمد قرص الأرشيف"),
        ] {
            let action = SafetyAction {
                label,
                action: identity,
                enabled: true,
            };
            let mut layouts = Vec::new();
            for percent in [100.0, 150.0, 225.0, 100.0] {
                let (flow, runs) = build_measured(&mut native, &rows, action, percent, width);
                assert!(runs[5].line_count > 1, "long unbroken path really wraps");
                assert_eq!(flow.text[5].text, path);
                verify_readout_and_hits(&native, &wic, &flow, &runs, viewport, identity, true);
                println!(
                    "NATIVE_ARCHIVE_REFLOW {width} DIP {percent}% height={} path_lines={}",
                    flow.card.h, runs[5].line_count
                );
                layouts.push(flow);
            }
            assert!(layouts[0].card.h < layouts[1].card.h);
            assert!(layouts[1].card.h < layouts[2].card.h);
            assert_eq!(layouts[0], layouts[3]);
        }
    }
}

#[test]
fn rescue_native_measured_source_and_target_100_150_225_100() {
    use TransferTextRole::*;
    let (_com, mut native, wic) = headless();
    let source = format!(
        r"E:\Users\أحمد\Documents\{}",
        "SyntheticSourceFolder".repeat(8)
    );
    let target = format!(
        r"G:\FaddaRescue\أحمد\مُجَلَّد محلي\{}",
        "SyntheticDestinationFolder".repeat(10)
    );
    let rows = [
        row(RescueDestinationWarning, "الحفظ في مجلد جديد:"),
        row(RescueDestinationRoot, r"G:\FaddaRescue"),
        row(Body, "أحمد / المستندات"),
        row(RescueSourcePath, &source),
        row(RescuePathLabel, "مسار الحفظ المقصود:"),
        row(RescueTargetPath, &target),
    ];
    let copy = UiAction::RescueOfflineProfile(3);
    let action = SafetyAction {
        label: "نسخ إلى G:",
        action: &copy,
        enabled: true,
    };
    for (width, viewport) in [(532.0, 560), (352.0, 460)] {
        let mut layouts = Vec::new();
        for percent in [100.0, 150.0, 225.0, 100.0] {
            let (flow, runs) = build_measured(&mut native, &rows, action, percent, width);
            assert!(runs[3].line_count > 1 && runs[5].line_count > 1);
            assert_eq!(flow.text[3].text, source);
            assert_eq!(flow.text[5].text, target);
            verify_readout_and_hits(&native, &wic, &flow, &runs, viewport, &copy, true);
            println!("NATIVE_RESCUE_REFLOW {width} DIP {percent}% height={} source_lines={} target_lines={}", flow.card.h, runs[3].line_count, runs[5].line_count);
            layouts.push(flow);
        }
        assert!(layouts[0].card.h < layouts[1].card.h);
        assert!(layouts[1].card.h < layouts[2].card.h);
        assert_eq!(layouts[0], layouts[3]);
    }
}

#[test]
fn native_measure_refuses_unavailable_inputs_and_disabled_rescue_hits() {
    use TransferTextRole::*;
    let (_com, mut native, wic) = headless();
    let copy = UiAction::RescueOfflineProfile(3);
    let disabled = SafetyAction {
        label: "نسخ إلى G:",
        action: &copy,
        enabled: false,
    };
    for warning in ["قرص الحفظ G: غير متاح.", "اختار مصدر غير G: للحفظ."]
    {
        let rows = [
            row(RescueDestinationWarning, warning),
            row(RescueDestinationRoot, r"G:\FaddaRescue"),
            row(RescueSourcePath, r"E:\Users\أحمد\Documents\ملفات"),
        ];
        for percent in [100.0, 150.0, 225.0, 100.0] {
            let (flow, runs) = build_measured(&mut native, &rows, disabled, percent, 352.0);
            verify_readout_and_hits(&native, &wic, &flow, &runs, 460, &copy, false);
            assert_eq!(
                measure_safety_flow(
                    &rows,
                    Some(SafetyAction {
                        enabled: true,
                        ..disabled
                    }),
                    TextScale::from_percent(percent).unwrap(),
                    352.0,
                    |_| panic!("missing required safety readout must refuse before measurement")
                ),
                Err(FlowError::MissingRequiredReadout)
            );
        }
    }

    let style = ArchivePath.style(TextScale::from_percent(225.0).unwrap());
    let request = MeasureRequest {
        role: ArchivePath,
        text: r"H:\ملفات",
        style,
        width: 320.0,
    };
    let oversized = "x".repeat(MAX_TEXT_UTF16 + 1);
    for invalid in [
        MeasureRequest {
            width: 10.0,
            ..request
        },
        MeasureRequest {
            width: f32::NAN,
            ..request
        },
        MeasureRequest {
            text: "",
            ..request
        },
        MeasureRequest {
            text: &oversized,
            ..request
        },
        MeasureRequest {
            style: TransferTextStyle {
                full_wrap: false,
                ..style
            },
            ..request
        },
    ] {
        assert!(prepare_native_run(&mut native, invalid).is_err());
    }
    println!("NATIVE_TRANSFER_BLOCKED_INPUTS_AND_DISABLED_ACTIONS_PASS");
}
