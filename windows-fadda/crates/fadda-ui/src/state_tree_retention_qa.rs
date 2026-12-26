//! QA-only retained TreeChildrenLoaded backing witness.
//! No actual worker/backend/scanning/files/device or navigation dispatch.
//! Every input row and the immutable DriveInventoryReport are fabricated;
//! only the existing local current/stale request acceptance handler runs.
use super::*;
use fadda_core::FileCandidateCoverage;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct AllocationEvents {
    alloc_calls: usize,
    alloc_bytes: usize,
    dealloc_calls: usize,
    dealloc_bytes: usize,
    realloc_calls: usize,
    realloc_old_bytes: usize,
    realloc_new_bytes: usize,
    failed_calls: usize,
    failed_bytes: usize,
}

thread_local! {
    // Constant, non-allocating TLS. Only the test thread's explicitly
    // measured region is counted; other test-harness allocations are ignored.
    static ACTIVE: Cell<Option<AllocationEvents>> = const { Cell::new(None) };
    static FAIL_SIZE: Cell<Option<usize>> = const { Cell::new(None) };
}

fn record(update: impl FnOnce(&mut AllocationEvents)) {
    let _ = ACTIVE.try_with(|active| {
        if let Some(mut count) = active.get() {
            update(&mut count);
            active.set(Some(count));
        }
    });
}

fn refuse_exactly_once(size: usize) -> bool {
    FAIL_SIZE
        .try_with(|slot| {
            if slot.get() == Some(size) {
                slot.set(None);
                true
            } else {
                false
            }
        })
        .unwrap_or(false)
}

struct ScopedAllocator;

// This global allocator belongs only to the selected fadda-index lib test
// executable. No production build gets the test module or allocator.
#[global_allocator]
static ALLOCATOR: ScopedAllocator = ScopedAllocator;

unsafe impl GlobalAlloc for ScopedAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if refuse_exactly_once(layout.size()) {
            record(|c| {
                c.failed_calls = c.failed_calls.saturating_add(1);
                c.failed_bytes = c.failed_bytes.saturating_add(layout.size());
            });
            return std::ptr::null_mut();
        }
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
        if refuse_exactly_once(layout.size()) {
            record(|c| {
                c.failed_calls += 1;
                c.failed_bytes += layout.size();
            });
            return std::ptr::null_mut();
        }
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

fn count_allocations<T>(
    fail_size: Option<usize>,
    work: impl FnOnce() -> T,
) -> (T, AllocationEvents) {
    FAIL_SIZE.with(|slot| assert!(slot.replace(fail_size).is_none()));
    ACTIVE.with(|active| {
        assert!(active.replace(Some(AllocationEvents::default())).is_none());
    });
    let value = black_box(work());
    let events = ACTIVE.with(|active| active.replace(None).expect("active region"));
    let remaining_failure = FAIL_SIZE.with(|slot| slot.replace(None));
    assert!(
        remaining_failure.is_none(),
        "requested synthetic refusal was not consumed"
    );
    (value, events)
}

const MIN_UNUSED_BYTES: usize = 1_048_576;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PackResult {
    BelowFloor,
    Packed,
    ReserveRefused,
}

fn unused_bytes(rows: &Vec<TreeNodeSummary>) -> usize {
    rows.capacity()
        .saturating_sub(rows.len())
        .saturating_mul(std::mem::size_of::<TreeNodeSummary>())
}

// Hypothesis model only, after the existing accepted filter. No source
// producer, navigation, worker, or action code is modified by this witness.
fn compact_held_tree_rows(rows: &mut Vec<TreeNodeSummary>) -> PackResult {
    if unused_bytes(rows) < MIN_UNUSED_BYTES {
        return PackResult::BelowFloor;
    }
    let mut packed = Vec::new();
    if packed.try_reserve_exact(rows.len()).is_err() {
        return PackResult::ReserveRefused;
    }
    packed.append(rows);
    *rows = packed;
    PackResult::Packed
}

#[derive(Clone, Copy)]
struct Case {
    label: &'static str,
    capacity: usize,
    len: usize,
    known: bool,
    all_files: bool,
    tracked_count: Option<usize>,
    expect_pack: bool,
}

// Capacity choices from previously measured direct synthetic projection
// cohorts, not a new real scan or an invocation of the backend. The event
// payloads themselves contain at most 150 fabricated rows.
const CASES: [Case; 8] = [
    Case {
        label: "small-known",
        capacity: 32,
        len: 19,
        known: true,
        all_files: false,
        tracked_count: Some(19),
        expect_pack: false,
    },
    Case {
        label: "small-unavailable",
        capacity: 32,
        len: 17,
        known: false,
        all_files: false,
        tracked_count: Some(17),
        expect_pack: false,
    },
    Case {
        label: "empty-known",
        capacity: 0,
        len: 0,
        known: true,
        all_files: false,
        tracked_count: Some(0),
        expect_pack: false,
    },
    Case {
        label: "skew-known",
        capacity: 4096,
        len: 150,
        known: true,
        all_files: false,
        tracked_count: Some(2103),
        expect_pack: false,
    },
    Case {
        label: "wide-known-100k",
        capacity: 131_072,
        len: 150,
        known: true,
        all_files: false,
        tracked_count: Some(95_597),
        expect_pack: true,
    },
    Case {
        label: "wide-known-1m",
        capacity: 1_048_576,
        len: 150,
        known: true,
        all_files: false,
        tracked_count: Some(942_632),
        expect_pack: true,
    },
    Case {
        label: "wide-unavailable-mixed-stale",
        capacity: 1_048_576,
        len: 150,
        known: false,
        all_files: false,
        tracked_count: Some(942_632),
        expect_pack: true,
    },
    Case {
        label: "wide-unavailable-all-files-stale",
        capacity: 131_072,
        len: 150,
        known: false,
        all_files: true,
        tracked_count: Some(95_597),
        expect_pack: true,
    },
];

fn fabricated_path(i: usize) -> PathBuf {
    #[cfg(windows)]
    {
        if i.is_multiple_of(17) {
            use std::os::windows::ffi::OsStringExt;
            return PathBuf::from(std::ffi::OsString::from_wide(&[
                0x51,
                0x3a,
                0x5c,
                0xd800,
                0x41,
                (0x30 + i % 10) as u16,
            ]));
        }
    }
    PathBuf::from(format!("fabricated-tree-مسار-{i}"))
}

fn row(i: usize, is_dir: bool) -> TreeNodeSummary {
    TreeNodeSummary {
        frn: if is_dir { 10 + (i % 13) as u64 } else { 0 },
        parent_frn: 10,
        name: format!("عنصر-{i}"),
        full_path: fabricated_path(i),
        size_bytes: 1024 + (i % 31) as u64,
        pct_of_drive: if i.is_multiple_of(7) {
            None
        } else if i.is_multiple_of(11) {
            Some(-0.0)
        } else {
            Some((i % 23) as f32)
        },
        file_count: 1 + (i % 97) as u32,
        is_dir,
        mtime_secs: 1_800_000_000 + i as u64,
    }
}

fn fabricated_projection(case: Case) -> TreeChildrenProjection {
    let mut rows = Vec::with_capacity(case.capacity);
    for i in 0..case.len {
        rows.push(row(i, !case.all_files && i.is_multiple_of(2)));
    }
    TreeChildrenProjection {
        rows,
        tracked_count: case.tracked_count,
    }
}

fn state_for_case(known: bool) -> AppState {
    let mut state = AppState::new("fabricated-storage".into(), false, false, false);
    state.cleaner_drive = "G".into();
    state.inventory = Some(DriveInventoryReport {
        drive_letter: "G".into(),
        total_bytes: 1_048_576,
        file_candidate_coverage: if known {
            FileCandidateCoverage::RecordedBounded { retained: 150 }
        } else {
            FileCandidateCoverage::RequiresFullAnalysis
        },
        top_dirs: vec![row(0, true)],
        top_dirs_tracked_count: Some(1),
        ..Default::default()
    });
    state.tree_stack.push((10, "fabricated-parent".into()));
    state.selected_smart_ids.insert("inert-selection".into());
    state
}

// Only changes local state and creates a command value; never sends it.
fn request_id(state: &mut AppState, parent: u64) -> u64 {
    let WorkerCmd::TreeChildren {
        parent_frn,
        total_bytes,
        request_id,
    } = state.request_tree_children(parent)
    else {
        panic!("unexpected local request value")
    };
    assert_eq!(parent_frn, parent);
    assert_eq!(total_bytes, 1_048_576);
    request_id
}

fn same_rows(a: &[TreeNodeSummary], b: &[TreeNodeSummary]) {
    assert_eq!(a, b);
    for (x, y) in a.iter().zip(b) {
        assert_eq!(x.full_path.as_os_str(), y.full_path.as_os_str());
        assert_eq!(
            x.pct_of_drive.map(f32::to_bits),
            y.pct_of_drive.map(f32::to_bits)
        );
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            assert!(x
                .full_path
                .as_os_str()
                .encode_wide()
                .eq(y.full_path.as_os_str().encode_wide()));
        }
    }
}

fn owner(row: &TreeNodeSummary) -> [usize; 5] {
    let path = row.full_path.as_os_str().as_encoded_bytes();
    [
        row.name.as_ptr() as usize,
        row.name.capacity(),
        path.as_ptr() as usize,
        path.len(),
        row.full_path.capacity(),
    ]
}

fn owners(rows: &[TreeNodeSummary]) -> Vec<[usize; 5]> {
    rows.iter().map(owner).collect()
}

fn assert_inventory_shape(state: &AppState, known: bool) {
    let inv = state.inventory.as_ref().expect("fabricated inventory");
    assert_eq!(inv.drive_letter, "G");
    assert_eq!(inv.total_bytes, 1_048_576);
    assert_eq!(inv.file_candidates_recorded(), known);
    assert_eq!(inv.top_dirs_tracked_count, Some(1));
    same_rows(&inv.top_dirs, &[row(0, true)]);
}

fn assert_compaction(
    rows: &mut Vec<TreeNodeSummary>,
    expected: PackResult,
) -> (usize, usize, AllocationEvents) {
    let snapshot = rows.clone();
    let owned = owners(rows);
    let before = rows.capacity();
    let ptr = rows.as_ptr();
    let len = rows.len();
    let unit = std::mem::size_of::<TreeNodeSummary>();
    assert_eq!(
        unused_bytes(rows) >= MIN_UNUSED_BYTES,
        expected != PackResult::BelowFloor
    );
    let fail_size = (expected == PackResult::ReserveRefused).then_some(len * unit);
    let (got, events) = count_allocations(fail_size, || compact_held_tree_rows(rows));
    assert_eq!(got, expected);
    same_rows(&snapshot, rows);
    assert_eq!(owners(rows), owned);
    assert_eq!(events.realloc_calls, 0);
    match expected {
        PackResult::BelowFloor => {
            assert_eq!(events, AllocationEvents::default());
            assert_eq!(rows.capacity(), before);
            assert_eq!(rows.as_ptr(), ptr);
        }
        PackResult::ReserveRefused => {
            assert!(len > 0);
            assert_eq!(events.alloc_calls, 0);
            assert_eq!(events.alloc_bytes, 0);
            assert_eq!(events.dealloc_calls, 0);
            assert_eq!(events.dealloc_bytes, 0);
            assert_eq!(events.failed_calls, 1);
            assert_eq!(events.failed_bytes, len * unit);
            assert_eq!(rows.capacity(), before);
            assert_eq!(rows.as_ptr(), ptr);
        }
        PackResult::Packed => {
            assert!(rows.capacity() >= len && rows.capacity() < before);
            assert_ne!(rows.as_ptr(), ptr);
            assert_eq!(events.alloc_calls, usize::from(len != 0));
            assert_eq!(events.alloc_bytes, rows.capacity() * unit);
            assert_eq!(events.dealloc_calls, 1);
            assert_eq!(events.dealloc_bytes, before * unit);
            assert_eq!(events.failed_calls, 0);
            assert_eq!(events.failed_bytes, 0);
            assert!(events.dealloc_bytes > events.alloc_bytes);
        }
    }
    (before, rows.capacity(), events)
}

fn duplicate_reply_ignored(state: &mut AppState, id: u64) {
    let snapshot = state.tree_nodes.clone();
    let cap = state.tree_nodes.capacity();
    let ptr = state.tree_nodes.as_ptr();
    let owned = owners(&state.tree_nodes);
    let tracked = state.tree_tracked_count;
    let stack = state.tree_stack.clone();
    let selected = state.selected_smart_ids.clone();
    assert!(!state.tree_loading);
    state.apply_event(WorkerEvent::TreeChildrenLoaded {
        request_id: id,
        projection: TreeChildrenProjection {
            rows: vec![row(999, true)],
            tracked_count: Some(999),
        },
    });
    same_rows(&snapshot, &state.tree_nodes);
    assert_eq!(state.tree_nodes.capacity(), cap);
    assert_eq!(state.tree_nodes.as_ptr(), ptr);
    assert_eq!(owners(&state.tree_nodes), owned);
    assert_eq!(state.tree_tracked_count, tracked);
    assert_eq!(state.tree_stack, stack);
    assert_eq!(state.selected_smart_ids, selected);
    assert!(!state.tree_loading);
}

#[test]
fn actual_tree_event_retained_backing_witness_exact() {
    let unit = std::mem::size_of::<TreeNodeSummary>();
    let mut packed = 0usize;
    let mut below = 0usize;
    let mut refused = 0usize;
    let mut cases = 0usize;
    let mut stale_controls = 0usize;
    for case in CASES {
        let mut state = state_for_case(case.known);
        let stack = state.tree_stack.clone();
        let selected = state.selected_smart_ids.clone();
        let id = request_id(&mut state, 10);
        let projection = fabricated_projection(case);
        let input_cap = projection.rows.capacity();
        let input_ptr = projection.rows.as_ptr();
        let expected: Vec<_> = projection
            .rows
            .iter()
            .filter(|row| row.is_dir || case.known)
            .cloned()
            .collect();
        let expected_owners: Vec<_> = projection
            .rows
            .iter()
            .filter(|row| row.is_dir || case.known)
            .map(owner)
            .collect();
        state.apply_event(WorkerEvent::TreeChildrenLoaded {
            request_id: id,
            projection,
        });
        same_rows(&expected, &state.tree_nodes);
        assert_eq!(owners(&state.tree_nodes), expected_owners);
        assert_eq!(
            state.tree_tracked_count,
            if case.known { case.tracked_count } else { None }
        );
        assert_eq!(state.tree_request_id, id);
        assert!(!state.tree_loading);
        assert_eq!(state.tree_stack, stack);
        assert_eq!(state.selected_smart_ids, selected);
        assert_inventory_shape(&state, case.known);

        let accepted_cap = state.tree_nodes.capacity();
        let accepted_ptr_same = state.tree_nodes.as_ptr() == input_ptr;
        let old_unused = unused_bytes(&state.tree_nodes);
        // Predeclared high slack and below-floor controls. No fixture tuning
        // if native accept does not retain the expected substantial backing.
        assert_eq!(
            old_unused >= MIN_UNUSED_BYTES,
            case.expect_pack,
            "actual accepted slack gate: {}",
            case.label
        );

        // Nonloading/duplicate request is unchanged before and after model.
        duplicate_reply_ignored(&mut state, id);
        stale_controls += 1;
        if case.label == "wide-known-1m" {
            let (before, after, events) =
                assert_compaction(&mut state.tree_nodes, PackResult::ReserveRefused);
            assert_eq!(accepted_cap, before);
            assert_eq!(owners(&state.tree_nodes), expected_owners);
            println!(
                "TREE_EVENT_PACK_REFUSAL case={} rows={} cap_before={before} cap_after={after} \
                 failed_bytes={} exact_original=true",
                case.label,
                state.tree_nodes.len(),
                events.failed_bytes
            );
            refused += 1;
        }
        let expected_pack = if case.expect_pack {
            packed += 1;
            PackResult::Packed
        } else {
            below += 1;
            PackResult::BelowFloor
        };
        let (before, after, events) = assert_compaction(&mut state.tree_nodes, expected_pack);
        assert_eq!(before, accepted_cap);
        same_rows(&expected, &state.tree_nodes);
        assert_eq!(owners(&state.tree_nodes), expected_owners);
        assert_eq!(state.tree_stack, stack);
        assert_eq!(state.selected_smart_ids, selected);
        assert_eq!(
            state.tree_tracked_count,
            if case.known { case.tracked_count } else { None }
        );
        assert_eq!(state.tree_request_id, id);
        assert!(!state.tree_loading);
        assert_inventory_shape(&state, case.known);
        duplicate_reply_ignored(&mut state, id);
        stale_controls += 1;
        cases += 1;
        println!(
            "TREE_EVENT_PACK case={} known={} input_rows={} accepted_rows={} unit_bytes={unit} \
             input_cap={input_cap} accepted_cap={accepted_cap} packed_cap={after} \
             accepted_ptr_same={accepted_ptr_same} unused_before={old_unused} unused_after={} \
             net_backing_bytes={} alloc={} alloc_bytes={} dealloc={} dealloc_bytes={} \
             packed={} exact_filter_order_coverage=true nested_owners_exact=true no_worker=true",
            case.label,
            case.known,
            case.len,
            state.tree_nodes.len(),
            unused_bytes(&state.tree_nodes),
            (before - after) * unit,
            events.alloc_calls,
            events.alloc_bytes,
            events.dealloc_calls,
            events.dealloc_bytes,
            case.expect_pack,
        );
    }
    assert_eq!(cases, 8);
    assert_eq!(packed, 4);
    assert_eq!(below, 4);
    assert_eq!(refused, 1);
    assert_eq!(stale_controls, 16);
    println!(
        "TREE_EVENT_PACK_GATE cases={cases}/8 packed={packed}/4 below={below}/4 \
         refused={refused}/1 duplicate_stale={stale_controls}/16 exact=true no_timing_or_rss=true"
    );
}

#[test]
fn actual_tree_event_stale_navigation_controls_no_dispatch() {
    let mut state = state_for_case(true);
    let stale = request_id(&mut state, 10);
    let current = request_id(&mut state, 20);
    state.apply_event(WorkerEvent::TreeChildrenLoaded {
        request_id: stale,
        projection: TreeChildrenProjection {
            rows: vec![row(7, true)],
            tracked_count: Some(777),
        },
    });
    assert!(state.tree_loading);
    assert_eq!(state.tree_request_id, current);
    assert!(state.tree_nodes.is_empty());
    assert_eq!(state.tree_tracked_count, None);
    state.apply_event(WorkerEvent::TreeChildrenLoaded {
        request_id: current,
        projection: TreeChildrenProjection {
            rows: vec![row(8, true)],
            tracked_count: Some(1),
        },
    });
    same_rows(&state.tree_nodes, &[row(8, true)]);
    assert!(!state.tree_loading);
    assert_eq!(state.tree_tracked_count, Some(1));

    let stale = request_id(&mut state, 10);
    state.show_root_tree();
    let root = state.tree_nodes.clone();
    let root_cap = state.tree_nodes.capacity();
    let root_ptr = state.tree_nodes.as_ptr();
    let root_owners = owners(&state.tree_nodes);
    state.apply_event(WorkerEvent::TreeChildrenLoaded {
        request_id: stale,
        projection: TreeChildrenProjection {
            rows: vec![row(9, true)],
            tracked_count: Some(9),
        },
    });
    same_rows(&state.tree_nodes, &root);
    assert_eq!(state.tree_nodes.capacity(), root_cap);
    assert_eq!(state.tree_nodes.as_ptr(), root_ptr);
    assert_eq!(owners(&state.tree_nodes), root_owners);
    assert_eq!(state.tree_tracked_count, Some(1));

    let stale = request_id(&mut state, 10);
    // Existing begin method retires local state; no actual scan is submitted.
    state.begin_clean_scan();
    let cap = state.tree_nodes.capacity();
    let ptr = state.tree_nodes.as_ptr();
    state.apply_event(WorkerEvent::TreeChildrenLoaded {
        request_id: stale,
        projection: TreeChildrenProjection {
            rows: vec![row(4, true)],
            tracked_count: Some(4),
        },
    });
    assert!(state.tree_nodes.is_empty());
    assert_eq!(state.tree_nodes.capacity(), cap);
    assert_eq!(state.tree_nodes.as_ptr(), ptr);
    assert_eq!(state.tree_tracked_count, None);
    assert!(!state.tree_loading);
    println!("TREE_EVENT_STALE_GATE old_request=true after_root=true after_local_reanalysis=true current_accepted=true no_dispatch=true");
}
