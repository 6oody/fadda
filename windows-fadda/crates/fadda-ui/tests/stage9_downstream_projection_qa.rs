//! Test-only downstream projection using actual public stage9 display-list and
//! hit data; no production mutation, worker, visible window, file access, or
//! fake rendered product. Reuses checked DWrite measurement only for subtab
//! labels from the current synthetic state. Archive reviewed authority is private.
#![cfg(windows)]
#![allow(dead_code)]

use fadda_core::VerdictTier;
use fadda_mover::OfflineProfileEntry;
use fadda_ui::layout::{
    build_scene, Color, DrawCmd, Rect, Scene, TextAlign, TextWeight, UiAction, VAlign,
};
use fadda_ui::state::{ActiveTab, AppState, CleanerSubTab, ThemeMode, TransferSubTab};
use fadda_ui::UiSummary;
use std::path::PathBuf;
use windows::core::PCWSTR;
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_LINE_METRICS, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_READING_DIRECTION_RIGHT_TO_LEFT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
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

struct ComOwned;
impl Drop for ComOwned {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}
struct NativeContext {
    dwrite: IDWriteFactory,
}
fn native_context() -> (ComOwned, NativeContext) {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .expect("isolated COM");
        let com = ComOwned;
        let dwrite = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DWrite");
        (com, NativeContext { dwrite })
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
fn seed_from_scene(scene: &Scene, selected: FeatureTab, theme: ThemeMode) -> Seed {
    let tabs = all_tabs()
        .into_iter()
        .filter(|tab| same_feature(*tab, selected))
        .collect::<Vec<_>>();
    let baseline = tabs
        .into_iter()
        .map(|tab| (tab, pick_active_label(scene, tab)))
        .collect::<Vec<_>>();
    assert_eq!(baseline.len(), 4);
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
    let keys = keyboard_order(scene)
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

type Item = (UiAction, Rect);
#[derive(Debug, Clone, Copy)]
enum Lane {
    CleanerReady,
    CleanerPreview,
    CleanerBusyPreview,
    ArchiveProposed,
    ArchiveBusy,
    DataRescueReady,
    DataRescueSame,
    DataRescueBusy,
}
impl Lane {
    fn selected(self) -> FeatureTab {
        match self {
            Self::CleanerReady | Self::CleanerPreview | Self::CleanerBusyPreview => {
                FeatureTab::Cleaner(CleanerSubTab::Safe)
            }
            Self::ArchiveProposed | Self::ArchiveBusy => {
                FeatureTab::Transfer(TransferSubTab::BackupRestore)
            }
            _ => FeatureTab::Transfer(TransferSubTab::DataRescue),
        }
    }
    fn fixture(self) -> AppState {
        let mut s = AppState::demo_preview("Synthetic QA".into(), false);
        s.theme = ThemeMode::Dark;
        match self.selected() {
            FeatureTab::Cleaner(sub) => {
                s.tab = ActiveTab::Cleaner;
                s.cleaner_subtab = sub;
                let template = s
                    .analyzed_items
                    .iter()
                    .find(|it| it.tier == VerdictTier::Safe)
                    .expect("demo safe metadata")
                    .clone();
                // Forty-one inert metadata rows exercise both the existing cap
                // and the below-strip page controls; no files are created.
                s.analyzed_items = (0..41)
                    .map(|i| {
                        let mut row = template.clone();
                        row.path = PathBuf::from(format!(r"C:\SyntheticFixture\safe-{i}.cache"));
                        row.size_bytes = 32;
                        row
                    })
                    .collect();
                s.summary = Some(UiSummary::from_items(
                    &s.analyzed_items,
                    1,
                    false,
                    None,
                    None,
                    None,
                ));
                s.completed_clean_scan = Some(s.clean_scan_id);
                s.selected_safe_paths.clear();
                s.toggle_safe_item(0);
                if matches!(self, Self::CleanerPreview | Self::CleanerBusyPreview) {
                    s.begin_safe_preview();
                    assert!(s.pending_clean.is_some());
                }
                if matches!(self, Self::CleanerBusyPreview) {
                    s.cleaner_busy = true;
                }
            }
            FeatureTab::Transfer(sub) => {
                s.tab = ActiveTab::Transfer;
                s.transfer_subtab = sub;
                s.transfer_busy = false;
                // Archive confirmed state is private. Keep actual suggested
                // target and existing demo listed row; never fabricate a
                // reviewed target or call the private host/action.
                if matches!(self, Self::ArchiveBusy) {
                    s.transfer_busy = true;
                }
                if matches!(
                    self,
                    Self::DataRescueReady | Self::DataRescueSame | Self::DataRescueBusy
                ) {
                    let source = if matches!(self, Self::DataRescueSame) {
                        "G"
                    } else {
                        "C"
                    };
                    s.rescue_source_drive = source.into();
                    s.offline_profiles = vec![OfflineProfileEntry {
                        id: "synthetic-profile".into(),
                        drive_letter: source.into(),
                        username: "Synthetic".into(),
                        folder_label_ar: "المستندات".into(),
                        source_path: PathBuf::from(format!(r"{source}:\Users\Synthetic\Documents")),
                        size_bytes: 4096,
                        file_count: 2,
                    }];
                    if matches!(self, Self::DataRescueBusy) {
                        s.transfer_busy = true;
                    }
                }
            }
        }
        s
    }
    fn expected(self) -> Vec<(UiAction, bool)> {
        // true => actual pointer action; false => must remain withheld.
        match self {
            Self::CleanerReady => vec![
                (UiAction::RunAnalyze, true),
                (UiAction::RequestConfirmClean, true),
                (UiAction::SafePageNext, true),
                (UiAction::ToggleSafeItem(0), true),
                (UiAction::ConfirmClean, false),
            ],
            Self::CleanerPreview => vec![
                (UiAction::ConfirmClean, true),
                (UiAction::CancelConfirmClean, true),
                (UiAction::ToggleSafeItem(0), false),
            ],
            Self::CleanerBusyPreview => vec![
                (UiAction::ConfirmClean, false),
                (UiAction::ToggleSafeItem(0), false),
            ],
            Self::ArchiveProposed => vec![
                (UiAction::RefreshTransferHub, true),
                (UiAction::ConfirmArchiveTarget("G".into()), true),
                (UiAction::CreatePersonalBackup("G".into()), false),
            ],
            Self::ArchiveBusy => vec![
                (UiAction::ConfirmArchiveTarget("G".into()), false),
                (UiAction::CreatePersonalBackup("G".into()), false),
            ],
            Self::DataRescueReady => vec![
                (UiAction::SelectRescueSourceDrive("C".into()), true),
                (UiAction::ScanOfflineDrive, true),
                (UiAction::RescueOfflineProfile(0), true),
            ],
            Self::DataRescueSame => vec![
                (UiAction::ScanOfflineDrive, true),
                (UiAction::RescueOfflineProfile(0), false),
            ],
            Self::DataRescueBusy => vec![
                (UiAction::ScanOfflineDrive, false),
                (UiAction::RescueOfflineProfile(0), false),
            ],
        }
    }
    fn expected_text(self) -> &'static [&'static str] {
        match self {
            Self::CleanerReady => &["العناصر الآمنة", "السابق", "التالي"],
            Self::CleanerPreview | Self::CleanerBusyPreview => &[
                "معاينة العناصر المختارة للحجر",
                "يشمل محتويات المجلد. مش مساحة مضمونة.",
                "الحجم المنطقي:",
            ],
            Self::ArchiveProposed | Self::ArchiveBusy => &[
                "اعمل نسخة من ملفاتك",
                "ملف النسخة غير مشفّر. احفظه في مكان خاص.",
                "مكان مقترح للنسخة",
                "استعادة النسخة",
                "المساحة المطلوبة للاستعادة مش مقاسة",
            ],
            Self::DataRescueReady | Self::DataRescueBusy => &[
                "اختار قرص موصّل وافحصه",
                "نسخ إلى G:",
                "المستندات",
                "الحفظ في مجلد جديد:",
                r"G:\FaddaRescue",
            ],
            Self::DataRescueSame => &[
                "اختار قرص موصّل وافحصه",
                "نسخ إلى G:",
                "المستندات",
                "اختار مصدر غير G: للحفظ.",
                r"G:\FaddaRescue",
            ],
        }
    }
    fn archive(self) -> bool {
        matches!(self, Self::ArchiveProposed | Self::ArchiveBusy)
    }
}

fn within_content(scene: &Scene, r: Rect) -> bool {
    r.x >= scene.content_viewport.x && r.right() <= scene.content_viewport.right()
}
fn content_hits(scene: &Scene) -> Vec<Item> {
    scene
        .hits
        .iter()
        .filter(|h| within_content(scene, h.rect))
        .map(|h| (h.action.clone(), h.rect))
        .collect()
}
fn content_commands(scene: &Scene) -> Vec<DrawCmd> {
    let first = scene
        .cmds
        .iter()
        .position(|cmd| matches!(cmd,DrawCmd::PushClip(r) if *r==scene.content_viewport))
        .expect("main clip");
    let end = scene
        .cmds
        .iter()
        .enumerate()
        .skip(first + 1)
        .find_map(|(i, cmd)| matches!(cmd, DrawCmd::PopClip).then_some(i))
        .expect("main end");
    assert!(!scene.cmds[first + 1..end]
        .iter()
        .any(|cmd| matches!(cmd, DrawCmd::PushClip(_) | DrawCmd::PopClip)));
    scene.cmds[first + 1..end].to_vec()
}
fn moved(r: Rect, dy: f32) -> Rect {
    Rect::new(r.x, r.y + dy, r.w, r.h)
}
fn translate(cmd: &DrawCmd, dy: f32) -> DrawCmd {
    let mut c = cmd.clone();
    match &mut c {
        DrawCmd::FillRect { rect, .. }
        | DrawCmd::FillRoundedRect { rect, .. }
        | DrawCmd::StrokeRoundedRect { rect, .. }
        | DrawCmd::Icon { rect, .. }
        | DrawCmd::Text { rect, .. } => *rect = moved(*rect, dy),
        DrawCmd::Line { y0, y1, .. } => {
            *y0 += dy;
            *y1 += dy;
        }
        DrawCmd::FillCircle { cy, .. } => *cy += dy,
        DrawCmd::PushClip(_) | DrawCmd::PopClip => {
            panic!("main clip is viewport-owned, not downstream content")
        }
    }
    c
}
fn bounds(c: &DrawCmd) -> Rect {
    match c {
        DrawCmd::FillRect { rect, .. }
        | DrawCmd::FillRoundedRect { rect, .. }
        | DrawCmd::StrokeRoundedRect { rect, .. }
        | DrawCmd::Icon { rect, .. }
        | DrawCmd::Text { rect, .. } => *rect,
        DrawCmd::Line { x0, y0, x1, y1, .. } => Rect::new(
            (*x0).min(*x1),
            (*y0).min(*y1),
            (*x1 - *x0).abs(),
            (*y1 - *y0).abs(),
        ),
        DrawCmd::FillCircle { cx, cy, radius, .. } => Rect::new(
            *cx - *radius,
            *cy - *radius,
            2.0 * (*radius),
            2.0 * (*radius),
        ),
        DrawCmd::PushClip(_) | DrawCmd::PopClip => panic!("not content geometry"),
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Region {
    Above,
    Panel,
    Below,
}
fn region(r: Rect, band: Rect) -> Result<Region, String> {
    if ![r.x, r.y, r.w, r.h, r.right(), r.bottom()]
        .iter()
        .all(|v| v.is_finite())
        || r.w < 0.0
        || r.h < 0.0
    {
        return Err("invalid geometry".into());
    }
    if r.bottom() <= band.y {
        return Ok(Region::Above);
    }
    if r.y >= band.bottom() {
        return Ok(Region::Below);
    }
    if r.y >= band.y
        && r.bottom() <= band.bottom()
        && r.x >= band.x - 0.01
        && r.right() <= band.right() + 0.01
    {
        return Ok(Region::Panel);
    }
    Err(format!(
        "command/hit straddles insertion: {r:?} vs {band:?}"
    ))
}
fn translated_items(items: &[Item], viewport: Rect, offset: f32, whole_only: bool) -> Vec<Item> {
    items
        .iter()
        .filter_map(|(action, rect)| {
            let r = moved(*rect, -offset);
            let clipped = viewport.intersect(r)?;
            (!whole_only || clipped == r).then_some((action.clone(), clipped))
        })
        .collect()
}
fn verify_source(state: &mut AppState, width: f32, height: f32) -> (Scene, Scene) {
    state.set_current_scroll(0.0);
    let top = build_scene(state, width, height, None, None);
    let full_h = (top.content_height + 12.0).ceil().max(height);
    assert!(full_h <= 8192.0, "bounded synthetic tall oracle");
    let tall = build_scene(state, width, full_h, None, None);
    assert_eq!(top.content_height, tall.content_height);
    assert_eq!(tall.max_scroll, 0.0);
    let commands = content_commands(&tall);
    assert_eq!(content_commands(&top), commands);
    let hits = content_hits(&tall);
    let keys = keyboard_order(&tall);
    // Duplicate retention changes pointer authority using viewport evidence;
    // this external projection intentionally cannot generalize to that route.
    assert!(!hits
        .iter()
        .chain(keys.iter())
        .any(|(a, _)| matches!(a, UiAction::SetDuplicateRetentionIntent { .. })));
    let mut offsets = vec![0.0, (top.max_scroll / 2.0).floor(), top.max_scroll];
    for (_, r) in &hits {
        offsets.push(
            (r.bottom() + 8.0 - height)
                .ceil()
                .clamp(0.0, top.max_scroll),
        );
    }
    offsets.sort_by(f32::total_cmp);
    offsets.dedup();
    for offset in offsets {
        state.set_current_scroll(offset);
        let actual = build_scene(state, width, height, None, None);
        assert_eq!(actual.content_height, top.content_height);
        let expected = translated_items(&hits, actual.content_viewport, offset, false);
        assert_eq!(
            content_hits(&actual),
            expected,
            "actual original clipping must match tall oracle at {offset}"
        );
        let shifted = keys
            .iter()
            .map(|(a, r)| (a.clone(), moved(*r, -offset)))
            .collect::<Vec<_>>();
        assert_eq!(keyboard_order(&actual), shifted);
        for (a, r) in &shifted {
            let full = actual.content_viewport.intersect(*r) == Some(*r);
            assert_eq!(
                actual.keyboard_activation(a, false),
                full.then_some(a.clone())
            );
            assert!(actual.keyboard_activation(a, true).is_none());
        }
        let expected_cmds = commands
            .iter()
            .map(|c| translate(c, -offset))
            .collect::<Vec<_>>();
        assert_eq!(
            content_commands(&actual),
            expected_cmds,
            "normal viewport source content must remain a translation at {offset}"
        );
    }
    state.set_current_scroll(0.0);
    (top, tall)
}

struct Projection {
    viewport: Rect,
    extent: f32,
    maximum: f32,
    delta: f32,
    band: Rect,
    commands: Vec<DrawCmd>,
    hits: Vec<Item>,
    keys: Vec<Item>,
    panel: Panel,
    above: usize,
    below: usize,
}
fn project(
    native: &NativeContext,
    top: &Scene,
    tall: &Scene,
    selected: FeatureTab,
    theme: ThemeMode,
    percent: f32,
) -> Result<Projection, String> {
    let seed = seed_from_scene(tall, selected, theme);
    let panel = build_panel(native, &seed, percent, None)?;
    let band = seed.origin;
    let delta = panel.height - band.h;
    if delta < 0.0 {
        return Err("candidate cannot reduce original subtab band".into());
    }
    let original = content_commands(tall);
    let mut commands = Vec::new();
    let (mut above, mut below, mut inside) = (0, 0, 0);
    for c in &original {
        match region(bounds(c), band)? {
            Region::Above => {
                above += 1;
                commands.push(c.clone());
            }
            Region::Below => {
                below += 1;
                commands.push(translate(c, delta));
            }
            Region::Panel => inside += 1,
        }
    }
    assert!(above > 0 && below > 0 && inside > 0);
    // Original exact hit/key lists are retained in order. Replace a panel
    // rectangle only if an exact original action already existed; never
    // expose a newly measured button as additional authority.
    let map = |items: Vec<Item>| -> Result<Vec<Item>, String> {
        items
            .into_iter()
            .map(|(a, r)| {
                let mapped = match region(r, band)? {
                    Region::Above => r,
                    Region::Below => moved(r, delta),
                    Region::Panel => {
                        let cell = panel
                            .controls
                            .iter()
                            .find(|c| c.action == a)
                            .ok_or("unmatched old panel action")?;
                        moved(
                            Rect::new(
                                cell.button.x + band.x,
                                cell.button.y,
                                cell.button.w,
                                cell.button.h,
                            ),
                            band.y,
                        )
                    }
                };
                Ok((a, mapped))
            })
            .collect()
    };
    let old_hits = content_hits(tall);
    let old_keys = keyboard_order(tall);
    let hits = map(old_hits.clone())?;
    let keys = map(old_keys.clone())?;
    let identifiers = |items: &[Item]| items.iter().map(|(a, _)| a.clone()).collect::<Vec<_>>();
    assert_eq!(identifiers(&old_hits), identifiers(&hits));
    assert_eq!(identifiers(&old_keys), identifiers(&keys));
    for ((old_action, old), (new_action, new)) in old_hits
        .iter()
        .chain(old_keys.iter())
        .zip(hits.iter().chain(keys.iter()))
    {
        assert_eq!(old_action, new_action);
        match region(*old, band)? {
            Region::Above => assert_eq!(old, new),
            Region::Below => assert_eq!(moved(*old, delta), *new),
            Region::Panel => {
                if panel.four {
                    assert_eq!(old, new);
                }
            }
        }
    }
    let extent = top.content_height + delta;
    let maximum = (extent - top.content_viewport.h).max(0.0);
    Ok(Projection {
        viewport: top.content_viewport,
        extent,
        maximum,
        delta,
        band,
        commands,
        hits,
        keys,
        panel,
        above,
        below,
    })
}
impl Projection {
    fn clamp(&self, request: f32) -> Option<f32> {
        request
            .is_finite()
            .then(|| request.clamp(0.0, self.maximum))
    }
    fn view_hits(&self, request: f32) -> Vec<Item> {
        let Some(offset) = self.clamp(request) else {
            return Vec::new();
        };
        // Original four-fit preserves exact baseline clipped pointer
        // semantics. Enlarged candidate is conservative: a visible sliver
        // of an original button never acquires a new hit.
        translated_items(&self.hits, self.viewport, offset, self.delta > 0.0)
    }
    fn hit(&self, x: f32, y: f32, request: f32) -> Option<UiAction> {
        self.view_hits(request)
            .into_iter()
            .rev()
            .find_map(|(a, r)| r.contains(x, y).then_some(a))
    }
    fn reveal(&self, a: &UiAction) -> Option<f32> {
        let r = self.keys.iter().find(|(key, _)| key == a)?.1;
        if r.h > self.viewport.h {
            return None;
        }
        Some((r.bottom() + 8.0 - self.viewport.bottom()).clamp(0.0, self.maximum))
    }
    fn activate(&self, a: &UiAction, request: f32, repeat: bool) -> Option<UiAction> {
        if repeat {
            return None;
        }
        let offset = self.clamp(request)?;
        let r = moved(self.keys.iter().find(|(key, _)| key == a)?.1, -offset);
        (self.viewport.intersect(r) == Some(r)).then_some(a.clone())
    }
    fn reach(&self, a: &UiAction) -> Option<(Rect, f32)> {
        let r = self.hits.iter().find(|(key, _)| key == a)?.1;
        if r.h > self.viewport.h {
            return None;
        }
        let offset = (r.bottom() + 8.0 - self.viewport.bottom()).clamp(0.0, self.maximum);
        let visible = moved(r, -offset);
        (self.viewport.intersect(visible) == Some(visible)).then_some((visible, offset))
    }
    fn thumb(&self, request: f32) -> Option<(Rect, Rect)> {
        if self.maximum <= 1.0 {
            return None;
        }
        let offset = self.clamp(request)?;
        let track = Rect::new(6.0, 10.0, 7.0, (self.viewport.h - 20.0).max(40.0));
        let h = (track.h * (self.viewport.h / self.extent).clamp(0.12, 1.0)).max(34.0);
        let y = track.y + (track.h - h) * offset / self.maximum;
        Some((track, Rect::new(track.x, y, track.w, h)))
    }
}

fn assert_lane(lane: Lane, top: &Scene, tall: &Scene, p: &Projection) {
    let original = content_hits(tall);
    for (a, expected) in lane.expected() {
        assert_eq!(
            original.iter().any(|(id, _)| *id == a),
            expected,
            "actual source row {lane:?} {a:?}"
        );
        assert_eq!(p.hits.iter().any(|(id, _)| *id == a), expected);
        if expected {
            let (r, offset) = p
                .reach(&a)
                .expect("original action can be revealed in projected content");
            assert_eq!(
                p.hit(r.x + r.w / 2.0, r.y + r.h / 2.0, offset),
                Some(a.clone()),
                "projected full action hit {lane:?} {a:?}"
            );
        }
    }
    if lane.archive() {
        assert!(!p.hits.iter().any(|(a, _)| matches!(
            a,
            UiAction::RestoreBackup(..) | UiAction::CreatePersonalBackup(_)
        )));
        assert!(!p.keys.iter().any(|(a, _)| matches!(
            a,
            UiAction::RestoreBackup(..)
                | UiAction::ConfirmArchiveTarget(_)
                | UiAction::CreatePersonalBackup(_)
        )));
    }
    if matches!(
        lane,
        Lane::DataRescueReady | Lane::DataRescueSame | Lane::DataRescueBusy
    ) {
        assert!(!p.keys.iter().any(|(a, _)| matches!(
            a,
            UiAction::ScanOfflineDrive | UiAction::RescueOfflineProfile(_)
        )));
    }
    for expected in lane.expected_text() {
        let source = content_commands(tall)
            .into_iter()
            .find(|cmd| matches!(cmd,DrawCmd::Text{text,..} if text.contains(expected)))
            .unwrap_or_else(|| panic!("missing original readout {expected}: {lane:?}"));
        let shift = match region(bounds(&source), p.band).unwrap() {
            Region::Above => 0.0,
            Region::Below => p.delta,
            Region::Panel => panic!("not a downstream readout"),
        };
        assert!(
            p.commands.contains(&translate(&source, shift)),
            "exact source readout preserved {expected}"
        );
    }
    assert!(p.above > 0 && p.below > 0);
    assert_eq!(p.extent, top.content_height + p.delta);
    assert_eq!(p.maximum, (p.extent - top.content_viewport.h).max(0.0));
    assert_eq!(p.clamp(-1000.0), Some(0.0));
    assert_eq!(p.clamp(1_000_000.0), Some(p.maximum));
    assert_eq!(p.clamp(f32::NAN), None);
    if let Some((track, thumb)) = p.thumb(p.maximum) {
        assert!((track.bottom() - thumb.bottom()).abs() < 0.01);
    }
    for (a, r) in &p.keys {
        let offset = p.reveal(a).expect("existing keyboard row reveal");
        assert_eq!(p.activate(a, offset, false), Some(a.clone()));
        assert!(p.activate(a, offset, true).is_none());
        if r.bottom() > p.viewport.bottom() {
            assert!(p.activate(a, 0.0, false).is_none());
        }
    }
    if p.panel.four && p.delta == 0.0 {
        assert_eq!(p.maximum, top.max_scroll);
        assert_eq!(p.view_hits(0.0), content_hits(top));
        assert_eq!(p.keys, keyboard_order(tall));
        assert_eq!(
            p.thumb(0.0),
            top.scrollbar.as_ref().map(|sb| (sb.track, sb.thumb))
        );
    }
}

#[derive(Default)]
struct Publication<'a> {
    epoch: u64,
    installed: Option<(u64, &'a Projection)>,
    focus: Option<UiAction>,
}
impl<'a> Publication<'a> {
    fn retire(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }
    fn publish(&mut self, epoch: u64, p: &'a Projection, verified: bool) -> bool {
        if epoch != self.epoch {
            return false;
        }
        if !verified {
            self.installed = None;
            return false;
        }
        self.installed = Some((epoch, p));
        if self
            .focus
            .as_ref()
            .is_some_and(|a| !p.keys.iter().any(|(id, _)| id == a))
        {
            self.focus = None;
        }
        true
    }
    fn current(&self) -> Option<&Projection> {
        self.installed
            .filter(|(e, _)| *e == self.epoch)
            .map(|(_, p)| p)
    }
    fn hit(&self, x: f32, y: f32, offset: f32) -> Option<UiAction> {
        self.current()?.hit(x, y, offset)
    }
    fn activate(&self, offset: f32, repeat: bool) -> Option<UiAction> {
        self.current()?
            .activate(self.focus.as_ref()?, offset, repeat)
    }
}

#[test]
fn stage9_projected_downstream_action_rows_scroll_extent_and_negative_archive_gate() {
    let (_com, native) = native_context();
    let mut cases = 0;
    let mut zero = 0;
    let mut shifted = 0;
    for lane in [
        Lane::CleanerReady,
        Lane::CleanerPreview,
        Lane::CleanerBusyPreview,
        Lane::ArchiveProposed,
        Lane::ArchiveBusy,
        Lane::DataRescueReady,
        Lane::DataRescueSame,
        Lane::DataRescueBusy,
    ] {
        for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
            let mut state = lane.fixture();
            let (top, tall) = verify_source(&mut state, width, height);
            for percent in [100.0, 150.0, 225.0] {
                let p = project(&native, &top, &tall, lane.selected(), state.theme, percent)
                    .unwrap_or_else(|e| panic!("{lane:?} {width}/{percent}: {e}"));
                assert_lane(lane, &top, &tall, &p);
                if width == 820.0 && percent == 100.0 && p.panel.four {
                    assert_eq!(p.delta, 0.0);
                }
                if p.delta == 0.0 {
                    zero += 1;
                } else {
                    shifted += 1;
                }
                cases += 1;
                println!("STAGE9_DOWNSTREAM_CASE {lane:?} width={width} percent={percent} delta={:.1} original_extent={:.1} projected_extent={:.1} max_scroll={:.1}",p.delta,top.content_height,p.extent,p.maximum);
            }
        }
    }
    assert_eq!(cases, 48);
    assert_eq!(zero + shifted, cases);
    assert!(zero > 0 && shifted > 0);
    println!("STAGE9_DOWNSTREAM_PROJECTED_REACHABILITY_PASS cases={cases} zero_delta={zero} shifted={shifted}");
}

#[test]
fn stage9_projected_downstream_resize_focus_and_crossing_refusal() {
    let (_com, native) = native_context();
    for lane in [
        Lane::CleanerReady,
        Lane::CleanerPreview,
        Lane::ArchiveProposed,
        Lane::DataRescueReady,
    ] {
        let mut state = lane.fixture();
        let (tall_top, tall) = verify_source(&mut state, 640.0, 460.0);
        let before = project(
            &native,
            &tall_top,
            &tall,
            lane.selected(),
            state.theme,
            225.0,
        )
        .unwrap();
        let focus = before.keys.last().expect("existing scoped focus").0.clone();
        let offset = before.reveal(&focus).unwrap();
        let target = before.keys.iter().find(|(id, _)| *id == focus).unwrap().1;
        let mut pubn = Publication::default();
        pubn.focus = Some(focus.clone());
        assert!(pubn.publish(0, &before, true));
        assert_eq!(pubn.activate(offset, false), Some(focus.clone()));
        let visible = moved(target, -offset);
        let (x, y) = (visible.x + visible.w / 2.0, visible.y + visible.h / 2.0);
        // public source focus may be reveal-only; never assert a new hit.
        pubn.retire();
        assert!(pubn.hit(x, y, offset).is_none());
        assert!(pubn.activate(offset, false).is_none());
        assert!(!pubn.publish(0, &before, true));
        let (after_top, after_tall) = verify_source(&mut state, 820.0, 560.0);
        let after = project(
            &native,
            &after_top,
            &after_tall,
            lane.selected(),
            state.theme,
            100.0,
        )
        .unwrap();
        let epoch = pubn.epoch;
        assert!(!pubn.publish(epoch, &after, false));
        assert!(pubn.activate(offset, false).is_none());
        assert!(pubn.publish(epoch, &after, true));
        if after.keys.iter().any(|(id, _)| *id == focus) {
            assert_eq!(pubn.focus.as_ref(), Some(&focus));
            let new_offset = after.reveal(&focus).unwrap();
            assert_eq!(pubn.activate(new_offset, false), Some(focus.clone()));
            assert!(pubn.activate(new_offset, true).is_none());
            assert_eq!(after.clamp(new_offset), Some(new_offset));
        } else {
            assert!(pubn.focus.is_none());
        }
        assert_eq!(after.clamp(offset), Some(offset.clamp(0.0, after.maximum)));
        let cross = Rect::new(before.band.x + 3.0, before.band.y - 1.0, 10.0, 2.0);
        assert!(region(cross, before.band).is_err());
    }
    println!("STAGE9_DOWNSTREAM_STALE_RESIZE_AND_CROSSING_REFUSAL_PASS");
}
