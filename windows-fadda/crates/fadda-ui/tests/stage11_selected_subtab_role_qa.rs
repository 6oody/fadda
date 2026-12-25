//! Stage11 actual selected-subtab role regression, pinned baseline and candidate.
//! The actual scene is verified before a receipt-only normalization of the selected fill.
//! No action dispatch, worker, visible window, or real user data.
#![cfg(windows)]

use fadda_ui::layout::{
    build_scene, Color, DrawCmd, Palette, Rect, Scene, TextAlign, TextWeight, UiAction, VAlign,
};
use fadda_ui::state::{ActiveTab, AppState, CleanerSubTab, ThemeMode, TransferSubTab};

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

fn keyboard_order(scene: &Scene, backward: bool) -> Vec<(UiAction, Rect)> {
    let mut out: Vec<(UiAction, Rect)> = Vec::new();
    while let Some(next) = scene.next_keyboard_target(out.last().map(|x| &x.0), backward) {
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
fn stage11_selected_subtab_actual_role_and_invariance_receipt() {
    // Both modes run the real source; only the baseline mode expects the known
    // red contrast result. The default is the corrected product regression.
    let baseline_run = match std::env::var("FADDA_STAGE11_ROLE_FIXTURE_MODE").as_deref() {
        Ok("baseline") => true,
        Ok("candidate") | Err(_) => false,
        Ok(_) => panic!("invalid role fixture mode"),
    };
    let mut states = 0;
    let mut below = 0;
    let mut receipts = String::new();
    for tab in all_tabs() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let p = Palette::for_theme(theme);
            for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
                for mode in [Mode::Rest, Mode::Hover, Mode::Pressed] {
                    let (actual, label) = revealed(tab, theme, width, height, mode);
                    let original_fill = mode.fill(p.accent, p.accent_hover);
                    let corrected_fill = mode.fill(p.accent_fill, p.accent_fill_hover);
                    let expected = if baseline_run {
                        original_fill
                    } else {
                        corrected_fill
                    };
                    assert_eq!(label.ink, Color::WHITE);
                    assert_eq!(label.fill, expected, "actual selected fill");
                    let achieved = contrast(label.ink, label.fill);
                    if baseline_run && theme == ThemeMode::Dark {
                        assert!(achieved < 4.5);
                        below += 1;
                    } else {
                        assert!(achieved >= 4.5);
                    }
                    if theme == ThemeMode::Light {
                        assert_eq!(original_fill, corrected_fill);
                        assert_eq!(label.fill, original_fill);
                    }
                    // Inactive siblings remain ordinary ghost buttons; the selected
                    // button's hover/press cannot recolor them.
                    for other in all_tabs().into_iter().filter(|other| {
                        std::mem::discriminant(other) == std::mem::discriminant(&tab)
                            && other.action() != tab.action()
                    }) {
                        let inactive = pick_active_label(&actual, other);
                        assert_eq!(inactive.fill, p.ghost_bg);
                        assert_eq!(inactive.ink, p.ink);
                        let hit = actual
                            .hits
                            .iter()
                            .find(|h| h.action == other.action())
                            .expect("inactive sibling hit");
                        assert_eq!(hit.rect, inactive.button);
                    }
                    let forward = keyboard_order(&actual, false);
                    let backward = keyboard_order(&actual, true);
                    let activations: Vec<_> = forward
                        .iter()
                        .map(|(action, _)| {
                            let first = actual.keyboard_activation(action, false);
                            let repeat = actual.keyboard_activation(action, true);
                            assert!(repeat.is_none());
                            (action.clone(), first, repeat)
                        })
                        .collect();
                    if matches!(tab, FeatureTab::Transfer(_)) {
                        assert_independent_transfer_marker(&actual, &label, p);
                        assert!(actual.keyboard_target(&tab.action()).is_none());
                        assert!(!actual
                            .hits
                            .iter()
                            .any(|h| h.action == UiAction::StartLanReceive));
                    }
                    // The comparison is deliberately AFTER actual verification:
                    // only the receipt copy of this one paired fill is normalized
                    // to the baseline role. Scene Debug includes all commands,
                    // pointer and keyboard regions, private geometry, scroll and
                    // the marker. Nothing is rendered or dispatched from the copy.
                    let mut receipt_scene = actual;
                    let DrawCmd::FillRoundedRect { color, .. } =
                        &mut receipt_scene.cmds[label.fill_index]
                    else {
                        panic!("paired fill vanished");
                    };
                    *color = original_fill;
                    use std::fmt::Write as _;
                    writeln!(
                        &mut receipts,
                        "{tab:?} {theme:?} {mode:?} {width}x{height} {receipt_scene:?} {forward:?} {backward:?} {activations:?}"
                    )
                    .unwrap();
                    states += 1;
                    println!("STAGE11_TAB_ROLE_CASE {tab:?} {theme:?} {mode:?} width={width} actual={achieved:.6}");
                }
            }
        }
    }
    assert_eq!((states, below), (96, if baseline_run { 48 } else { 0 }));
    // Only the hosted QA harness sets this location; it contains deterministic
    // synthetic scene metadata, never a user file, and is not uploaded.
    if let Some(path) = std::env::var_os("FADDA_STAGE11_ROLE_FIXTURE_RECEIPT") {
        std::fs::write(path, receipts.as_bytes()).expect("synthetic receipt write");
    }
    println!("STAGE11_ROLE_SCENES_PASS baseline={baseline_run} states={states} below={below}");
}
