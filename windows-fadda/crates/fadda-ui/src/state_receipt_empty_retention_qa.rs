//! QA-only retained analyzed-row backing after inert local receipt state.
//! Fabricated reports, local receipt enum values and local AppState only.
//! No WorkerCmd, backend, actual cleanup/quarantine/Undo, device, files or IO.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Deleted,
    Quarantined,
    Undone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Ok,
    Info,
    Err,
}

#[derive(Clone, Copy)]
struct Case {
    label: &'static str,
    kind: Kind,
    outcome: Outcome,
    count: usize,
    missing: bool,
    receipt_clears: bool,
}

// Frozen separate receipt-local retirement conditions. A missing-drive
// overlap is already handled by the existing apply_drives release path;
// the held post-clear helper must not perform another release.
const CASES: [Case; 15] = [
    Case {
        label: "stable-deleted-ok",
        kind: Kind::Deleted,
        outcome: Outcome::Ok,
        count: 24_000,
        missing: false,
        receipt_clears: true,
    },
    Case {
        label: "stable-deleted-info",
        kind: Kind::Deleted,
        outcome: Outcome::Info,
        count: 24_000,
        missing: false,
        receipt_clears: false,
    },
    Case {
        label: "stable-deleted-err",
        kind: Kind::Deleted,
        outcome: Outcome::Err,
        count: 24_000,
        missing: false,
        receipt_clears: false,
    },
    Case {
        label: "stable-quarantined-ok",
        kind: Kind::Quarantined,
        outcome: Outcome::Ok,
        count: 24_000,
        missing: false,
        receipt_clears: true,
    },
    Case {
        label: "stable-quarantined-info",
        kind: Kind::Quarantined,
        outcome: Outcome::Info,
        count: 24_000,
        missing: false,
        receipt_clears: true,
    },
    Case {
        label: "stable-quarantined-err",
        kind: Kind::Quarantined,
        outcome: Outcome::Err,
        count: 24_000,
        missing: false,
        receipt_clears: true,
    },
    Case {
        label: "stable-undone-ok",
        kind: Kind::Undone,
        outcome: Outcome::Ok,
        count: 24_000,
        missing: false,
        receipt_clears: true,
    },
    Case {
        label: "stable-undone-info",
        kind: Kind::Undone,
        outcome: Outcome::Info,
        count: 24_000,
        missing: false,
        receipt_clears: false,
    },
    Case {
        label: "stable-undone-err",
        kind: Kind::Undone,
        outcome: Outcome::Err,
        count: 24_000,
        missing: false,
        receipt_clears: true,
    },
    Case {
        label: "small-deleted-ok",
        kind: Kind::Deleted,
        outcome: Outcome::Ok,
        count: 47,
        missing: false,
        receipt_clears: true,
    },
    Case {
        label: "small-quarantined-err",
        kind: Kind::Quarantined,
        outcome: Outcome::Err,
        count: 47,
        missing: false,
        receipt_clears: true,
    },
    Case {
        label: "small-undone-err",
        kind: Kind::Undone,
        outcome: Outcome::Err,
        count: 47,
        missing: false,
        receipt_clears: true,
    },
    Case {
        label: "missing-deleted-err",
        kind: Kind::Deleted,
        outcome: Outcome::Err,
        count: 24_000,
        missing: true,
        receipt_clears: false,
    },
    Case {
        label: "missing-quarantined-info",
        kind: Kind::Quarantined,
        outcome: Outcome::Info,
        count: 24_000,
        missing: true,
        receipt_clears: true,
    },
    Case {
        label: "missing-undone-info",
        kind: Kind::Undone,
        outcome: Outcome::Info,
        count: 24_000,
        missing: true,
        receipt_clears: false,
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
    state.cleaner_drive = "G".into();
    state.undelete_source_drive = "C".into();
    state.appmove_target_drive = "D".into();
    state.drives = vec![drive("C"), drive("G"), drive("D")];
    state.drives_loaded = true;
    state.drives_busy = false;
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
    state.clean_scan_id = 41;
    state.completed_clean_scan = Some(41);
    state.expanded_item_idx = Some(0);
    state.safe_page = 4;
    state.cleaner_busy = true;
    state.can_undo = false;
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

fn expected_tone(outcome: Outcome) -> StatusTone {
    match outcome {
        Outcome::Ok => StatusTone::Success,
        Outcome::Info => StatusTone::Info,
        Outcome::Err => StatusTone::Error,
    }
}

// Merely fabricate a local completed-receipt value. Nothing is dispatched
// or executed. It carries only fake result text and fake drive descriptions.
fn fake_receipt(case: Case) -> WorkerEvent {
    let text = "fabricated local receipt, no operation performed".to_string();
    let result = match case.outcome {
        Outcome::Ok => ActionResult::Ok(text),
        Outcome::Info => ActionResult::Info(text),
        Outcome::Err => ActionResult::Err(text),
    };
    let drives = if case.missing {
        vec![drive("C"), drive("D")]
    } else {
        vec![drive("C"), drive("G"), drive("D")]
    };
    let has_quarantine = case.outcome != Outcome::Info;
    match case.kind {
        Kind::Deleted => WorkerEvent::DeletedSafe {
            result,
            drives,
            has_quarantine,
        },
        Kind::Quarantined => WorkerEvent::QuarantinedSmart {
            result,
            drives,
            has_quarantine,
        },
        Kind::Undone => WorkerEvent::Undone {
            result,
            drives,
            has_quarantine,
        },
    }
}

#[test]
fn local_fabricated_receipt_empty_analyzed_backing_model_exact() {
    let row_bytes = std::mem::size_of::<AnalyzedItem>();
    let mut cases = 0usize;
    let mut releases = 0usize;
    let mut below = 0usize;
    let mut overlaps = 0usize;
    let mut live = 0usize;
    for case in CASES {
        let mut state = make_state(case);
        let pre_cap = state.analyzed_items.capacity();
        let pre_ptr = state.analyzed_items.as_ptr();
        let pre_request = state.tree_request_id;
        let pre_scan_id = state.clean_scan_id;
        let pre_inventory = format!("{:?}", state.inventory);
        let pre_summary = format!("{:?}", state.summary);
        let pre_smart_selection = state.selected_smart_ids.clone();
        let pre_tree_stack = state.tree_stack.clone();
        let pre_tree_nodes = state.tree_nodes.clone();
        let invalidates_tree = case.kind != Kind::Deleted && case.receipt_clears;
        let retires = case.receipt_clears || case.missing;
        let pre_live_metadata = (!retires).then(|| format!("{:?}", state.analyzed_items));
        let pre_live_owners = (!retires).then(|| owners(&state.analyzed_items));

        // Existing local receipt-processing function only; there is no
        // worker, dispatcher, backend, command, action execution or IO.
        state.apply_event(fake_receipt(case));

        assert!(state.drives_loaded && !state.drives_busy);
        assert!(!state.cleaner_busy);
        assert_eq!(state.can_undo, case.outcome != Outcome::Info);
        assert_eq!(state.cleaner_drive, if case.missing { "C" } else { "G" });
        let banner = state
            .cleaner_status
            .as_ref()
            .expect("fabricated receipt status");
        assert_eq!(banner.tone, expected_tone(case.outcome));
        let expected_text = if invalidates_tree {
            "fabricated local receipt, no operation performed — أعد الفحص لتحديث القائمة"
        } else {
            "fabricated local receipt, no operation performed"
        };
        assert_eq!(banner.text, expected_text);
        assert!(state.selected_safe_paths.is_empty());
        assert!(state.pending_clean.is_none());
        assert_eq!(state.completed_clean_scan, None);
        assert_eq!(state.expanded_item_idx, None);
        assert_eq!(state.safe_page, 0);
        assert_eq!(
            state.clean_scan_id,
            pre_scan_id.wrapping_add(u64::from(case.kind == Kind::Undone && case.receipt_clears))
        );

        if invalidates_tree {
            assert!(state.inventory.is_none());
            assert!(state.selected_smart_ids.is_empty());
        } else {
            assert_eq!(format!("{:?}", state.inventory), pre_inventory);
            assert_eq!(state.selected_smart_ids, pre_smart_selection);
        }
        let tree_cleared = invalidates_tree || case.missing;
        assert_eq!(
            state.tree_request_id,
            pre_request
                .wrapping_add(u64::from(invalidates_tree))
                .wrapping_add(u64::from(case.missing))
        );
        if tree_cleared {
            assert!(state.tree_stack.is_empty() && state.tree_nodes.is_empty());
            assert_eq!(state.tree_tracked_count, None);
            assert!(!state.tree_loading);
        } else {
            assert_eq!(state.tree_stack, pre_tree_stack);
            assert_eq!(state.tree_nodes, pre_tree_nodes);
            assert_eq!(state.tree_tracked_count, Some(1));
            assert!(state.tree_loading);
        }
        if retires {
            assert!(state.analyzed_items.is_empty());
            assert!(state.summary.is_none());
        } else {
            assert_eq!(state.analyzed_items.len(), case.count);
            assert_eq!(format!("{:?}", state.summary), pre_summary);
            assert_eq!(
                format!("{:?}", state.analyzed_items),
                pre_live_metadata.as_ref().expect("live metadata").as_str()
            );
            assert_eq!(
                &owners(&state.analyzed_items),
                pre_live_owners.as_ref().unwrap()
            );
        }

        let after_receipt_cap = state.analyzed_items.capacity();
        let after_receipt_ptr = state.analyzed_items.as_ptr();
        let ptr_same = after_receipt_ptr == pre_ptr;
        if case.missing {
            overlaps += 1;
            assert_eq!(after_receipt_cap, 0);
            assert!(!ptr_same);
        } else {
            assert_eq!(after_receipt_cap, pre_cap);
            assert!(ptr_same);
        }

        let eligible = state.analyzed_items.is_empty() && after_receipt_cap * row_bytes >= FLOOR;
        let expected_release = retires && !case.missing && case.count == 24_000;
        assert_eq!(
            eligible, expected_release,
            "actual receipt empty slack: {}",
            case.label
        );
        // Full synthetic state, including historical receipt, selection, and
        // inventory/control data, must be unchanged by the held helper call.
        // All item data is inert; no nested retirement work is counted here.
        let snapshot = format!("{state:?}");
        let other_caps = [
            state.tree_nodes.capacity(),
            state.tree_stack.capacity(),
            state.drives.capacity(),
        ];
        let (_, events) =
            count_scope(|| release_retired_analyzed_backing(&mut state.analyzed_items));
        assert_eq!(events.alloc_calls, 0);
        assert_eq!(events.alloc_bytes, 0);
        assert_eq!(events.realloc_calls, 0);
        if expected_release {
            releases += 1;
            assert!(state.analyzed_items.is_empty());
            assert_eq!(state.analyzed_items.capacity(), 0);
            assert_ne!(state.analyzed_items.as_ptr(), after_receipt_ptr);
            assert_eq!(events.dealloc_calls, 1);
            assert_eq!(events.dealloc_bytes, after_receipt_cap * row_bytes);
        } else {
            if !retires {
                live += 1;
            } else if !case.missing {
                below += 1;
            }
            assert_eq!(state.analyzed_items.capacity(), after_receipt_cap);
            assert_eq!(state.analyzed_items.as_ptr(), after_receipt_ptr);
            assert_eq!(events, Events::default());
        }
        assert_eq!(format!("{state:?}"), snapshot);
        assert_eq!(
            other_caps,
            [
                state.tree_nodes.capacity(),
                state.tree_stack.capacity(),
                state.drives.capacity(),
            ]
        );
        if !retires {
            assert_eq!(owners(&state.analyzed_items), pre_live_owners.unwrap());
            assert_eq!(
                format!("{:?}", state.analyzed_items),
                pre_live_metadata.unwrap()
            );
        }

        cases += 1;
        println!(
            "RECEIPT_EMPTY_BACKING case={} kind={:?} outcome={:?} missing={} \
             original_rows={} current_rows={} native_row_bytes={row_bytes} \
             cap_before={pre_cap} cap_after_receipt={after_receipt_cap} cap_after_model={} \
             receipt_clears={} retires={retires} receipt_ptr_same={ptr_same} released={expected_release} \
             net_backing_bytes={} alloc={} dealloc={} dealloc_bytes={} \
             exact_state=true no_backend_or_dispatch=true",
            case.label,
            case.kind,
            case.outcome,
            case.missing,
            case.count,
            state.analyzed_items.len(),
            state.analyzed_items.capacity(),
            case.receipt_clears,
            (after_receipt_cap - state.analyzed_items.capacity()) * row_bytes,
            events.alloc_calls,
            events.dealloc_calls,
            events.dealloc_bytes
        );
    }
    assert_eq!(cases, 15);
    assert_eq!(releases, 6);
    assert_eq!(below, 3);
    assert_eq!(overlaps, 3);
    assert_eq!(live, 3);
    println!(
        "RECEIPT_EMPTY_GATE cases={cases}/15 released={releases}/6 below={below}/3 \
         overlap={overlaps}/3 live={live}/3 exact_state=true no_timing_or_rss=true"
    );
}
