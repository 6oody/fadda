//! Pure synthetic Scene ownership witness: paint commands are no longer
//! needed after an acknowledged frame, while all nonpaint data is retained.
//! No HWND, renderer, hardware, device, worker, real path or file operation.
use fadda_core::{
    DriveInventoryReport, FileCandidateCoverage, SmartFileCategory, SmartFinding,
    SmartReviewOrigin, TreeNodeSummary,
};
use fadda_ui::layout::{build_scene, DrawCmd, Scene};
use fadda_ui::state::{ActiveTab, AppState, CleanerSubTab, ThemeMode, WorkerEvent};
use fadda_ui::UiSummary;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;
use std::path::PathBuf;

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


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PaintFootprint {
    commands: usize,
    text_runs: usize,
    vec_capacity: usize,
    text_capacity: usize,
    allocations: usize,
    bytes: usize,
}

fn paint_footprint(scene: &Scene) -> PaintFootprint {
    let mut count = PaintFootprint {
        commands: scene.cmds.len(),
        vec_capacity: scene.cmds.capacity(),
        allocations: (scene.cmds.capacity() > 0) as usize,
        bytes: scene.cmds.capacity() * std::mem::size_of::<DrawCmd>(),
        ..Default::default()
    };
    for command in &scene.cmds {
        if let DrawCmd::Text { text, .. } = command {
            count.text_runs += 1;
            count.text_capacity += text.capacity();
            count.allocations += (text.capacity() > 0) as usize;
            count.bytes += text.capacity();
        }
    }
    count
}

fn fabricated_state(
    subtab: CleanerSubTab,
    rows: usize,
    theme: ThemeMode,
    known: bool,
) -> AppState {
    let mut state = AppState::demo_preview("fabricated display".into(), false);
    state.tab = ActiveTab::Cleaner;
    state.cleaner_subtab = subtab;
    state.cleaner_drive = "G".into();
    state.drives.retain(|d| d.letter == "G");
    state.theme = theme;
    let names = [
        "مراجعة بيانات مصطنعة — فقط",
        "placeholder alpha Δ cafe\u{0301}",
        "اسم طويل تجريبي متعدد الكلمات 📦",
        "Mixed 🗂️ simple data",
        "إسم متكرر",
    ];
    let mut report = DriveInventoryReport {
        drive_letter: "G".into(),
        file_candidate_coverage: if known {
            FileCandidateCoverage::RecordedBounded { retained: rows }
        } else {
            FileCandidateCoverage::RequiresFullAnalysis
        },
        ..Default::default()
    };
    if subtab == CleanerSubTab::Smart {
        report.smart_findings = (0..rows)
            .map(|i| SmartFinding {
                id: format!("fabricated-id-{}", i % 37),
                path: PathBuf::from(format!(r"G:\Fabricated\row-{i}")),
                name: format!("{} {i}", names[i % names.len()]),
                size_bytes: 1_048_576 * (rows - i) as u64,
                file_count: 1 + (i % 127) as u32,
                age_days: 30 + (i % 500) as u32,
                category: match i % 3 {
                    0 => SmartFileCategory::ObservationOnly,
                    1 => SmartFileCategory::OldInstaller,
                    _ => SmartFileCategory::LogOrDump,
                },
                reason_ar: format!("وصف تجريبي دون أي عملية — {}", names[(i + 2) % names.len()]),
                review_origin: SmartReviewOrigin::Unavailable,
                is_dir: i.is_multiple_of(2),
                selected: false,
            })
            .collect();
    } else {
        report.top_dirs = (0..rows)
            .map(|i| TreeNodeSummary {
                frn: 10 + i as u64,
                parent_frn: 5,
                name: format!("{} {i}", names[i % names.len()]),
                full_path: PathBuf::from(format!(r"G:\Fabricated\row-{i}")),
                size_bytes: 1_048_576 * (rows - i) as u64,
                pct_of_drive: Some(100.0 * (rows - i) as f32 / rows.max(1) as f32),
                file_count: 1 + (i % 127) as u32,
                is_dir: i.is_multiple_of(2),
                mtime_secs: 0,
            })
            .collect();
        report.top_dirs_tracked_count = Some(rows);
    }
    // Inject one fabricated accepted report into the pure state model, not
    // an actual spawned worker or command. No file/path access occurs.
    let scan_id = state.begin_clean_scan();
    state.apply_event(WorkerEvent::Analyzed {
        drive: "G".into(),
        scan_id,
        summary: UiSummary::from_items(&[], 1, false, None, None, None),
        items: Vec::new(),
        inventory: Some(report),
        has_quarantine: false,
    });
    assert_eq!(state.completed_clean_scan, Some(scan_id));
    state
}

// Exact isolated model of successful normal publication, after drawing and
// all first-review checks. No host, render target or pointer dispatch.
#[inline(never)]
fn retain_full_scene(slot: &mut Option<Scene>, scene: Scene) {
    *slot = Some(scene);
}

#[inline(never)]
fn retain_scene_without_paint(slot: &mut Option<Scene>, mut scene: Scene) {
    drop(std::mem::take(&mut scene.cmds));
    *slot = Some(scene);
}

fn assert_before_publish_equal(old: &Scene, new: &Scene) {
    assert_eq!(old.cmds, new.cmds, "same actual paint commands before release");
    assert_eq!(paint_footprint(old), paint_footprint(new));
    assert_eq!(format!("{old:?}"), format!("{new:?}"));
}

fn assert_nonpaint_exact(old: &Scene, new: &Scene) {
    assert!(new.cmds.is_empty());
    assert_eq!(new.cmds.capacity(), 0);
    // Derived Debug includes every private keyboard/evidence/scroll and
    // public Scene field. Compare complete nonpaint representations.
    let mut expected = old.clone();
    expected.cmds = Vec::new();
    assert_eq!(format!("{expected:?}"), format!("{new:?}"));

    assert_eq!(old.width.to_bits(), new.width.to_bits());
    assert_eq!(old.height.to_bits(), new.height.to_bits());
    assert_eq!(old.content_viewport, new.content_viewport);
    assert_eq!(old.content_height.to_bits(), new.content_height.to_bits());
    assert_eq!(old.max_scroll.to_bits(), new.max_scroll.to_bits());
    assert_eq!(old.scroll_offset.to_bits(), new.scroll_offset.to_bits());
    match (&old.scrollbar, &new.scrollbar) {
        (Some(a), Some(b)) => {
            assert_eq!(a.track, b.track);
            assert_eq!(a.thumb, b.thumb);
            assert_eq!(a.max_scroll.to_bits(), b.max_scroll.to_bits());
        }
        (None, None) => {}
        _ => panic!("scrollbar changed"),
    }
    assert_eq!(old.hits.len(), new.hits.len());
    for (a, b) in old.hits.iter().zip(&new.hits) {
        assert_eq!(a.rect, b.rect);
        assert_eq!(a.action, b.action);
        let target = |s: &Scene| {
            s.keyboard_target(&a.action)
                .map(|h| (h.rect, h.action.clone()))
        };
        assert_eq!(target(old), target(new));
        let r = a.rect;
        for (x, y) in [
            (r.x, r.y),
            (r.right(), r.bottom()),
            (r.x + r.w * 0.5, r.y + r.h * 0.5),
            (r.x - 0.125, r.y - 0.125),
            (r.right() + 0.125, r.bottom() + 0.125),
        ] {
            assert_eq!(old.hit_test(x, y), new.hit_test(x, y));
        }
    }
    // Include boundary/overlap/non-hit positions independent of row keys.
    for row in 0..=12 {
        for col in 0..=16 {
            let x = -1.0 + old.width * col as f32 / 15.0;
            let y = -1.0 + old.height * row as f32 / 11.0;
            assert_eq!(old.hit_test(x, y), new.hit_test(x, y));
        }
    }
}

fn dealloc_only(events: AllocationEvents) -> (usize, usize) {
    assert_eq!(events.alloc_calls, 0);
    assert_eq!(events.alloc_bytes, 0);
    assert_eq!(events.realloc_calls, 0);
    assert_eq!(events.realloc_old_bytes, 0);
    assert_eq!(events.realloc_new_bytes, 0);
    (events.dealloc_calls, events.dealloc_bytes)
}

fn add_drop(a: (usize, usize), b: (usize, usize)) -> (usize, usize) {
    (a.0 + b.0, a.1 + b.1)
}

fn subtract_paint(total: (usize, usize), paint: PaintFootprint) -> (usize, usize) {
    (
        total.0.checked_sub(paint.allocations).expect("paint included"),
        total.1.checked_sub(paint.bytes).expect("paint bytes included"),
    )
}

#[test]
fn synthetic_published_scene_releases_only_draw_payload_earlier() {
    let mut sequence_count = 0;
    for (subtab, cap) in [(CleanerSubTab::Smart, 150), (CleanerSubTab::Tree, 120)] {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for known in [true, false] {
                for (width, height) in [(640.0, 460.0), (820.0, 560.0), (1060.0, 780.0)] {
                    for rows in [0, 4, cap] {
                        let mut state = fabricated_state(subtab, rows, theme, known);
                        let old_first = build_scene(&state, width, height, None, None);
                        let new_first = build_scene(&state, width, height, None, None);
                        assert_before_publish_equal(&old_first, &new_first);
                        let first = paint_footprint(&old_first);
                        state.set_current_scroll(old_first.max_scroll * 0.733);
                        let old_second = build_scene(&state, width, height, None, None);
                        let new_second = build_scene(&state, width, height, None, None);
                        assert_before_publish_equal(&old_second, &new_second);
                        let second = paint_footprint(&old_second);
                        let mut old_slot = None;
                        let mut new_slot = None;

                        let (_, old_publish1) =
                            count_allocations(|| retain_full_scene(&mut old_slot, old_first));
                        let (_, new_publish1) = count_allocations(|| {
                            retain_scene_without_paint(&mut new_slot, new_first)
                        });
                        assert_eq!(dealloc_only(old_publish1), (0, 0));
                        assert_eq!(
                            dealloc_only(new_publish1),
                            (first.allocations, first.bytes)
                        );
                        assert_eq!(paint_footprint(old_slot.as_ref().unwrap()), first);
                        assert_nonpaint_exact(
                            old_slot.as_ref().unwrap(),
                            new_slot.as_ref().unwrap(),
                        );

                        let (_, old_publish2) =
                            count_allocations(|| retain_full_scene(&mut old_slot, old_second));
                        let (_, new_publish2) = count_allocations(|| {
                            retain_scene_without_paint(&mut new_slot, new_second)
                        });
                        assert_eq!(
                            dealloc_only(new_publish2),
                            add_drop(
                                subtract_paint(dealloc_only(old_publish2), first),
                                (second.allocations, second.bytes)
                            )
                        );
                        assert_eq!(paint_footprint(old_slot.as_ref().unwrap()), second);
                        assert_nonpaint_exact(
                            old_slot.as_ref().unwrap(),
                            new_slot.as_ref().unwrap(),
                        );

                        let (_, old_retire) = count_allocations(|| old_slot = None);
                        let (_, new_retire) = count_allocations(|| new_slot = None);
                        assert!(old_slot.is_none() && new_slot.is_none());
                        assert_eq!(
                            dealloc_only(new_retire),
                            subtract_paint(dealloc_only(old_retire), second)
                        );
                        let old_total = add_drop(
                            add_drop(dealloc_only(old_publish1), dealloc_only(old_publish2)),
                            dealloc_only(old_retire),
                        );
                        let new_total = add_drop(
                            add_drop(dealloc_only(new_publish1), dealloc_only(new_publish2)),
                            dealloc_only(new_retire),
                        );
                        assert_eq!(old_total, new_total, "same eventual drop work");
                        sequence_count += 1;
                        println!(
                            "PAINT_RETAIN {subtab:?}-{theme:?}-{width}x{height}-{rows}-known{known} \
                             first_cmds={} first_text={} first_vec_capacity={} first_text_bytes={} \
                             first_release_allocs={} first_release_bytes={} \
                             second_cmds={} second_text={} second_vec_capacity={} second_text_bytes={} \
                             second_release_allocs={} second_release_bytes={} \
                             eventual_equal_frees={} eventual_equal_bytes={} \
                             no_new_alloc_or_realloc=true exact_nonpaint=true",
                            first.commands,
                            first.text_runs,
                            first.vec_capacity,
                            first.text_capacity,
                            first.allocations,
                            first.bytes,
                            second.commands,
                            second.text_runs,
                            second.vec_capacity,
                            second.text_capacity,
                            second.allocations,
                            second.bytes,
                            old_total.0,
                            old_total.1,
                        );
                    }
                }
            }
        }
    }
    assert_eq!(sequence_count, 72);
    println!(
        "PAINT_RETAIN_GATE sequences={sequence_count}/72 publications=144/144 \
         exact_nonpaint=true eventual_equal_drop=true \
         paint_released_earlier=true no_alloc_or_realloc=true no_renderer_or_worker"
    );
}
