//! Checked native Transfer text layouts and scene-scoped prepared frame ownership.
//! The live feature is not activated by the provider until full UX coverage is verified.

use super::*;
use crate::transfer_text_flow::{
    MeasureRequest, TextMeasurement, TextScale, TransferTextRole, TransferTextStyle,
};
use windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE;
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextLayout, DWRITE_LINE_METRICS, DWRITE_TEXT_METRICS,
};

const PADDING_OPTIONS: [f32; 4] = [6.0, 8.0, 10.0, 12.0];
const LOGICAL_EXTENT: &str = "logical text extent exceeds final padded layout";
const INK_EXTENT: &str = "visible ink exceeds outer padding";
const INK_MARGIN: f32 = 0.5;
pub(super) const EPS: f32 = 0.01;
const MAX_LAYOUT_DIP: f32 = 1_000_000.0;
pub(super) const MAX_TEXT_UTF16: usize = 32_767;

/// The exact prepared layout is measured once, checked in its final box, and
/// drawn at the same origin inside a padded readout. Its outer box, not the
/// inner layout, is the clip: this reserves room for positive glyph overhangs
/// instead of silently clipping them at a left-/right-aligned layout edge.
pub(super) struct PreparedRun {
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) role: TransferTextRole,
    pub(super) text: String,
    pub(super) style: TransferTextStyle,
    pub(super) outer_w: f32,
    pub(super) outer_h: f32,
    ink_pad: f32,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) line_count: u32,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) utf16_count: usize,
    layout: IDWriteTextLayout,
}

impl PreparedRun {
    pub(super) fn measurement(&self) -> TextMeasurement {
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

pub(super) fn prepare_native_run(
    d2d: &mut D2dResources,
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
                        "NATIVE_ADAPTIVE_PADDING_PASS role={:?} pad={pad}",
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
    d2d: &mut D2dResources,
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
    let utf16 = to_utf16(request.text);
    let format = checked_transfer_format(d2d, request.style)?;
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

pub(super) fn draw_colored_run(
    target: &ID2D1RenderTarget,
    brush: &ID2D1SolidColorBrush,
    run: &PreparedRun,
    rect: Rect,
    color: Color,
) {
    assert!((rect.w - run.outer_w).abs() <= EPS);
    assert!((rect.h - run.outer_h).abs() <= EPS);
    unsafe {
        brush.SetColor(&to_d2d_color(color));
        target.PushAxisAlignedClip(&to_d2d_rect(rect), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        target.DrawTextLayout(
            to_d2d_pt(rect.x + run.ink_pad, rect.y + run.ink_pad),
            &run.layout,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
        );
        target.PopAxisAlignedClip();
    }
}

pub(super) fn matching_run<'a>(
    runs: &'a [PreparedRun],
    text: &str,
    rect: Rect,
    style: TransferTextStyle,
) -> Option<&'a PreparedRun> {
    runs.iter().find(|run| {
        run.text == text
            && run.style == style
            && (run.outer_w - rect.w).abs() <= EPS
            && (run.outer_h - rect.h).abs() <= EPS
    })
}

/// Prepared scene and the exact checked layout objects. A caller may publish
/// its hits only after render() AND EndDraw succeed in the same geometry epoch.
pub(super) struct NativeTransferFrame {
    pub(super) scene: Scene,
    pub(super) runs: Vec<PreparedRun>,
}

impl NativeTransferFrame {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn build(
        d2d: &mut D2dResources,
        state: &AppState,
        width: f32,
        height: f32,
        hovered: Option<&UiAction>,
        pressed: Option<&UiAction>,
        scale: Option<TextScale>,
        stale: bool,
        reject_role: Option<TransferTextRole>,
    ) -> Self {
        Self::build_with_sidebar_scroll(
            d2d, state, width, height, hovered, pressed, scale, stale, 0.0, reject_role,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_with_sidebar_scroll(
        d2d: &mut D2dResources,
        state: &AppState,
        width: f32,
        height: f32,
        hovered: Option<&UiAction>,
        pressed: Option<&UiAction>,
        scale: Option<TextScale>,
        stale: bool,
        sidebar_scroll: f32,
        reject_role: Option<TransferTextRole>,
    ) -> Self {
        let mut runs = Vec::new();
        let mut scene = if let Some(scale) = scale {
            crate::layout::build_measured_scene_with_sidebar_policy(
                state,
                width,
                height,
                hovered,
                pressed,
                scale,
                !stale,
                sidebar_scroll,
                &mut |request| {
                    if reject_role == Some(request.role) {
                        return None;
                    }
                    let run = prepare_native_run(d2d, request).ok()?;
                    let result = run.measurement();
                    runs.push(run);
                    Some(result)
                },
            )
        } else {
            build_scene(state, width, height, hovered, pressed)
        };
        // Only the enlarged snapshot pilot uses stale scale for continuity.
        // Its prior reviewed geometry is not fresh permission to write.
        if stale
            && scale.is_some_and(|s| Some(s) != TextScale::from_percent(100.0))
            && state.tab == ActiveTab::Transfer
        {
            scene
                .hits
                .retain(|hit| !is_transfer_safety_action(&hit.action));
        }
        Self { scene, runs }
    }

    pub(super) fn render(
        &self,
        d2d: &mut D2dResources,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
    ) -> bool {
        let Some(prepared) = self
            .scene
            .cmds
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCmd::MeasuredTransferText {
                    text, rect, style, ..
                } => Some(matching_run(&self.runs, text, *rect, *style)),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        if prepared.is_empty() {
            return d2d.render_scene(rt, brush, &self.scene);
        }
        let mut checked = prepared.into_iter();
        let mut valid = true;
        let mut draw = |target: &ID2D1RenderTarget,
                        brush: &ID2D1SolidColorBrush,
                        text: &str,
                        rect: Rect,
                        style: TransferTextStyle,
                        color: Color| {
            let Some(run) = checked.next() else {
                valid = false;
                return;
            };
            if run.text != text
                || run.style != style
                || (run.outer_w - rect.w).abs() > EPS
                || (run.outer_h - rect.h).abs() > EPS
            {
                valid = false;
                return;
            }
            draw_colored_run(target, brush, run, rect, color);
        };
        let rendered = d2d.render_scene_with_measured(rt, brush, &self.scene, Some(&mut draw));
        rendered && valid && checked.next().is_none()
    }
}

pub(super) fn is_transfer_safety_action(action: &UiAction) -> bool {
    matches!(
        action,
        UiAction::ConfirmArchiveTarget(_)
            | UiAction::CreatePersonalBackup(_)
            | UiAction::RestoreBackup(_, _)
            | UiAction::RescueOfflineProfile(_)
            | UiAction::ExportProductKeys
            | UiAction::ToggleRevealKey(_)
            | UiAction::StartLanReceive
    )
}
