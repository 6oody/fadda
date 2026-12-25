//! Stage9 public scene diagnostic: selected feature tabs must use contrast-safe
//! label/fill roles. This only compares actual baseline commands with an inert
//! candidate color substitution and standalone DWrite metrics. No product edit,
//! actual private renderer, visible window, file output, worker, or activation.
#![cfg(windows)]

use fadda_ui::layout::{
    build_scene, Color, DrawCmd, Palette, Rect, Scene, TextAlign, TextWeight, UiAction, VAlign,
};
use fadda_ui::state::{ActiveTab, AppState, CleanerSubTab, ThemeMode, TransferSubTab};
use windows::core::PCWSTR;
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_LINE_METRICS, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_READING_DIRECTION_RIGHT_TO_LEFT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_METRICS,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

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

#[test]
fn stage9_selected_subtab_role_contrast_baseline_and_inert_candidate() {
    let mut states = 0;
    let mut dark_baseline_below = 0;
    for tab in all_tabs() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let p = Palette::for_theme(theme);
            for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
                for mode in [Mode::Rest, Mode::Hover, Mode::Pressed] {
                    let (original, label) = revealed(tab, theme, width, height, mode);
                    assert_eq!(label.ink, Color::WHITE);
                    assert_eq!(label.fill, mode.fill(p.accent, p.accent_hover));
                    let baseline = contrast(label.ink, label.fill);
                    if theme == ThemeMode::Dark {
                        assert!(baseline < 4.5, "expected recorded dark baseline deficit");
                        dark_baseline_below += 1;
                    } else {
                        assert!(baseline >= 4.5);
                    }
                    let mut candidate = original.clone();
                    let role_fill = mode.fill(p.accent_fill, p.accent_fill_hover);
                    let DrawCmd::FillRoundedRect { color, .. } =
                        &mut candidate.cmds[label.fill_index]
                    else {
                        panic!("paired fill vanished");
                    };
                    *color = role_fill;
                    assert!(contrast(label.ink, role_fill) >= 4.5);
                    if theme == ThemeMode::Light {
                        assert_eq!(role_fill, label.fill);
                    }
                    let after = pick_active_label(&candidate, tab);
                    assert_eq!(after.text, label.text);
                    assert_eq!(after.rect, label.rect);
                    assert_eq!(after.button, label.button);
                    assert_eq!(after.ink, label.ink);
                    assert_eq!(after.fill, role_fill);
                    assert_eq!(original.cmds.len(), candidate.cmds.len());
                    for (i, (before, after)) in
                        original.cmds.iter().zip(&candidate.cmds).enumerate()
                    {
                        if i != label.fill_index {
                            assert_eq!(before, after);
                        }
                    }
                    let hits = |s: &Scene| {
                        s.hits
                            .iter()
                            .map(|h| (h.action.clone(), h.rect))
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(hits(&original), hits(&candidate));
                    let order = keyboard_order(&original);
                    assert_eq!(order, keyboard_order(&candidate));
                    for (action, _) in order {
                        assert_eq!(
                            original.keyboard_activation(&action, false),
                            candidate.keyboard_activation(&action, false)
                        );
                        assert_eq!(original.keyboard_activation(&action, true), None);
                        assert_eq!(candidate.keyboard_activation(&action, true), None);
                    }
                    if matches!(tab, FeatureTab::Transfer(_)) {
                        assert_independent_transfer_marker(&original, &label, p);
                        assert_independent_transfer_marker(&candidate, &after, p);
                        // Already-open route is not a newly enabled keyboard action.
                        assert!(candidate.keyboard_target(&tab.action()).is_none());
                        assert!(!candidate
                            .hits
                            .iter()
                            .any(|h| h.action == UiAction::StartLanReceive));
                    }
                    states += 1;
                    println!("STAGE9_TAB_ROLE_CASE {tab:?} {theme:?} {mode:?} width={width} baseline={baseline:.6} candidate={:.6}",contrast(label.ink,role_fill));
                }
            }
        }
    }
    assert_eq!((states, dark_baseline_below), (96, 48));
    println!("STAGE9_SUBTAB_BASELINE_DEFICITS_AND_INERT_CANDIDATE_PASS states={states} dark_below={dark_baseline_below}");
}

struct ComOwned;
impl Drop for ComOwned {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}
fn native_factory() -> (ComOwned, IDWriteFactory) {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .expect("initialize isolated COM");
        let com = ComOwned;
        let factory =
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("native DWrite factory");
        (com, factory)
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
fn format(factory: &IDWriteFactory, ellipsis: bool) -> IDWriteTextFormat {
    let family = wide("Segoe UI");
    let locale = wide("ar-EG");
    unsafe {
        let f = factory
            .CreateTextFormat(
                PCWSTR(family.as_ptr()),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                13.0,
                PCWSTR(locale.as_ptr()),
            )
            .expect("actual native format");
        f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)
            .unwrap();
        f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER).unwrap();
        f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)
            .unwrap();
        f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP).unwrap();
        if ellipsis {
            let sign = factory.CreateEllipsisTrimmingSign(&f).unwrap();
            f.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                },
                &sign,
            )
            .unwrap();
        }
        assert_eq!(
            f.GetReadingDirection(),
            DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
        );
        assert_eq!(f.GetWordWrapping(), DWRITE_WORD_WRAPPING_NO_WRAP);
        assert_eq!(f.GetFontWeight(), DWRITE_FONT_WEIGHT_SEMI_BOLD);
        assert_eq!(f.GetFontSize(), 13.0);
        f
    }
}

#[derive(Debug)]
struct Observation {
    natural: f32,
    actual: f32,
    units: usize,
    accounted: usize,
    trimmed: bool,
    geometry_inside: bool,
}

fn metrics(layout: &IDWriteTextLayout) -> (DWRITE_TEXT_METRICS, usize, bool) {
    unsafe {
        let mut m = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut m).unwrap();
        assert!(
            m.lineCount > 0
                && [
                    m.left,
                    m.top,
                    m.width,
                    m.widthIncludingTrailingWhitespace,
                    m.height,
                    m.layoutWidth,
                    m.layoutHeight
                ]
                .iter()
                .all(|x| x.is_finite())
        );
        let mut lines = vec![DWRITE_LINE_METRICS::default(); m.lineCount as usize];
        let mut count = 0;
        layout.GetLineMetrics(Some(&mut lines), &mut count).unwrap();
        assert_eq!(count, m.lineCount);
        assert!(lines
            .iter()
            .all(|line| line.height.is_finite() && line.height > 0.0 && line.baseline.is_finite()));
        (
            m,
            lines.iter().map(|l| l.length as usize).sum(),
            lines.iter().any(|l| l.isTrimmed.as_bool()),
        )
    }
}

fn observe(factory: &IDWriteFactory, label: &TabLabel) -> Observation {
    const EPS: f32 = 0.75;
    let units: Vec<u16> = label.text.encode_utf16().collect();
    assert!(!units.is_empty() && units.len() < 256);
    let natural_format = format(factory, false);
    let actual_format = format(factory, true);
    unsafe {
        let natural = factory
            .CreateTextLayout(&units, &natural_format, 2048.0, label.rect.h)
            .unwrap();
        let actual = factory
            .CreateTextLayout(&units, &actual_format, label.rect.w, label.rect.h)
            .unwrap();
        let (n, n_units, n_trimmed) = metrics(&natural);
        let (a, accounted, trimmed) = metrics(&actual);
        assert_eq!(n_units, units.len());
        assert!(!n_trimmed && n.lineCount == 1 && n.widthIncludingTrailingWhitespace > 0.0);
        let ink = actual.GetOverhangMetrics().unwrap();
        assert!([ink.left, ink.top, ink.right, ink.bottom]
            .iter()
            .all(|x| x.is_finite()));
        let inside = a.left >= -EPS
            && a.top >= -EPS
            && a.left + a.width <= label.rect.w + EPS
            && a.top + a.height <= label.rect.h + EPS
            && [ink.left, ink.top, ink.right, ink.bottom]
                .iter()
                .all(|v| *v <= EPS);
        Observation {
            natural: n.widthIncludingTrailingWhitespace,
            actual: a.widthIncludingTrailingWhitespace,
            units: units.len(),
            accounted,
            trimmed,
            geometry_inside: inside,
        }
    }
}

#[test]
fn stage9_subtab_actual_native_no_trim_label_observation() {
    let (_com, factory) = native_factory();
    let mut complete = 0;
    let mut actual_trimmed = 0;
    let mut other_unproven = 0;
    for tab in all_tabs() {
        for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
            let (_, label) = revealed(tab, ThemeMode::Dark, width, height, Mode::Rest);
            let observation = observe(&factory, &label);
            let class = if observation.trimmed {
                actual_trimmed += 1;
                "NATIVE_TRIMMED"
            } else if observation.accounted == observation.units
                && observation.geometry_inside
                && observation.natural <= label.rect.w + 0.75
            {
                complete += 1;
                "UNTRIMMED_FITS"
            } else {
                other_unproven += 1;
                "NOT_PROVEN_COMPLETE"
            };
            println!("STAGE9_NATIVE_LABEL_OBSERVATION {tab:?} width={width} label={:?} label_box={:.2}x{:.2} natural_width={:.3} actual_width={:.3} utf16={}/{} geometry_inside={} class={class}",
                label.text,label.rect.w,label.rect.h,observation.natural,observation.actual,observation.accounted,observation.units,observation.geometry_inside);
        }
    }
    // This is a diagnostic gate: never invent a fit or assert a clip based on
    // the size formula alone. Native trimming and other nonproof are distinct.
    assert_eq!(complete + actual_trimmed + other_unproven, 16);
    println!("STAGE9_NATIVE_SUBTAB_METRICS_PASS complete={complete} actual_trimmed={actual_trimmed} other_unproven={other_unproven}");
}
