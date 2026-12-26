//! QA-only retired empty analyzed-row backing witness.
//! Pure local fabricated no-drive/reset-retirement path; no worker/backend,
//! scan, real filesystem/device, cleanup/undo result, or authority change.
use super::*;
use fadda_core::{AiSuggestion, FileCandidateCoverage, FolderClass, NetRefVerdict};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Events {
    alloc_calls: usize,
    alloc_bytes: usize,
    dealloc_calls: usize,
    dealloc_bytes: usize,
    realloc_calls: usize,
    realloc_old_bytes: usize,
    realloc_new_bytes: usize,
}

thread_local! {
    static ACTIVE: Cell<Option<Events>> = const { Cell::new(None) };
}

fn record(update: impl FnOnce(&mut Events)) {
    let _ = ACTIVE.try_with(|active| {
        if let Some(mut count) = active.get() {
            update(&mut count);
            active.set(Some(count));
        }
    });
}

struct ScopedAllocator;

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

fn count_scope<T>(work: impl FnOnce() -> T) -> (T, Events) {
    ACTIVE.with(|active| assert!(active.replace(Some(Events::default())).is_none()));
    let value = black_box(work());
    let events = ACTIVE.with(|active| active.replace(None).expect("active region"));
    (value, events)
}

const FLOOR: usize = 1_048_576;

// Model only. It never clears, filters, or changes a nonempty item vector;
// after existing retirement has already cleared it, move out only the
// otherwise-unused allocation. There is no allocation or worker operation.
fn release_empty_backing(rows: &mut Vec<AnalyzedItem>) -> bool {
    if !rows.is_empty()
        || rows
            .capacity()
            .saturating_mul(std::mem::size_of::<AnalyzedItem>())
            < FLOOR
    {
        return false;
    }
    drop(std::mem::take(rows));
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    NoDrive,
    MissingCleaner,
    InitialReset,
    Present,
}

#[derive(Clone, Copy)]
struct Case {
    label: &'static str,
    count: usize,
    route: Route,
    expect_release: bool,
}

const CASES: [Case; 7] = [
    Case {
        label: "large-no-drive",
        count: 30_000,
        route: Route::NoDrive,
        expect_release: true,
    },
    Case {
        label: "large-missing-cleaner",
        count: 24_000,
        route: Route::MissingCleaner,
        expect_release: true,
    },
    Case {
        label: "large-initial-reset",
        count: 30_000,
        route: Route::InitialReset,
        expect_release: true,
    },
    Case {
        label: "small-no-drive",
        count: 47,
        route: Route::NoDrive,
        expect_release: false,
    },
    Case {
        label: "small-missing-cleaner",
        count: 47,
        route: Route::MissingCleaner,
        expect_release: false,
    },
    Case {
        label: "empty-no-drive",
        count: 0,
        route: Route::NoDrive,
        expect_release: false,
    },
    Case {
        label: "present-case-insensitive",
        count: 24_000,
        route: Route::Present,
        expect_release: false,
    },
];

fn drive(letter: &str) -> NativeDriveInfo {
    NativeDriveInfo {
        letter: letter.into(),
        label: "fabricated".into(),
        drive_type: "SSD".into(),
        filesystem: "NTFS".into(),
        total_bytes: 1024,
        free_bytes: 512,
        used_bytes: 512,
        is_system_drive: letter == "C",
    }
}

fn analyzed_row(i: usize) -> AnalyzedItem {
    let ai = (!i.is_multiple_of(3)).then(|| AiSuggestion {
        probs: [0.0; 10],
        top_class: FolderClass::Cache,
        top_confidence: 0.0,
        junk_confidence: 0.0,
        veto_confidence: 0.0,
        abstained: false,
        explanation_ar: "مراجعة تجريبية".into(),
        explanation_en: "fabricated explanation".into(),
    });
    AnalyzedItem {
        path: PathBuf::from(format!("fabricated-مسار-{i}")),
        size_bytes: 1_048_576 + i as u64,
        file_count: 1 + (i % 79) as u32,
        tier: [
            VerdictTier::Review,
            VerdictTier::FoundByAi,
            VerdictTier::ProtectedOrUnknown,
            VerdictTier::Safe,
        ][i % 4],
        rule_id: i.is_multiple_of(2).then(|| format!("fixture_rule_{i}")),
        owner_app: i.is_multiple_of(3).then(|| "fabricated-app".into()),
        reason_ar: format!("مراجعة تجريبية {i}"),
        reason_en: "fabricated reason".into(),
        ai,
        netref: NetRefVerdict {
            source: "fabricated memo".into(),
            ..Default::default()
        },
        selected: i.is_multiple_of(5),
    }
}

fn make_state(case: Case) -> AppState {
    let mut state = AppState::new("fabricated-storage".into(), false, false, false);
    state.cleaner_drive = if case.route == Route::Present {
        "g"
    } else {
        "G"
    }
    .into();
    state.undelete_source_drive = "C".into();
    state.appmove_target_drive = "D".into();
    state.drives = vec![drive("C"), drive("G"), drive("D")];
    state.drives_loaded = true;
    state.drives_busy = false;
    // Pure typed metadata, no proof or authorization. No use of the worker
    // or any action handler, even for the fabricated Safe enum value.
    for i in 0..case.count {
        state.analyzed_items.push(analyzed_row(i));
    }
    state.summary = Some(UiSummary::from_items(
        &state.analyzed_items,
        17,
        false,
        None,
        None,
        None,
    ));
    state.inventory = Some(DriveInventoryReport {
        drive_letter: "G".into(),
        total_bytes: 1_048_576,
        file_candidate_coverage: FileCandidateCoverage::RequiresFullAnalysis,
        ..Default::default()
    });
    state.tree_stack.push((10, "fabricated-parent".into()));
    state.tree_nodes.push(TreeNodeSummary {
        frn: 10,
        parent_frn: 5,
        name: "fabricated node".into(),
        full_path: PathBuf::from("fabricated-node"),
        size_bytes: 1024,
        pct_of_drive: None,
        file_count: 1,
        is_dir: true,
        mtime_secs: 0,
    });
    state.tree_loading = true;
    state.tree_tracked_count = Some(1);
    state
        .selected_safe_paths
        .insert(PathBuf::from("fabricated-selection"));
    state.selected_smart_ids.insert("inert-id".into());
    state.completed_clean_scan = Some(3);
    state.expanded_item_idx = Some(0);
    state.safe_page = 4;
    state
}

fn owners(rows: &[AnalyzedItem]) -> Vec<[usize; 16]> {
    let str_owner = |s: &String| (s.as_ptr() as usize, s.capacity());
    rows.iter()
        .map(|item| {
            let (rule_ptr, rule_cap) = item.rule_id.as_ref().map_or((0, 0), str_owner);
            let (app_ptr, app_cap) = item.owner_app.as_ref().map_or((0, 0), str_owner);
            let (ai_ar_ptr, ai_ar_cap) = item
                .ai
                .as_ref()
                .map_or((0, 0), |a| str_owner(&a.explanation_ar));
            let (ai_en_ptr, ai_en_cap) = item
                .ai
                .as_ref()
                .map_or((0, 0), |a| str_owner(&a.explanation_en));
            [
                item.path.as_os_str().as_encoded_bytes().as_ptr() as usize,
                item.path.capacity(),
                rule_ptr,
                rule_cap,
                app_ptr,
                app_cap,
                item.reason_ar.as_ptr() as usize,
                item.reason_ar.capacity(),
                item.reason_en.as_ptr() as usize,
                item.reason_en.capacity(),
                ai_ar_ptr,
                ai_ar_cap,
                ai_en_ptr,
                ai_en_cap,
                item.netref.source.as_ptr() as usize,
                item.netref.source.capacity(),
            ]
        })
        .collect()
}

fn route_drives(route: Route) -> Vec<NativeDriveInfo> {
    match route {
        Route::NoDrive => Vec::new(),
        Route::MissingCleaner => vec![drive("C"), drive("D")],
        Route::InitialReset | Route::Present => vec![drive("C"), drive("G"), drive("D")],
    }
}

#[test]
fn local_drive_retirement_empty_analyzed_backing_witness_exact() {
    let row_bytes = std::mem::size_of::<AnalyzedItem>();
    let mut cases = 0usize;
    let mut retired = 0usize;
    let mut released = 0usize;
    let mut small = 0usize;
    let mut nonretired = 0usize;
    for case in CASES {
        let mut state = make_state(case);
        let pre_ptr = state.analyzed_items.as_ptr();
        let pre_cap = state.analyzed_items.capacity();
        let pre_request = state.tree_request_id;
        let pre_inventory = format!("{:?}", state.inventory);
        let pre_smart_selection = state.selected_smart_ids.clone();
        let present = case.route == Route::Present;
        let live_metadata = present.then(|| format!("{:?}", state.analyzed_items));
        let live_owners = present.then(|| owners(&state.analyzed_items));
        let live_summary = present.then(|| format!("{:?}", state.summary));
        let live_safe = present.then(|| state.selected_safe_paths.clone());
        let live_tree = present.then(|| state.tree_nodes.clone());
        // Exact existing local method, solely fabricated drive descriptions.
        // No WorkerEvent result, cleanup, undo, backend, or actual IO.
        state.apply_drives(route_drives(case.route), case.route == Route::InitialReset);
        assert!(state.drives_loaded && !state.drives_busy);
        assert_eq!(format!("{:?}", state.inventory), pre_inventory);
        assert_eq!(state.selected_smart_ids, pre_smart_selection);
        assert_eq!(state.analyzed_items.capacity(), pre_cap);
        assert_eq!(state.analyzed_items.as_ptr(), pre_ptr);

        if present {
            nonretired += 1;
            assert_eq!(state.cleaner_drive, "g");
            assert_eq!(state.analyzed_items.len(), case.count);
            assert_eq!(state.tree_request_id, pre_request);
            assert!(state.tree_loading);
            assert_eq!(state.tree_tracked_count, Some(1));
            assert_eq!(state.tree_stack.len(), 1);
            assert_eq!(state.safe_page, 4);
            assert_eq!(state.expanded_item_idx, Some(0));
            assert_eq!(state.completed_clean_scan, Some(3));
            assert_eq!(
                format!("{:?}", state.analyzed_items),
                live_metadata.as_ref().unwrap().as_str()
            );
            assert_eq!(
                &owners(&state.analyzed_items),
                live_owners.as_ref().unwrap()
            );
            assert_eq!(
                format!("{:?}", state.summary),
                live_summary.as_ref().unwrap().as_str()
            );
            assert_eq!(&state.selected_safe_paths, live_safe.as_ref().unwrap());
            assert_eq!(&state.tree_nodes, live_tree.as_ref().unwrap());
        } else {
            retired += 1;
            assert!(state.analyzed_items.is_empty());
            assert!(state.summary.is_none());
            assert!(state.tree_nodes.is_empty() && state.tree_stack.is_empty());
            assert_eq!(state.tree_tracked_count, None);
            assert_eq!(state.tree_request_id, pre_request.wrapping_add(1));
            assert!(!state.tree_loading);
            assert!(state.selected_safe_paths.is_empty());
            assert!(state.pending_clean.is_none());
            assert_eq!(state.completed_clean_scan, None);
            assert_eq!(state.expanded_item_idx, None);
            assert_eq!(state.safe_page, 0);
            if case.route == Route::NoDrive {
                assert!(state.drives.is_empty());
                assert_eq!(state.cleaner_drive, "G");
            } else {
                assert_eq!(state.cleaner_drive, "C");
            }
        }
        let after_clear_cap = state.analyzed_items.capacity();
        let after_clear_ptr = state.analyzed_items.as_ptr();
        let eligible = state.analyzed_items.is_empty() && after_clear_cap * row_bytes >= FLOOR;
        assert_eq!(
            eligible, case.expect_release,
            "actual empty slack gate: {}",
            case.label
        );
        // All state fields except allocation backing must remain identical.
        // Full debug of retired state contains no user rows; for the live
        // control use full item metadata/owners snapshot separately.
        let state_before = (!present).then(|| format!("{state:?}"));
        let other_capacities = [
            state.tree_nodes.capacity(),
            state.tree_stack.capacity(),
            state.drives.capacity(),
        ];
        let (did_release, events) =
            count_scope(|| release_empty_backing(&mut state.analyzed_items));
        assert_eq!(did_release, case.expect_release);
        assert_eq!(events.alloc_calls, 0);
        assert_eq!(events.alloc_bytes, 0);
        assert_eq!(events.realloc_calls, 0);
        if did_release {
            released += 1;
            assert!(state.analyzed_items.is_empty());
            assert_eq!(state.analyzed_items.capacity(), 0);
            assert_ne!(state.analyzed_items.as_ptr(), after_clear_ptr);
            assert_eq!(events.dealloc_calls, 1);
            assert_eq!(events.dealloc_bytes, after_clear_cap * row_bytes);
        } else {
            if !present {
                small += 1;
            }
            assert_eq!(state.analyzed_items.capacity(), after_clear_cap);
            assert_eq!(state.analyzed_items.as_ptr(), after_clear_ptr);
            assert_eq!(events, Events::default());
        }
        if let Some(snapshot) = state_before {
            assert_eq!(format!("{state:?}"), snapshot);
        } else {
            assert_eq!(
                format!("{:?}", state.analyzed_items),
                live_metadata.unwrap()
            );
            assert_eq!(owners(&state.analyzed_items), live_owners.unwrap());
            assert_eq!(format!("{:?}", state.summary), live_summary.unwrap());
            assert_eq!(state.selected_safe_paths, live_safe.unwrap());
            assert_eq!(state.tree_nodes, live_tree.unwrap());
        }
        assert_eq!(
            other_capacities,
            [
                state.tree_nodes.capacity(),
                state.tree_stack.capacity(),
                state.drives.capacity(),
            ]
        );
        assert_eq!(format!("{:?}", state.inventory), pre_inventory);
        assert_eq!(state.selected_smart_ids, pre_smart_selection);

        cases += 1;
        println!(
            "ANALYZED_EMPTY_BACKING case={} route={:?} original_rows={} current_rows={} \
             native_row_bytes={row_bytes} cap_before_clear={pre_cap} cap_after_clear={after_clear_cap} \
             cap_after_model={} clear_ptr_same=true released={did_release} \
             net_backing_bytes={} alloc={} dealloc={} dealloc_bytes={} exact_state=true no_worker=true",
            case.label,
            case.route,
            case.count,
            state.analyzed_items.len(),
            state.analyzed_items.capacity(),
            (after_clear_cap - state.analyzed_items.capacity()) * row_bytes,
            events.alloc_calls,
            events.dealloc_calls,
            events.dealloc_bytes
        );
    }
    assert_eq!(cases, 7);
    assert_eq!(retired, 6);
    assert_eq!(released, 3);
    assert_eq!(small, 3);
    assert_eq!(nonretired, 1);
    println!(
        "ANALYZED_EMPTY_GATE cases={cases}/7 retired={retired}/6 released={released}/3 \
         below={small}/3 nonretired={nonretired}/1 exact_state=true no_timing_or_rss=true"
    );
}
