//! Stage11 fixed 100% subtab label fit precheck. Pure synthetic strings and
//! actual headless DirectWrite measurements; no product layout change.
#![cfg(windows)]

use fadda_ui::layout::{build_scene, DrawCmd, TextAlign, TextWeight, VAlign};
use fadda_ui::state::{ActiveTab, AppState, CleanerSubTab, TransferSubTab};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_LINE_METRICS, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_READING_DIRECTION_RIGHT_TO_LEFT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_METRICS,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

const LABEL_HEIGHT: f32 = 34.0;
const SIZE: f32 = 13.0;
const INK_EPS: f32 = 0.75;
const MAX_UNITS: usize = 256;
const MAX_DURATION: Duration = Duration::from_secs(120);
const MAX_FALLBACK_VALUES: usize = 512;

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

// Exact pinned native no-wrap button format: no DPI or Text Size transform.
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
                SIZE,
                PCWSTR(locale.as_ptr()),
            )
            .unwrap();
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
        assert_eq!(f.GetTextAlignment(), DWRITE_TEXT_ALIGNMENT_CENTER);
        assert_eq!(f.GetParagraphAlignment(), DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        assert_eq!(f.GetWordWrapping(), DWRITE_WORD_WRAPPING_NO_WRAP);
        assert_eq!(f.GetFontWeight(), DWRITE_FONT_WEIGHT_SEMI_BOLD);
        assert_eq!(f.GetFontSize(), SIZE);
        f
    }
}

fn metrics(layout: &IDWriteTextLayout) -> (DWRITE_TEXT_METRICS, usize, bool) {
    unsafe {
        let mut m = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut m).unwrap();
        assert!(
            m.lineCount > 0
                && m.lineCount <= MAX_UNITS as u32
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
        assert!(lines.iter().all(|line| line.length > 0
            && line.height.is_finite()
            && line.height > 0.0
            && line.baseline.is_finite()));
        (
            m,
            lines.iter().map(|l| l.length as usize).sum(),
            lines.iter().any(|l| l.isTrimmed.as_bool()),
        )
    }
}

#[derive(Debug)]
struct Observation {
    natural_width: f32,
    actual_width: f32,
    height: f32,
    max_overhang: f32,
    units: usize,
    accounted: usize,
    trimmed: bool,
    fits: bool,
}

struct NativeMeasure {
    factory: IDWriteFactory,
    natural: IDWriteTextFormat,
    actual: IDWriteTextFormat,
}

impl NativeMeasure {
    fn new(factory: IDWriteFactory) -> Self {
        let natural = format(&factory, false);
        let actual = format(&factory, true);
        Self {
            factory,
            natural,
            actual,
        }
    }

    fn observe(&self, text: &str, width: f32) -> Observation {
        let units: Vec<u16> = text.encode_utf16().collect();
        assert!(!units.is_empty() && units.len() <= MAX_UNITS);
        assert!(width > 0.0 && width.is_finite());
        unsafe {
            let natural = self
                .factory
                .CreateTextLayout(&units, &self.natural, 2048.0, LABEL_HEIGHT)
                .unwrap();
            let actual = self
                .factory
                .CreateTextLayout(&units, &self.actual, width, LABEL_HEIGHT)
                .unwrap();
            let (n, n_units, n_trimmed) = metrics(&natural);
            let (a, accounted, trimmed) = metrics(&actual);
            assert_eq!(n_units, units.len());
            assert!(!n_trimmed && n.lineCount == 1 && n.widthIncludingTrailingWhitespace > 0.0);
            let ink = actual.GetOverhangMetrics().unwrap();
            let edges = [ink.left, ink.top, ink.right, ink.bottom];
            assert!(edges.iter().all(|x| x.is_finite()));
            let max_overhang = edges.into_iter().fold(f32::NEG_INFINITY, f32::max);
            let inside = a.left >= -INK_EPS
                && a.top >= -INK_EPS
                && a.left + a.width <= width + INK_EPS
                && a.top + a.height <= LABEL_HEIGHT + INK_EPS
                && max_overhang <= INK_EPS;
            let fits = accounted == units.len()
                && !trimmed
                && a.lineCount == 1
                && n.widthIncludingTrailingWhitespace <= width + 0.01
                && a.widthIncludingTrailingWhitespace <= width + 0.01
                && a.height > 0.0
                && a.height <= LABEL_HEIGHT
                && inside;
            Observation {
                natural_width: n.widthIncludingTrailingWhitespace,
                actual_width: a.widthIncludingTrailingWhitespace,
                height: a.height,
                max_overhang,
                units: units.len(),
                accounted,
                trimmed,
                fits,
            }
        }
    }
}

#[derive(Debug)]
struct DomainStats {
    cases: usize,
    fail: usize,
    trimmed: usize,
    min_slack: f32,
    max_width: f32,
    max_height: f32,
    max_overhang: f32,
    worst_label: String,
    first_failure: Option<(String, String)>,
    utf16_units: usize,
    utf16_accounted: usize,
}

impl DomainStats {
    fn new() -> Self {
        Self {
            cases: 0,
            fail: 0,
            trimmed: 0,
            min_slack: f32::INFINITY,
            max_width: 0.0,
            max_height: 0.0,
            max_overhang: f32::NEG_INFINITY,
            worst_label: String::new(),
            first_failure: None,
            utf16_units: 0,
            utf16_accounted: 0,
        }
    }

    fn add(&mut self, text: &str, box_width: f32, o: &Observation) {
        self.cases += 1;
        self.trimmed += usize::from(o.trimmed);
        self.utf16_units += o.units;
        self.utf16_accounted += o.accounted;
        let slack = box_width - o.natural_width;
        if slack < self.min_slack {
            self.min_slack = slack;
            self.worst_label = text.to_owned();
        }
        self.max_width = self.max_width.max(o.natural_width.max(o.actual_width));
        self.max_height = self.max_height.max(o.height);
        self.max_overhang = self.max_overhang.max(o.max_overhang);
        if !o.fits {
            self.fail += 1;
            if self.first_failure.is_none() {
                self.first_failure = Some((text.to_owned(), format!("{o:?}")));
            }
        }
    }

    fn report(&self, feature: &str, mode: &str, box_width: f32) {
        println!(
            "STAGE11_FIXED_FIT_DOMAIN feature={feature} mode={mode} box={box_width:.1} cases={} fail={} trimmed={} min_slack={:.6} max_width={:.6} max_height={:.6} max_overhang={:.6} utf16={}/{} worst={:?} first_failure={:?}",
            self.cases,
            self.fail,
            self.trimmed,
            self.min_slack,
            self.max_width,
            self.max_height,
            self.max_overhang,
            self.utf16_accounted,
            self.utf16_units,
            self.worst_label,
            self.first_failure
        );
    }
}

fn count_label(sub: CleanerSubTab, count: usize) -> String {
    assert!(matches!(sub, CleanerSubTab::Safe | CleanerSubTab::Smart));
    format!("{} ({count})", sub.label_ar())
}

fn check_deadline(start: Instant) {
    assert!(
        start.elapsed() < MAX_DURATION,
        "bounded native fit precheck timed out"
    );
}

fn exhaustive_counts(
    measure: &NativeMeasure,
    sub: CleanerSubTab,
    max: usize,
    width: f32,
    start: Instant,
) -> (DomainStats, Option<usize>) {
    assert!(max == 9 || max == 9999);
    let mut stats = DomainStats::new();
    let mut first_failed_count = None;
    for count in 0..=max {
        if count % 128 == 0 {
            check_deadline(start);
        }
        let label = count_label(sub, count);
        let observed = measure.observe(&label, width);
        if !observed.fits && first_failed_count.is_none() {
            first_failed_count = Some(count);
        }
        stats.add(&label, width, &observed);
    }
    assert_eq!(stats.cases, max + 1);
    (stats, first_failed_count)
}

fn fallback_values() -> BTreeSet<usize> {
    // Strings only: never construct any item vector or allocate any real files.
    let mut counts = BTreeSet::from([
        10000,
        10001,
        99999,
        usize::MAX / 2,
        usize::MAX - 1,
        usize::MAX,
    ]);
    let mut power = 10000usize;
    loop {
        counts.insert(power);
        counts.insert(power - 1);
        if let Some(next) = power.checked_mul(10) {
            power = next;
        } else {
            break;
        }
    }
    for len in 5..=20 {
        for digit in '1'..='9' {
            let text = digit.to_string().repeat(len);
            if let Ok(value) = text.parse::<usize>() {
                counts.insert(value);
            }
        }
        for pattern in ["9876543210", "1234567890", "1010101010", "8989898989"] {
            let text: String = pattern.chars().cycle().take(len).collect();
            if let Ok(value) = text.parse::<usize>() {
                counts.insert(value);
            }
        }
    }
    counts.retain(|n| *n >= 10000);
    assert!(counts.len() <= MAX_FALLBACK_VALUES);
    assert!(counts.contains(&10000) && counts.contains(&usize::MAX));
    counts
}

#[derive(Clone, Copy)]
enum Feature {
    Cleaner(CleanerSubTab),
    Transfer(TransferSubTab),
}
impl Feature {
    fn label(self) -> &'static str {
        match self {
            Self::Cleaner(tab) => tab.label_ar(),
            Self::Transfer(tab) => tab.label_ar(),
        }
    }
    fn state(self) -> AppState {
        match self {
            Self::Cleaner(tab) => {
                let mut state = AppState::demo_preview("Synthetic QA".into(), false);
                state.tab = ActiveTab::Cleaner;
                state.cleaner_subtab = tab;
                state
            }
            Self::Transfer(tab) => {
                let mut state = AppState::new("Synthetic QA".into(), false, false, false);
                state.tab = ActiveTab::Transfer;
                state.transfer_subtab = tab;
                state
            }
        }
    }
    fn name(self) -> String {
        match self {
            Self::Cleaner(tab) => format!("Cleaner({tab:?})"),
            Self::Transfer(tab) => format!("Transfer({tab:?})"),
        }
    }
    fn current_width(self, outer_width: f32) -> f32 {
        let content = outer_width - 232.0 - 56.0;
        let gap = match self {
            Self::Cleaner(_) => 8.0,
            Self::Transfer(_) => 6.0,
        };
        (content - 20.0 - 3.0 * gap) / 4.0 - 16.0
    }
    fn candidate_two_width(self) -> f32 {
        match self {
            Self::Cleaner(_) => 146.0,
            Self::Transfer(_) => 147.0,
        }
    }
}
fn features() -> impl Iterator<Item = Feature> {
    CleanerSubTab::ALL
        .into_iter()
        .map(Feature::Cleaner)
        .chain(TransferSubTab::ALL.into_iter().map(Feature::Transfer))
}

#[test]
fn stage11_actual_source_fixed_label_geometry_and_static_fit() {
    let started = Instant::now();
    let (_com, factory) = native_factory();
    let measure = NativeMeasure::new(factory);
    let mut current_trimmed = 0;
    let mut static_cases = 0;
    let mut static_fail = 0;
    for feature in features() {
        let state = feature.state();
        for (outer, height) in [(640.0, 460.0), (820.0, 560.0)] {
            let scene = build_scene(&state, outer, height, None, None);
            let width = feature.current_width(outer);
            let labels: Vec<_> = scene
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
                        ..
                    } if text.starts_with(feature.label())
                        && *size == SIZE
                        && rect.h == LABEL_HEIGHT =>
                    {
                        Some((text.as_str(), *rect))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(labels.len(), 1, "actual pinned source label");
            let (text, rect) = labels[0];
            assert_eq!(rect.w, width);
            if matches!(feature, Feature::Cleaner(CleanerSubTab::Safe)) {
                assert_eq!(text, count_label(CleanerSubTab::Safe, 4));
            }
            let o = measure.observe(text, width);
            if outer == 640.0 {
                current_trimmed += usize::from(o.trimmed);
            } else {
                assert!(o.fits, "old proved 820 fixture: {o:?}");
            }
            println!(
                "STAGE11_FIXED_SOURCE feature={} outer={outer} label_width={width} actual_fit={} trimmed={} natural={:.6} units={}/{}",
                feature.name(),
                o.fits,
                o.trimmed,
                o.natural_width,
                o.accounted,
                o.units
            );
            // Countless static label must fit in both proposed conservative minima.
            let candidate_width = if outer == 640.0 {
                feature.candidate_two_width()
            } else {
                width
            };
            let o = measure.observe(feature.label(), candidate_width);
            static_cases += 1;
            static_fail += usize::from(!o.fits);
            println!(
                "STAGE11_FIXED_STATIC feature={} box={candidate_width} fit={} natural={:.6} overhang={:.6} units={}/{}",
                feature.name(),
                o.fits,
                o.natural_width,
                o.max_overhang,
                o.accounted,
                o.units
            );
            check_deadline(started);
        }
    }
    assert_eq!(current_trimmed, 7, "recorded current 640 red");
    assert_eq!((static_cases, static_fail), (16, 0));
    println!("STAGE11_FIXED_STATIC_PASS current_640_trimmed={current_trimmed} static_cases={static_cases}");
}

#[test]
fn stage11_actual_fixed_100_finite_count_domains_and_fallback() {
    let started = Instant::now();
    assert_eq!(usize::BITS, 64);
    let (_com, factory) = native_factory();
    let measure = NativeMeasure::new(factory);
    let fallback = fallback_values();
    let mut all_cases = 0;
    let mut all_fail = 0;
    for sub in [CleanerSubTab::Safe, CleanerSubTab::Smart] {
        let feature = format!("Cleaner({sub:?})");
        for (mode, max, width) in [("four", 9, 106.0), ("two", 9999, 146.0)] {
            let (stats, first_fail) = exhaustive_counts(&measure, sub, max, width, started);
            stats.report(&feature, mode, width);
            // Largest contiguous verified prefix. A failure at zero yields None.
            let prefix = match first_fail {
                Some(n) => n.checked_sub(1),
                None => Some(max),
            };
            println!(
                "STAGE11_FIXED_COUNT_PREFIX feature={feature} mode={mode} first_failed={first_fail:?} verified_through={prefix:?}"
            );
            all_cases += stats.cases;
            all_fail += stats.fail;
        }
        let mut stats = DomainStats::new();
        for &value in &fallback {
            check_deadline(started);
            let text = count_label(sub, value);
            let o = measure.observe(&text, 316.0);
            stats.add(&text, 316.0, &o);
        }
        stats.report(&feature, "one-representative", 316.0);
        assert_eq!(stats.cases, fallback.len());
        all_cases += stats.cases;
        all_fail += stats.fail;
        let max = measure.observe(&count_label(sub, usize::MAX), 316.0);
        println!(
            "STAGE11_FIXED_USIZE_MAX feature={feature} value={} fit={} natural={:.6} overhang={:.6}",
            usize::MAX,
            max.fits,
            max.natural_width,
            max.max_overhang
        );
    }
    check_deadline(started);
    assert_eq!(all_cases, 20020 + 2 * fallback.len());
    println!("STAGE11_FIXED_COUNT_TOTAL cases={all_cases} failures={all_fail} representative_fallback_values={} elapsed_ms={}",fallback.len(),started.elapsed().as_millis());
    assert_eq!(
        all_fail, 0,
        "provisional fit domain red; narrow before product activation"
    );
}
