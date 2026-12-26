//! In-memory witness for the private Engine handoff's unread retained clone.
//! No Engine, backend, scanner, token, filesystem operation, or real data.
use fadda_core::{
    AiSuggestion, AnalyzedItem, FolderClass, NetRefLabel, NetRefVerdict, VerdictTier,
};
use fadda_ui::UiSummary;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct AllocationEvents {
    alloc_calls: usize,
    alloc_bytes: usize,
    dealloc_calls: usize,
    dealloc_bytes: usize,
    realloc_calls: usize,
    realloc_old_bytes: usize,
    realloc_new_bytes: usize,
}

thread_local! {
    // Constant, non-allocating TLS. Only the test thread's explicitly
    // measured region is counted; other test-harness allocations are ignored.
    static ACTIVE: Cell<Option<AllocationEvents>> = const { Cell::new(None) };
}

fn record(update: impl FnOnce(&mut AllocationEvents)) {
    let _ = ACTIVE.try_with(|active| {
        if let Some(mut count) = active.get() {
            update(&mut count);
            active.set(Some(count));
        }
    });
}

struct ScopedAllocator;

// This global allocator belongs to this isolated integration-test binary
// only, not to the application or its libraries.
#[global_allocator]
static ALLOCATOR: ScopedAllocator = ScopedAllocator;

unsafe impl GlobalAlloc for ScopedAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            record(|c| {
                c.alloc_calls = c.alloc_calls.saturating_add(1);
                c.alloc_bytes = c.alloc_bytes.saturating_add(layout.size());
            });
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            record(|c| {
                c.alloc_calls = c.alloc_calls.saturating_add(1);
                c.alloc_bytes = c.alloc_bytes.saturating_add(layout.size());
            });
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        record(|c| {
            c.dealloc_calls = c.dealloc_calls.saturating_add(1);
            c.dealloc_bytes = c.dealloc_bytes.saturating_add(layout.size());
        });
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
            record(|c| {
                c.realloc_calls = c.realloc_calls.saturating_add(1);
                c.realloc_old_bytes = c.realloc_old_bytes.saturating_add(layout.size());
                c.realloc_new_bytes = c.realloc_new_bytes.saturating_add(new_size);
            });
        }
        new_ptr
    }
}

fn count_allocations<T>(work: impl FnOnce() -> T) -> (T, AllocationEvents) {
    ACTIVE.with(|active| {
        assert!(active.replace(Some(AllocationEvents::default())).is_none());
    });
    let value = black_box(work());
    let events = ACTIVE.with(|active| active.replace(None).expect("active region"));
    (value, events)
}

#[derive(Clone, Copy)]
struct Fixture {
    label: &'static str,
    rows: usize,
    prior: usize,
    dense: bool,
}

const FIXTURES: [Fixture; 8] = [
    Fixture {
        label: "empty-cold",
        rows: 0,
        prior: 0,
        dense: false,
    },
    Fixture {
        label: "empty-after-17",
        rows: 0,
        prior: 17,
        dense: false,
    },
    Fixture {
        label: "single-dense",
        rows: 1,
        prior: 0,
        dense: true,
    },
    Fixture {
        label: "page-mixed",
        rows: 40,
        prior: 0,
        dense: false,
    },
    Fixture {
        label: "300-after-79",
        rows: 300,
        prior: 79,
        dense: false,
    },
    Fixture {
        label: "3000-after-401",
        rows: 3000,
        prior: 401,
        dense: true,
    },
    Fixture {
        label: "24000-dense-cold",
        rows: 24000,
        prior: 0,
        dense: true,
    },
    Fixture {
        label: "24000-mixed-after-7000",
        rows: 24000,
        prior: 7000,
        dense: false,
    },
];

fn fabricated_rows(count: usize, dense: bool, seed: usize) -> Vec<AnalyzedItem> {
    let names = [
        "placeholder",
        "مجلد تجريبي",
        "mixed cafe\u{0301} 📦",
        "بيانات بلا محتوى 🧪",
        "long synthetic label",
    ];
    (0..count)
        .map(|i| {
            let n = i + seed;
            let name = names[n % names.len()];
            let path = if !dense && n.is_multiple_of(17) {
                PathBuf::new()
            } else {
                PathBuf::from(format!(
                    r"X:\Fabricated\{}\record-{}-{}",
                    name,
                    n % 97,
                    "z".repeat((n % 8) * 23)
                ))
            };
            let ai = (dense || n.is_multiple_of(3)).then(|| {
                let mut probs = std::array::from_fn(|j| ((j + n % 7) as f32) / 32.0);
                // Exact float-bit witness for synthetic retained metadata,
                // including signed zero/NaN. No model or classifier runs.
                if n.is_multiple_of(13) {
                    probs[0] = -0.0;
                    probs[9] = f32::from_bits(0x7fc0_0001);
                }
                AiSuggestion {
                    probs,
                    top_class: FolderClass::from_index(n % 10).unwrap(),
                    top_confidence: 0.8,
                    junk_confidence: 0.3,
                    veto_confidence: 0.15,
                    abstained: n.is_multiple_of(2),
                    explanation_ar: format!("دليل تجريبي فقط {name} {n}"),
                    explanation_en: format!("fabricated evidence only {name} {n}"),
                }
            });
            AnalyzedItem {
                path,
                size_bytes: (1 + n as u64 % 2048) * 1_048_576,
                file_count: (n % 1000) as u32,
                tier: match n % 4 {
                    0 => VerdictTier::Safe,
                    1 => VerdictTier::Review,
                    2 => VerdictTier::FoundByAi,
                    _ => VerdictTier::ProtectedOrUnknown,
                },
                rule_id: (dense || n % 5 < 2).then(|| {
                    if !dense && n.is_multiple_of(19) {
                        String::new()
                    } else {
                        format!("fabricated-rule-{}", n % 23)
                    }
                }),
                owner_app: (dense || n % 4 == 1).then(|| format!("owner {name}")),
                reason_ar: if !dense && n.is_multiple_of(11) {
                    String::new()
                } else {
                    format!("بيانات وصفية {name} {n}")
                },
                reason_en: if !dense && n.is_multiple_of(7) {
                    String::new()
                } else {
                    format!("inert recorded metadata {name} {n}")
                },
                ai,
                netref: NetRefVerdict {
                    label: NetRefLabel::from_u8((n % 4) as u8),
                    source: if !dense && n.is_multiple_of(6) {
                        String::new()
                    } else {
                        format!("fabricated source {name}")
                    },
                    from_live_query: n.is_multiple_of(3),
                },
                selected: n % 3 == 1,
            }
        })
        .collect()
}

fn summary_of(items: &[AnalyzedItem], warm: bool) -> UiSummary {
    UiSummary::from_items(
        items,
        1243,
        warm,
        Some("عرض تجريبي".into()),
        None,
        Some("synthetic coverage".into()),
    )
}

// Exact inert analogue of the existing last_items assignment/return,
// with no real Engine or operational state involved.
#[inline(never)]
fn legacy_handoff(
    retained: &mut Vec<AnalyzedItem>,
    summary: UiSummary,
    items: Vec<AnalyzedItem>,
) -> (UiSummary, Vec<AnalyzedItem>) {
    *retained = items.clone();
    (summary, items)
}

#[inline(never)]
fn move_handoff(summary: UiSummary, items: Vec<AnalyzedItem>) -> (UiSummary, Vec<AnalyzedItem>) {
    (summary, items)
}

fn assert_summary_exact(a: &UiSummary, b: &UiSummary) {
    assert_eq!(a.safe_bytes, b.safe_bytes);
    assert_eq!(a.safe_count, b.safe_count);
    assert_eq!(a.review_bytes, b.review_bytes);
    assert_eq!(a.review_count, b.review_count);
    assert_eq!(a.ai_bytes, b.ai_bytes);
    assert_eq!(a.ai_count, b.ai_count);
    assert_eq!(a.elapsed_ms, b.elapsed_ms);
    assert_eq!(a.warm_path, b.warm_path);
    assert_eq!(a.fallback_notice_ar, b.fallback_notice_ar);
    assert_eq!(a.low_disk_notice_ar, b.low_disk_notice_ar);
    assert_eq!(a.completeness_notice_ar, b.completeness_notice_ar);
}

fn assert_rows_exact(a: &[AnalyzedItem], b: &[AnalyzedItem]) {
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b) {
        assert_eq!(x.path, y.path);
        assert_eq!(x.size_bytes, y.size_bytes);
        assert_eq!(x.file_count, y.file_count);
        assert_eq!(x.tier, y.tier);
        assert_eq!(x.rule_id, y.rule_id);
        assert_eq!(x.owner_app, y.owner_app);
        assert_eq!(x.reason_ar, y.reason_ar);
        assert_eq!(x.reason_en, y.reason_en);
        assert_eq!(x.selected, y.selected);
        assert_eq!(x.netref.label, y.netref.label);
        assert_eq!(x.netref.source, y.netref.source);
        assert_eq!(x.netref.from_live_query, y.netref.from_live_query);
        match (&x.ai, &y.ai) {
            (None, None) => {}
            (Some(x), Some(y)) => {
                assert_eq!(x.probs.map(f32::to_bits), y.probs.map(f32::to_bits));
                assert_eq!(x.top_class, y.top_class);
                assert_eq!(x.top_confidence.to_bits(), y.top_confidence.to_bits());
                assert_eq!(x.junk_confidence.to_bits(), y.junk_confidence.to_bits());
                assert_eq!(x.veto_confidence.to_bits(), y.veto_confidence.to_bits());
                assert_eq!(x.abstained, y.abstained);
                assert_eq!(x.explanation_ar, y.explanation_ar);
                assert_eq!(x.explanation_en, y.explanation_en);
            }
            _ => panic!("AI option changed"),
        }
    }
}

type Origin = (*const AnalyzedItem, usize, usize);

fn origin(items: &Vec<AnalyzedItem>) -> Origin {
    (items.as_ptr(), items.len(), items.capacity())
}

fn assert_output_exact(
    template: &[AnalyzedItem],
    expected_summary: &UiSummary,
    old: &(UiSummary, Vec<AnalyzedItem>),
    new: &(UiSummary, Vec<AnalyzedItem>),
    retained: &[AnalyzedItem],
    old_origin: Origin,
    new_origin: Origin,
) {
    assert_eq!(origin(&old.1), old_origin);
    assert_eq!(origin(&new.1), new_origin);
    assert_summary_exact(&old.0, expected_summary);
    assert_summary_exact(&new.0, expected_summary);
    assert_rows_exact(&old.1, template);
    assert_rows_exact(&new.1, template);
    assert_rows_exact(retained, template);
    if !template.is_empty() {
        assert_ne!(retained.as_ptr(), old.1.as_ptr());
        assert_ne!(retained.as_ptr(), new.1.as_ptr());
    }
}

fn percentile(samples: &[f64]) -> (f64, f64) {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    assert_eq!(sorted.len(), 31);
    (sorted[15], sorted[29])
}

#[test]
fn synthetic_unread_report_clone_allocation_and_move_parity() {
    let mut exact_cases = 0;
    for fixture in FIXTURES {
        let template = fabricated_rows(fixture.rows, fixture.dense, 11);
        let prior_template = fabricated_rows(fixture.prior, !fixture.dense, 139);
        let expected_summary = summary_of(&template, fixture.prior > 0);
        let mut expected_events = None;

        // Dedicated counts, no timers in the tracked region. Prior retained
        // copy is formed outside it and models a different previous report.
        for _ in 0..3 {
            let old_items = template.clone();
            let new_items = template.clone();
            let old_origin = origin(&old_items);
            let new_origin = origin(&new_items);
            let old_summary = expected_summary.clone();
            let new_summary = expected_summary.clone();
            let mut retained = prior_template.clone();
            let (old, old_events) =
                count_allocations(|| legacy_handoff(&mut retained, old_summary, old_items));
            let (new, new_events) = count_allocations(|| move_handoff(new_summary, new_items));
            assert_output_exact(
                &template,
                &expected_summary,
                &old,
                &new,
                &retained,
                old_origin,
                new_origin,
            );
            assert_eq!(new_events, AllocationEvents::default());
            if fixture.rows == 0 {
                assert_eq!(old_events.alloc_calls, 0);
                assert_eq!(old_events.alloc_bytes, 0);
            } else {
                assert!(old_events.alloc_calls > 0);
                assert!(
                    old_events.alloc_bytes >= fixture.rows * std::mem::size_of::<AnalyzedItem>()
                );
            }
            if fixture.prior == 0 {
                assert_eq!(old_events.dealloc_calls, 0);
                assert_eq!(old_events.dealloc_bytes, 0);
            } else {
                assert!(old_events.dealloc_calls > 0);
                assert!(
                    old_events.dealloc_bytes >= fixture.prior * std::mem::size_of::<AnalyzedItem>()
                );
            }
            assert_eq!(old_events.realloc_calls, 0);
            if let Some(expected) = expected_events {
                assert_eq!(old_events, expected, "nonrepeat allocation counts");
            } else {
                expected_events = Some(old_events);
            }
            exact_cases += 1;
        }
        let old_events = expected_events.expect("allocation witness");
        println!(
            "HANDOFF_ALLOC {} rows={} prior={} old_alloc={} old_alloc_bytes={} \
             old_dealloc={} old_dealloc_bytes={} old_realloc={} \
             new_alloc=0 new_dealloc=0 new_realloc=0 exact_repeats=3",
            fixture.label,
            fixture.rows,
            fixture.prior,
            old_events.alloc_calls,
            old_events.alloc_bytes,
            old_events.dealloc_calls,
            old_events.dealloc_bytes,
            old_events.realloc_calls,
        );

        // Supportive timing only; allocation counter disabled. Inputs and
        // prior retained snapshot prepared outside timing. Alternate order.
        let mut old_ms = Vec::with_capacity(31);
        let mut new_ms = Vec::with_capacity(31);
        for i in 0..31 {
            let old_items = template.clone();
            let new_items = template.clone();
            let old_origin = origin(&old_items);
            let new_origin = origin(&new_items);
            let old_summary = expected_summary.clone();
            let new_summary = expected_summary.clone();
            let mut retained = prior_template.clone();
            let (old, new);
            if i % 2 == 0 {
                let t = Instant::now();
                old = black_box(legacy_handoff(&mut retained, old_summary, old_items));
                old_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                let t = Instant::now();
                new = black_box(move_handoff(new_summary, new_items));
                new_ms.push(t.elapsed().as_secs_f64() * 1000.0);
            } else {
                let t = Instant::now();
                new = black_box(move_handoff(new_summary, new_items));
                new_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                let t = Instant::now();
                old = black_box(legacy_handoff(&mut retained, old_summary, old_items));
                old_ms.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            assert_output_exact(
                &template,
                &expected_summary,
                &old,
                &new,
                &retained,
                old_origin,
                new_origin,
            );
            exact_cases += 1;
        }
        let (old50, old95) = percentile(&old_ms);
        let (new50, new95) = percentile(&new_ms);
        println!(
            "HANDOFF_TIMING {} old_ms={old_ms:?} new_ms={new_ms:?} \
             old_p50_ms={old50:.6} old_p95_ms={old95:.6} \
             new_p50_ms={new50:.6} new_p95_ms={new95:.6}",
            fixture.label
        );
    }
    assert_eq!(exact_cases, FIXTURES.len() * (3 + 31));
    println!(
        "HANDOFF_GATE exact_cases={exact_cases}/272 zero_move_allocations=24/24 \
         allocations_primary timing_secondary no_engine_or_operations"
    );
}
