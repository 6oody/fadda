//! Standalone test-only candidate panel. No production registration/render path,
//! visible window, worker, file output, OS text-size provider, or volume access.
#![cfg(windows)]
use fadda_ui::layout::{
    build_scene, Color, DrawCmd, Palette, Rect, Scene, TextAlign, TextWeight, UiAction, VAlign,
};
use fadda_ui::state::{ActiveTab, AppState, CleanerSubTab, ThemeMode, TransferSubTab};
use windows::core::PCWSTR;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_LINE_METRICS, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_READING_DIRECTION_RIGHT_TO_LEFT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP,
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

#[derive(Debug, Clone, Copy)]
enum FeatureTab {
    Cleaner(CleanerSubTab),
    Transfer(TransferSubTab),
}

fn all_tabs() -> Vec<FeatureTab> {
    CleanerSubTab::ALL
        .into_iter()
        .map(FeatureTab::Cleaner)
        .chain(TransferSubTab::ALL.into_iter().map(FeatureTab::Transfer))
        .collect()
}

impl FeatureTab {
    fn action(self) -> UiAction {
        match self {
            Self::Cleaner(sub) => UiAction::SetCleanerSubTab(sub),
            Self::Transfer(sub) => UiAction::SetTransferSubTab(sub),
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Cleaner(sub) => sub.label_ar(),
            Self::Transfer(sub) => sub.label_ar(),
        }
    }

    fn state(self, theme: ThemeMode) -> AppState {
        let mut state = match self {
            Self::Cleaner(sub) => {
                let mut state = AppState::demo_preview("Synthetic QA".into(), false);
                state.tab = ActiveTab::Cleaner;
                state.cleaner_subtab = sub;
                state
            }
            Self::Transfer(sub) => {
                let mut state = AppState::new("Synthetic QA".into(), false, false, false);
                state.tab = ActiveTab::Transfer;
                state.transfer_subtab = sub;
                state
            }
        };
        state.theme = theme;
        state.set_current_scroll(0.0);
        state
    }

    fn expected_widths(self, width: f32) -> (f32, f32) {
        let col = width - 232.0 - 56.0;
        let gap = match self {
            Self::Cleaner(_) => 8.0,
            Self::Transfer(_) => 6.0,
        };
        let button = (col - 20.0 - 3.0 * gap) / 4.0;
        (button, button - 16.0)
    }
}

#[derive(Clone, Copy, Debug)]
enum Mode {
    Rest,
    Hover,
    Pressed,
}

impl Mode {
    fn hovered<'a>(self, action: &'a UiAction) -> Option<&'a UiAction> {
        (!matches!(self, Self::Rest)).then_some(action)
    }
    fn pressed<'a>(self, action: &'a UiAction) -> Option<&'a UiAction> {
        matches!(self, Self::Pressed).then_some(action)
    }
    fn fill(self, normal: Color, hovered: Color) -> Color {
        match self {
            Self::Rest => normal,
            Self::Hover => hovered,
            Self::Pressed => Color {
                r: (hovered.r * 0.90).clamp(0.0, 1.0),
                g: (hovered.g * 0.90).clamp(0.0, 1.0),
                b: (hovered.b * 0.90).clamp(0.0, 1.0),
                a: hovered.a,
            },
        }
    }
}

fn luminance(c: Color) -> f64 {
    assert_eq!(c.a, 1.0);
    let lin = |channel: f32| {
        let v = f64::from(channel);
        assert!((0.0..=1.0).contains(&v));
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}
fn contrast(a: Color, b: Color) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[derive(Debug, Clone)]
struct TabLabel {
    text: String,
    rect: Rect,
    button: Rect,
    ink: Color,
    fill: Color,
    fill_index: usize,
}

fn pick_active_label(scene: &Scene, tab: FeatureTab) -> TabLabel {
    let matches = scene
        .cmds
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text {
                text,
                rect,
                size,
                weight: TextWeight::SemiBold,
                rtl: true,
                align: TextAlign::Center,
                valign: VAlign::Center,
                wrap: false,
                color,
            } if text.starts_with(tab.prefix()) && *size == 13.0 && rect.h == 34.0 => {
                Some((text.clone(), *rect, *color))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        matches.len(),
        1,
        "unique actual active subtab label {tab:?}: {matches:?}"
    );
    let (text, rect, ink) = matches.into_iter().next().unwrap();
    let button = Rect::new(rect.x - 8.0, rect.y, rect.w + 16.0, rect.h);
    let fills = scene
        .cmds
        .iter()
        .enumerate()
        .filter_map(|(index, cmd)| match cmd {
            DrawCmd::FillRoundedRect {
                rect,
                radius,
                color,
            } if *rect == button && *radius == 9.0 => Some((index, *color)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        fills.len(),
        1,
        "exact single paired active button fill: {tab:?}"
    );
    let (fill_index, fill) = fills[0];
    TabLabel {
        text,
        rect,
        button,
        ink,
        fill,
        fill_index,
    }
}

// Only synthetic state changes and pure scroll construction, no action dispatch.
fn revealed(
    tab: FeatureTab,
    theme: ThemeMode,
    width: f32,
    height: f32,
    mode: Mode,
) -> (Scene, TabLabel) {
    let mut state = tab.state(theme);
    let action = tab.action();
    let top = build_scene(
        &state,
        width,
        height,
        mode.hovered(&action),
        mode.pressed(&action),
    );
    let first = pick_active_label(&top, tab);
    let offset =
        (first.button.bottom() + 8.0 - top.content_viewport.bottom()).clamp(0.0, top.max_scroll);
    state.set_current_scroll(offset);
    let scene = build_scene(
        &state,
        width,
        height,
        mode.hovered(&action),
        mode.pressed(&action),
    );
    let label = pick_active_label(&scene, tab);
    assert_eq!(
        scene.content_viewport.intersect(label.button),
        Some(label.button),
        "whole active tab must be scroll reachable: {tab:?}"
    );
    assert_eq!(
        scene.content_viewport.intersect(label.rect),
        Some(label.rect)
    );
    let expected = tab.expected_widths(width);
    assert!((label.button.w - expected.0).abs() < 0.01 && (label.rect.w - expected.1).abs() < 0.01);
    let hit = scene
        .hits
        .iter()
        .find(|h| h.action == action)
        .expect("existing pointer action");
    assert_eq!(hit.rect, label.button);
    assert_eq!(
        scene.hit_test(
            label.button.x + label.button.w / 2.0,
            label.button.y + label.button.h / 2.0
        ),
        Some(&action)
    );
    (scene, label)
}

fn keyboard_order(scene: &Scene) -> Vec<(UiAction, Rect)> {
    let mut out: Vec<(UiAction, Rect)> = Vec::new();
    while let Some(next) = scene.next_keyboard_target(out.last().map(|x| &x.0), false) {
        if out.iter().any(|(action, _)| *action == next.action) {
            break;
        }
        out.push((next.action.clone(), next.rect));
        assert!(out.len() < 1024);
    }
    out
}

fn assert_independent_transfer_marker(scene: &Scene, label: &TabLabel, p: Palette) {
    let mark = Rect::new(
        label.button.x + (label.button.w - 18.0) * 0.5,
        label.button.bottom() + 2.0,
        18.0,
        2.0,
    );
    let marks = scene
        .cmds
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::FillRoundedRect {
                rect,
                radius,
                color,
            } if rect.y == mark.y
                && rect.w == 18.0
                && rect.h == 2.0
                && *radius == 1.0
                && *color == p.accent_ink =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(marks, [mark]);
    assert_eq!(scene.content_viewport.intersect(mark), Some(mark));
    assert!(scene.hits.iter().all(|h| h.rect.intersect(mark).is_none()));
}

struct ComOwned;
impl Drop for ComOwned {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}
struct NativeContext {
    dwrite: IDWriteFactory,
    d2d: ID2D1Factory,
    wic: IWICImagingFactory,
}
fn native_context() -> (ComOwned, NativeContext) {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .expect("isolated COM");
        let com = ComOwned;
        let dwrite = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DWrite");
        let d2d = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).expect("D2D");
        let wic =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).expect("WIC");
        (com, NativeContext { dwrite, d2d, wic })
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
fn font_size(percent: f32) -> f32 {
    (13.0 * percent / 100.0 * 10.0).round() / 10.0
}
fn format(native: &NativeContext, size: f32, wrap: bool) -> IDWriteTextFormat {
    let family = wide("Segoe UI");
    let locale = wide("ar-EG");
    unsafe {
        let f = native
            .dwrite
            .CreateTextFormat(
                PCWSTR(family.as_ptr()),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                PCWSTR(locale.as_ptr()),
            )
            .unwrap();
        f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)
            .unwrap();
        f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER).unwrap();
        let paragraph = if wrap {
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR
        } else {
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER
        };
        let wrapping = if wrap {
            DWRITE_WORD_WRAPPING_WRAP
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        };
        f.SetParagraphAlignment(paragraph).unwrap();
        f.SetWordWrapping(wrapping).unwrap();
        assert_eq!(
            f.GetReadingDirection(),
            DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
        );
        assert_eq!(f.GetWordWrapping(), wrapping);
        assert_eq!(f.GetTextAlignment(), DWRITE_TEXT_ALIGNMENT_CENTER);
        assert_eq!(f.GetParagraphAlignment(), paragraph);
        assert_eq!(f.GetFontWeight(), DWRITE_FONT_WEIGHT_SEMI_BOLD);
        assert!((f.GetFontSize() - size).abs() < 0.01);
        // Deliberately do not set ellipsis trimming. Every candidate run must
        // actually fit or refuse; never use a smaller font.
        f
    }
}
struct CheckedRun {
    text: String,
    layout: IDWriteTextLayout,
    width: f32,
    height: f32,
    pad: f32,
    line_count: u32,
    units: usize,
    size: f32,
}
fn native_metrics(
    layout: &IDWriteTextLayout,
) -> Result<(DWRITE_TEXT_METRICS, usize, bool, [f32; 4]), String> {
    unsafe {
        let mut m = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut m).map_err(|e| e.to_string())?;
        if m.lineCount == 0
            || m.lineCount > 1024
            || ![
                m.left,
                m.top,
                m.width,
                m.widthIncludingTrailingWhitespace,
                m.height,
                m.layoutWidth,
                m.layoutHeight,
            ]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err("invalid metrics".into());
        }
        let mut lm = vec![DWRITE_LINE_METRICS::default(); m.lineCount as usize];
        let mut actual = 0;
        layout
            .GetLineMetrics(Some(&mut lm), &mut actual)
            .map_err(|e| e.to_string())?;
        if actual != m.lineCount
            || lm
                .iter()
                .any(|l| !l.height.is_finite() || l.height <= 0.0 || !l.baseline.is_finite())
        {
            return Err("invalid line metrics".into());
        }
        let units = lm.iter().map(|l| l.length as usize).sum();
        let trimmed = lm.iter().any(|l| l.isTrimmed.as_bool());
        let ink = layout.GetOverhangMetrics().map_err(|e| e.to_string())?;
        let ink = [ink.left, ink.top, ink.right, ink.bottom];
        if !ink.iter().all(|v| v.is_finite()) {
            return Err("invalid ink".into());
        }
        Ok((m, units, trimmed, ink))
    }
}
fn checked_four(
    native: &NativeContext,
    text: &str,
    size: f32,
    width: f32,
    height: f32,
) -> Option<CheckedRun> {
    if text.is_empty() || !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0
    {
        return None;
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.len() > 256 {
        return None;
    }
    let f = format(native, size, false);
    let layout = unsafe {
        native
            .dwrite
            .CreateTextLayout(&units, &f, width, height)
            .ok()?
    };
    let (m, accounted, trimmed, ink) = native_metrics(&layout).ok()?;
    let eps = 0.75;
    if accounted != units.len()
        || trimmed
        || m.lineCount != 1
        || m.widthIncludingTrailingWhitespace > width + 0.01
        || m.left < -eps
        || m.top < -eps
        || m.left + m.width > width + eps
        || m.top + m.height > height + eps
        || ink.iter().any(|edge| *edge > eps)
    {
        return None;
    }
    Some(CheckedRun {
        text: text.into(),
        layout,
        width,
        height,
        pad: 0.0,
        line_count: m.lineCount,
        units: units.len(),
        size,
    })
}
fn checked_wrap(
    native: &NativeContext,
    text: &str,
    size: f32,
    width: f32,
) -> Result<CheckedRun, String> {
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.is_empty() || units.len() > 256 || !width.is_finite() || width <= 25.0 {
        return Err("input bound".into());
    }
    let f = format(native, size, true);
    for pad in [6.0f32, 8.0, 10.0, 12.0] {
        let iw = width - 2.0 * pad;
        let probe = unsafe {
            native
                .dwrite
                .CreateTextLayout(&units, &f, iw, 4096.0)
                .map_err(|e| e.to_string())?
        };
        let (m, accounted, trimmed, _) = native_metrics(&probe)?;
        if accounted != units.len() || trimmed || m.height <= 0.0 {
            return Err("incomplete probe".into());
        }
        let height = (m.top.max(0.0) + m.height + 2.0 * pad).ceil();
        if !height.is_finite() || height > 2048.0 {
            return Err("height bound".into());
        }
        let ih = height - 2.0 * pad;
        let layout = unsafe {
            native
                .dwrite
                .CreateTextLayout(&units, &f, iw, ih)
                .map_err(|e| e.to_string())?
        };
        let (m, accounted, trimmed, ink) = native_metrics(&layout)?;
        if accounted != units.len() || trimmed || m.width <= 0.0 || m.height <= 0.0 {
            return Err("incomplete final run".into());
        }
        let margin = pad - 0.5;
        if m.left < -margin
            || m.top < -margin
            || m.left + m.width > iw + margin
            || m.top + m.height > ih + margin
            || (m.layoutWidth - iw).abs() > 0.01
            || (m.layoutHeight - ih).abs() > 0.01
            || ink.iter().any(|edge| *edge > margin)
        {
            continue;
        }
        return Ok(CheckedRun {
            text: text.into(),
            layout,
            width,
            height,
            pad,
            line_count: m.lineCount,
            units: units.len(),
            size,
        });
    }
    Err("bounded true padding could not contain exact ink".into())
}

struct Seed {
    width: f32,
    selected: FeatureTab,
    theme: ThemeMode,
    baseline: Vec<(FeatureTab, TabLabel)>,
    keys: Vec<UiAction>,
    origin: Rect,
}
fn same_feature(a: FeatureTab, b: FeatureTab) -> bool {
    matches!(
        (a, b),
        (FeatureTab::Cleaner(_), FeatureTab::Cleaner(_))
            | (FeatureTab::Transfer(_), FeatureTab::Transfer(_))
    )
}
fn capture_seed(selected: FeatureTab, theme: ThemeMode, width: f32, height: f32) -> Seed {
    let (scene, _active) = revealed(selected, theme, width, height, Mode::Rest);
    let tabs = all_tabs()
        .into_iter()
        .filter(|tab| same_feature(*tab, selected))
        .collect::<Vec<_>>();
    assert_eq!(tabs.len(), 4);
    let baseline = tabs
        .into_iter()
        .map(|tab| (tab, pick_active_label(&scene, tab)))
        .collect::<Vec<_>>();
    let left = baseline
        .iter()
        .map(|(_, l)| l.button.x)
        .fold(f32::INFINITY, f32::min)
        - 10.0;
    let right = baseline
        .iter()
        .map(|(_, l)| l.button.right())
        .fold(f32::NEG_INFINITY, f32::max)
        + 10.0;
    let top = baseline[0].1.button.y - 6.0;
    let keys = keyboard_order(&scene)
        .into_iter()
        .filter_map(|(a, _)| baseline.iter().any(|(t, _)| t.action() == a).then_some(a))
        .collect();
    for (tab, label) in &baseline {
        assert_eq!(
            scene.hit_test(
                label.button.x + label.button.w / 2.0,
                label.button.y + label.button.h / 2.0
            ),
            Some(&tab.action())
        );
    }
    if matches!(selected, FeatureTab::Transfer(_)) {
        assert_independent_transfer_marker(
            &scene,
            &baseline
                .iter()
                .find(|(t, _)| t.action() == selected.action())
                .unwrap()
                .1,
            Palette::for_theme(theme),
        );
    }
    Seed {
        width: right - left,
        selected,
        theme,
        baseline,
        keys,
        origin: Rect::new(left, top, right - left, 46.0),
    }
}
fn local(r: Rect, origin: Rect) -> Rect {
    Rect::new(r.x - origin.x, r.y - origin.y, r.w, r.h)
}
fn fixture_label(tab: FeatureTab, baseline: &TabLabel, count: Option<usize>) -> String {
    match (tab, count) {
        (FeatureTab::Cleaner(CleanerSubTab::Safe | CleanerSubTab::Smart), Some(count)) => {
            format!("{} ({count})", tab.prefix())
        }
        _ => baseline.text.clone(),
    }
}
struct Control {
    action: UiAction,
    button: Rect,
    label: Rect,
    run: CheckedRun,
    active: bool,
}
struct Panel {
    width: f32,
    height: f32,
    four: bool,
    theme: ThemeMode,
    controls: Vec<Control>,
    keys: Vec<UiAction>,
    marker: Option<Rect>,
}
fn build_panel(
    native: &NativeContext,
    seed: &Seed,
    percent: f32,
    count: Option<usize>,
) -> Result<Panel, String> {
    let size = font_size(percent);
    let texts = seed
        .baseline
        .iter()
        .map(|(tab, label)| fixture_label(*tab, label, count))
        .collect::<Vec<_>>();
    let four_runs = seed
        .baseline
        .iter()
        .zip(&texts)
        .map(|((_, label), text)| checked_four(native, text, size, label.rect.w, label.rect.h))
        .collect::<Option<Vec<_>>>();
    let (four, controls, height) = if let Some(runs) = four_runs {
        let controls = seed
            .baseline
            .iter()
            .zip(runs)
            .map(|((tab, label), run)| Control {
                action: tab.action(),
                button: local(label.button, seed.origin),
                label: local(label.rect, seed.origin),
                run,
                active: tab.action() == seed.selected.action(),
            })
            .collect();
        (true, controls, 46.0)
    } else {
        let gap = if matches!(seed.selected, FeatureTab::Cleaner(_)) {
            8.0
        } else {
            6.0
        };
        let button_width = (seed.width - 20.0 - gap) / 2.0;
        let label_width = button_width - 16.0;
        let runs = texts
            .iter()
            .map(|text| checked_wrap(native, text, size, label_width))
            .collect::<Result<Vec<_>, _>>()?;
        let row_h = [
            (runs[0].height.max(runs[1].height) + 8.0).max(34.0),
            (runs[2].height.max(runs[3].height) + 8.0).max(34.0),
        ];
        let controls = seed
            .baseline
            .iter()
            .zip(runs)
            .enumerate()
            .map(|(i, ((tab, _), run))| {
                let row = i / 2;
                let col = i % 2;
                let x = seed.width - 10.0 - (col as f32 + 1.0) * button_width - col as f32 * gap;
                let y = 6.0 + if row == 0 { 0.0 } else { row_h[0] + gap };
                let button = Rect::new(x, y, button_width, row_h[row]);
                let label = Rect::new(
                    x + 8.0,
                    y + (row_h[row] - run.height) / 2.0,
                    label_width,
                    run.height,
                );
                Control {
                    action: tab.action(),
                    button,
                    label,
                    run,
                    active: tab.action() == seed.selected.action(),
                }
            })
            .collect();
        (false, controls, 6.0 + row_h[0] + gap + row_h[1] + 6.0)
    };
    let controls: Vec<Control> = controls;
    let active = controls.iter().find(|c| c.active).expect("one open task");
    let marker = (!four || matches!(seed.selected, FeatureTab::Transfer(_))).then(|| {
        Rect::new(
            active.button.x + (active.button.w - 18.0) * 0.5,
            active.button.bottom() + 2.0,
            18.0,
            2.0,
        )
    });
    Ok(Panel {
        width: seed.width,
        height,
        four,
        theme: seed.theme,
        controls,
        keys: seed.keys.clone(),
        marker,
    })
}
fn fg_bg(p: Palette, active: bool, mode: Mode) -> (Color, Color) {
    if active {
        (Color::WHITE, mode.fill(p.accent_fill, p.accent_fill_hover))
    } else {
        (p.ink, mode.fill(p.ghost_bg, p.ghost_hover))
    }
}
fn drect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}
fn dc(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}
fn pixel_near(p: &[u8], c: Color) -> bool {
    p.len() == 4
        && p[3] == 255
        && [c.b, c.g, c.r]
            .iter()
            .zip(&p[..3])
            .all(|(v, byte)| (v * 255.0 - f32::from(*byte)).abs() <= 30.0)
}
fn same_pixel_expected(pixels: &[u8], width: u32, height: u32, r: Rect, color: Color) -> bool {
    let x0 = r.x.ceil().max(0.0) as u32;
    let y0 = r.y.ceil().max(0.0) as u32;
    let x1 = (r.right().floor().max(0.0) as u32).min(width);
    let y1 = (r.bottom().floor().max(0.0) as u32).min(height);
    (y0..y1).any(|y| {
        (x0..x1).any(|x| {
            let i = ((y * width + x) * 4) as usize;
            pixel_near(&pixels[i..i + 4], color)
        })
    })
}
fn draw(
    native: &NativeContext,
    panel: &Panel,
    focus: Option<&UiAction>,
    mode: Mode,
) -> Result<(), String> {
    let palette = Palette::for_theme(panel.theme);
    let width = panel.width.ceil() as u32;
    let height = panel.height.ceil() as u32;
    if width == 0 || height == 0 || width > 2048 || height > 4096 {
        return Err("bitmap bound".into());
    }
    unsafe {
        let bm = native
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
        let rt = native
            .d2d
            .CreateWicBitmapRenderTarget(&bm, &props)
            .map_err(|e| e.to_string())?;
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let brush = rt
            .CreateSolidColorBrush(&dc(palette.card), None)
            .map_err(|e| e.to_string())?;
        rt.BeginDraw();
        rt.FillRectangle(
            &drect(Rect::new(0.0, 0.0, width as f32, height as f32)),
            &brush,
        );
        for c in &panel.controls {
            let (fg, bg) = fg_bg(palette, c.active, if c.active { mode } else { Mode::Rest });
            let shape = D2D1_ROUNDED_RECT {
                rect: drect(c.button),
                radiusX: 9.0,
                radiusY: 9.0,
            };
            brush.SetColor(&dc(bg));
            rt.FillRoundedRectangle(&shape, &brush);
            brush.SetColor(&dc(fg));
            rt.PushAxisAlignedClip(&drect(c.label), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.DrawTextLayout(
                D2D_POINT_2F {
                    x: c.label.x + c.run.pad,
                    y: c.label.y + c.run.pad,
                },
                &c.run.layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            rt.PopAxisAlignedClip();
        }
        if let Some(mark) = panel.marker {
            brush.SetColor(&dc(palette.accent_ink));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: drect(mark),
                    radiusX: 1.0,
                    radiusY: 1.0,
                },
                &brush,
            );
        }
        let focus_color = if panel.theme == ThemeMode::Dark {
            Color::rgb(147, 197, 253)
        } else {
            Color::rgb(30, 64, 175)
        };
        if let Some(action) = focus {
            let c = panel
                .controls
                .iter()
                .find(|c| &c.action == action)
                .expect("existing focus identity");
            brush.SetColor(&dc(focus_color));
            rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: drect(c.button),
                    radiusX: 7.0,
                    radiusY: 7.0,
                },
                &brush,
                2.5,
                None,
            );
        }
        rt.EndDraw(None, None).map_err(|e| e.to_string())?;
        let stride = width * 4;
        let mut pixels = vec![0u8; (stride * height) as usize];
        bm.CopyPixels(core::ptr::null(), stride, &mut pixels)
            .map_err(|e| e.to_string())?;
        for c in &panel.controls {
            let (fg, bg) = fg_bg(palette, c.active, if c.active { mode } else { Mode::Rest });
            assert!(contrast(fg, bg) >= 4.5);
            assert!(
                same_pixel_expected(&pixels, width, height, c.label, fg),
                "native glyph pixels missing: {}",
                c.run.text
            );
        }
        if let Some(mark) = panel.marker {
            assert!(
                same_pixel_expected(&pixels, width, height, mark, palette.accent_ink),
                "selected marker pixels missing"
            );
        }
        if let Some(action) = focus {
            let c = panel.controls.iter().find(|c| &c.action == action).unwrap();
            let top = Rect::new(c.button.x + 12.0, c.button.y - 1.0, c.button.w - 24.0, 3.0);
            assert!(
                same_pixel_expected(&pixels, width, height, top, focus_color),
                "independent focus pixels missing"
            );
        }
    }
    Ok(())
}

fn assert_panel(panel: &Panel, seed: &Seed, percent: f32, count: Option<usize>) {
    assert_eq!(panel.keys, seed.keys);
    assert_eq!(panel.controls.len(), 4);
    let surface = Rect::new(0.0, 0.0, panel.width, panel.height);
    for (i, (c, (tab, baseline))) in panel.controls.iter().zip(&seed.baseline).enumerate() {
        assert_eq!(c.action, tab.action());
        assert_eq!(c.run.text, fixture_label(*tab, baseline, count));
        assert_eq!(c.run.units, c.run.text.encode_utf16().count());
        assert!(c.run.line_count > 0);
        assert_eq!(c.run.size, font_size(percent));
        assert_eq!((c.label.w, c.label.h), (c.run.width, c.run.height));
        assert_eq!(c.button.intersect(c.label), Some(c.label));
        assert_eq!(surface.intersect(c.button), Some(c.button));
        assert!(panel
            .controls
            .iter()
            .skip(i + 1)
            .all(|other| c.button.intersect(other.button).is_none()));
        if panel.four {
            assert_eq!(c.button, local(baseline.button, seed.origin));
            assert_eq!(c.label, local(baseline.rect, seed.origin));
        } else {
            if i % 2 == 0 {
                assert!(c.button.x > panel.controls[i + 1].button.x);
                assert_eq!(c.button.y, panel.controls[i + 1].button.y);
            }
            if i >= 2 {
                assert!(c.button.y > panel.controls[i - 2].button.bottom());
            }
        }
        for mode in [Mode::Rest, Mode::Hover, Mode::Pressed] {
            let (fg, bg) = fg_bg(Palette::for_theme(panel.theme), c.active, mode);
            assert!(
                contrast(fg, bg) >= 4.5,
                "role {mode:?} active={} contrast {}",
                c.active,
                contrast(fg, bg)
            );
        }
    }
    assert_eq!(panel.controls.iter().filter(|c| c.active).count(), 1);
    if let Some(mark) = panel.marker {
        let active = panel.controls.iter().find(|c| c.active).unwrap();
        assert_eq!(mark.y, active.button.bottom() + 2.0);
        assert!(panel
            .controls
            .iter()
            .all(|c| c.button.intersect(mark).is_none()));
        assert_eq!(surface.intersect(mark), Some(mark));
        let p = Palette::for_theme(panel.theme);
        assert!(contrast(p.accent_ink, p.card) >= 3.0);
    }
}

// Test-only interaction publication model: no actual host, action dispatch or
// introduced keyboard permission. A measured frame is installed only after draw.
#[derive(Clone)]
struct Published {
    epoch: u64,
    geometry: Vec<(UiAction, Rect)>,
    keys: Vec<UiAction>,
    marker: Option<Rect>,
    width: f32,
    height: f32,
}
#[derive(Default)]
struct Review {
    epoch: u64,
    published: Option<Published>,
    focus: Option<UiAction>,
}
impl Review {
    fn retire(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }
    fn publish(&mut self, epoch: u64, panel: &Panel, drawn: bool) -> bool {
        if epoch != self.epoch {
            return false;
        }
        if !drawn {
            self.published = None;
            return false;
        }
        self.published = Some(Published {
            epoch,
            geometry: panel
                .controls
                .iter()
                .map(|c| (c.action.clone(), c.button))
                .collect(),
            keys: panel.keys.clone(),
            marker: panel.marker,
            width: panel.width,
            height: panel.height,
        });
        if self.focus.as_ref().is_some_and(|a| !panel.keys.contains(a)) {
            self.focus = None;
        }
        true
    }
    fn current(&self) -> Option<&Published> {
        self.published.as_ref().filter(|p| p.epoch == self.epoch)
    }
    fn visible(&self, rect: Rect, height: f32, scroll: f32) -> Option<Rect> {
        let p = self.current()?;
        if !height.is_finite() || height <= 0.0 || !scroll.is_finite() {
            return None;
        }
        let actual = scroll.clamp(0.0, (p.height - height).max(0.0));
        let rect = Rect::new(rect.x, rect.y - actual, rect.w, rect.h);
        let viewport = Rect::new(0.0, 0.0, p.width, height);
        (viewport.intersect(rect) == Some(rect)).then_some(rect)
    }
    fn hit(&self, x: f32, y: f32, height: f32, scroll: f32) -> Option<&UiAction> {
        let p = self.current()?;
        if !height.is_finite()
            || height <= 0.0
            || !scroll.is_finite()
            || !x.is_finite()
            || !y.is_finite()
        {
            return None;
        }
        let offset = scroll.clamp(0.0, (p.height - height).max(0.0));
        if p.marker
            .is_some_and(|r| Rect::new(r.x, r.y - offset, r.w, r.h).contains(x, y))
        {
            return None;
        }
        p.geometry.iter().find_map(|(a, r)| {
            self.visible(*r, height, scroll)
                .filter(|r| r.contains(x, y))
                .map(|_| a)
        })
    }
    fn keyboard(&self, height: f32, scroll: f32, repeat: bool) -> Option<&UiAction> {
        if repeat {
            return None;
        }
        let p = self.current()?;
        let focus = self.focus.as_ref()?;
        if !p.keys.contains(focus) {
            return None;
        }
        p.geometry.iter().find_map(|(a, r)| {
            (a == focus)
                .then(|| self.visible(*r, height, scroll))
                .flatten()
                .map(|_| a)
        })
    }
    fn reveal_focus(&self, height: f32) -> Option<f32> {
        let p = self.current()?;
        let focus = self.focus.as_ref()?;
        if !p.keys.contains(focus) {
            return None;
        }
        let r = p.geometry.iter().find(|(a, _)| a == focus)?.1;
        if r.h > height {
            return None;
        }
        Some((r.bottom() - height).clamp(0.0, (p.height - height).max(0.0)))
    }
}

#[test]
fn stage9_compact_rtl_measured_subtab_reflow_candidate() {
    let (_com, native) = native_context();
    let mut cases = 0;
    let mut fours = 0;
    let mut twos = 0;
    for selected in all_tabs() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
                let seed = capture_seed(selected, theme, width, height);
                for percent in [100.0, 150.0, 225.0] {
                    let panel = build_panel(&native, &seed, percent, None).unwrap_or_else(|e| {
                        panic!("candidate {selected:?} {width} {percent}: {e}")
                    });
                    assert_panel(&panel, &seed, percent, None);
                    if percent == 100.0 {
                        assert_eq!(panel.four, width == 820.0);
                    }
                    let focus = panel
                        .keys
                        .iter()
                        .find(|a| **a != selected.action())
                        .or(panel.keys.first());
                    draw(&native, &panel, focus, Mode::Rest).unwrap();
                    let mut review = Review::default();
                    assert!(review.publish(0, &panel, true));
                    if let Some(mark) = panel.marker {
                        assert!(review
                            .hit(
                                mark.x + mark.w / 2.0,
                                mark.y + mark.h / 2.0,
                                panel.height,
                                0.0
                            )
                            .is_none());
                    }
                    for c in &panel.controls {
                        assert_eq!(
                            review.hit(
                                c.button.x + c.button.w / 2.0,
                                c.button.y + c.button.h / 2.0,
                                panel.height,
                                0.0
                            ),
                            Some(&c.action)
                        );
                    }
                    if let Some(focus) = focus {
                        review.focus = Some(focus.clone());
                        assert_eq!(review.keyboard(panel.height, 0.0, false), Some(focus));
                        assert!(review.keyboard(panel.height, 0.0, true).is_none());
                    }
                    if panel.four {
                        fours += 1;
                    } else {
                        twos += 1;
                    }
                    cases += 1;
                    println!("STAGE9_REFLOW_CASE {selected:?} {theme:?} width={width} percent={percent} four={} panel_h={:.1}",panel.four,panel.height);
                }
            }
        }
    }
    assert_eq!(cases, 96);
    assert_eq!(fours + twos, cases);
    println!("STAGE9_RTL_REFLOW_CANDIDATE_PASS cases={cases} four={fours} two_by_two={twos}");
}

#[test]
fn stage9_compact_subtab_dynamic_counts_preserved_without_file_allocations() {
    let (_com, native) = native_context();
    let mut cases = 0;
    let mut fours = 0;
    let mut twos = 0;
    for selected in [
        FeatureTab::Cleaner(CleanerSubTab::Safe),
        FeatureTab::Cleaner(CleanerSubTab::Smart),
    ] {
        for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
            let seed = capture_seed(selected, ThemeMode::Dark, width, height);
            for percent in [100.0, 150.0, 225.0] {
                for count in [0usize, 4, 250, 9999, usize::MAX] {
                    let panel = build_panel(&native, &seed, percent, Some(count))
                        .unwrap_or_else(|e| panic!("count {count}, {width}, {percent}: {e}"));
                    assert_panel(&panel, &seed, percent, Some(count));
                    for (c, (tab, label)) in panel.controls.iter().zip(&seed.baseline) {
                        assert_eq!(c.run.text, fixture_label(*tab, label, Some(count)));
                    }
                    draw(&native, &panel, panel.keys.first(), Mode::Pressed).unwrap();
                    if panel.four {
                        fours += 1;
                    } else {
                        twos += 1;
                    }
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 60);
    assert_eq!(fours + twos, cases);
    println!(
        "STAGE9_DYNAMIC_COUNT_FULL_TEXT_PASS cases={cases} four={fours} two_by_two={twos} max={}",
        usize::MAX
    );
}

#[test]
fn stage9_compact_candidate_resize_stale_hit_and_focus_retire() {
    let (_com, native) = native_context();
    for selected in [
        FeatureTab::Cleaner(CleanerSubTab::Safe),
        FeatureTab::Transfer(TransferSubTab::BackupRestore),
    ] {
        let normal = capture_seed(selected, ThemeMode::Dark, 820.0, 560.0);
        let old = build_panel(&native, &normal, 100.0, None).unwrap();
        assert!(old.four);
        let wanted = old.keys.last().expect("existing scoped focus").clone();
        draw(&native, &old, Some(&wanted), Mode::Rest).unwrap();
        let mut review = Review::default();
        review.focus = Some(wanted.clone());
        assert!(review.publish(0, &old, true));
        let target = old.controls.iter().find(|c| c.action == wanted).unwrap();
        let (x, y) = (
            target.button.x + target.button.w / 2.0,
            target.button.y + target.button.h / 2.0,
        );
        assert_eq!(review.hit(x, y, old.height, 0.0), Some(&wanted));
        assert_eq!(review.keyboard(old.height, 0.0, false), Some(&wanted));
        review.retire();
        assert!(review.hit(x, y, old.height, 0.0).is_none());
        assert!(review.keyboard(old.height, 0.0, false).is_none());
        assert!(!review.publish(0, &old, true));
        let small = capture_seed(selected, ThemeMode::Dark, 640.0, 460.0);
        let resized = build_panel(&native, &small, 225.0, None).unwrap();
        assert!(!resized.four);
        assert!(resized.keys.contains(&wanted));
        assert!(!review.publish(review.epoch, &resized, false));
        assert!(review.keyboard(resized.height, 0.0, false).is_none());
        draw(&native, &resized, Some(&wanted), Mode::Hover).unwrap();
        let epoch = review.epoch;
        assert!(review.publish(epoch, &resized, true));
        let target = resized
            .controls
            .iter()
            .find(|c| c.action == wanted)
            .unwrap();
        assert_eq!(review.focus.as_ref(), Some(&wanted));
        let short = target.button.h.max(1.0);
        // At a short synthetic viewport, only a fully visible row can be
        // activated. Revealing retains logical focus; repeat never dispatches.
        let scroll = review.reveal_focus(short).unwrap();
        assert_eq!(review.keyboard(short, scroll, false), Some(&wanted));
        assert!(review.keyboard(short, scroll, true).is_none());
        assert!(review
            .hit(
                target.button.x + target.button.w / 2.0,
                target.button.y - scroll + target.button.h / 2.0,
                short,
                scroll
            )
            .is_some());
        review.retire();
        assert!(review.keyboard(short, scroll, false).is_none());
        assert!(!review.publish(epoch, &resized, true));
    }
    println!("STAGE9_STALE_RESIZE_FOCUS_HIT_CANDIDATE_PASS");
}
