//! QA-only retained backing witness, not a product report change.
//! Pure fabricated metadata; no acquisition, filesystem, device, worker,
//! proof, token, action, or actual scan. Existing report producer untouched.
use crate::PersistentIndex;
use fadda_core::{
    AnalyzedItem, DirAggregate, DriveInventoryReport, FileCandidateCoverage, IndexedFileEntry,
    NetRefVerdict, SmartFileCategory, TreeNodeSummary, VerdictTier,
};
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

const COMPACT_SLACK_BYTES: usize = 1_048_576;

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

// Isolated proposed last-mile report-only compaction. This does not replace
// the existing projection, sort, tie order, eligibility, cap or coverage.
#[inline(never)]
fn compact_report_root_rows(rows: &mut Vec<TreeNodeSummary>) -> PackResult {
    if unused_bytes(rows) < COMPACT_SLACK_BYTES {
        return PackResult::BelowFloor;
    }

    let mut packed = Vec::new();
    if packed.try_reserve_exact(rows.len()).is_err() {
        return PackResult::ReserveRefused;
    }

    // Existing strings/paths are moved with the row structs, not cloned.
    // Reservation succeeded before ownership moves, so failure has kept
    // the original Vec and all rows intact.
    packed.append(rows);
    *rows = packed;
    PackResult::Packed
}

#[derive(Clone, Copy)]
struct Case {
    label: &'static str,
    dirs: usize,
    fanout: usize,
    files: usize,
    known: bool,
    ties: bool,
    expect_pack: bool,
}

const CASES: [Case; 7] = [
    Case {
        label: "empty-known",
        dirs: 0,
        fanout: 0,
        files: 0,
        known: true,
        ties: false,
        expect_pack: false,
    },
    Case {
        label: "normal-mixed",
        dirs: 47,
        fanout: 47,
        files: 13,
        known: true,
        ties: false,
        expect_pack: false,
    },
    Case {
        label: "small-cutoff-ties",
        dirs: 151,
        fanout: 151,
        files: 19,
        known: true,
        ties: true,
        expect_pack: false,
    },
    Case {
        label: "large-skew-small-root",
        dirs: 48_021,
        fanout: 53,
        files: 600,
        known: true,
        ties: false,
        expect_pack: false,
    },
    Case {
        label: "wide-known",
        dirs: 18_731,
        fanout: 18_731,
        files: 733,
        known: true,
        ties: false,
        expect_pack: true,
    },
    Case {
        label: "wide-unknown-stale",
        dirs: 73_129,
        fanout: 73_129,
        files: 501,
        known: false,
        ties: false,
        expect_pack: true,
    },
    Case {
        label: "wide-cutoff-ties",
        dirs: 44_321,
        fanout: 44_321,
        files: 4096,
        known: true,
        ties: true,
        expect_pack: true,
    },
];

fn fabricated_path(i: usize, name: &str) -> PathBuf {
    let base = format!(r"X:\Fabricated\row-{i}-{name}");
    #[cfg(windows)]
    if i.is_multiple_of(127) {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        let mut units: Vec<u16> = base.encode_utf16().collect();
        // Synthetic ill-formed display input; no access to the path.
        units.push(0xd800);
        return PathBuf::from(OsString::from_wide(&units));
    }
    PathBuf::from(base)
}

fn fabricated_dir(frn: u64, parent: u64, name: String, path: PathBuf, bytes: u64) -> DirAggregate {
    let own_files = (frn % 47) as u32;
    DirAggregate {
        frn,
        parent_frn: parent,
        name,
        full_path: path,
        own_bytes: bytes,
        own_files,
        subtree_bytes: bytes,
        subtree_files: own_files,
        newest_mtime_secs: 7_000_000 + frn,
        oldest_mtime_secs: 6_000_000,
        ext_hist: [0; 16],
        has_cache_tag: false,
        has_executables: false,
        dirty: false,
        cached_ai: None,
    }
}

fn fabricated_report(case: Case) -> DriveInventoryReport {
    let mut index = PersistentIndex::new(0, 0, 0);
    let names = [
        "مجلد تجريبي",
        "alpha cafe\u{0301}",
        "بيانات مصطنعة 📦",
        "same-name",
        "مراجعة بلا محتوى",
    ];
    let mut total_bytes: u64 = 0;
    let mut total_files: u32 = 0;
    let mut nested_bytes: u64 = 0;
    let mut nested_files: u32 = 0;
    for i in 0..case.dirs {
        let frn = 100 + i as u64;
        let parent = if i < case.fanout { 5 } else { 100 };
        let name = if i.is_multiple_of(19) {
            String::new()
        } else {
            names[i % names.len()].to_owned()
        };
        let size = if i.is_multiple_of(37) {
            0
        } else if case.ties {
            8 * 1_048_576
        } else {
            (1 + (i * 13 % 8191) as u64) * 1_048_576
        };
        let dir = fabricated_dir(frn, parent, name, fabricated_path(i, names[i % 5]), size);
        total_bytes += dir.own_bytes;
        total_files += dir.own_files;
        if parent != 5 {
            nested_bytes += dir.own_bytes;
            nested_files += dir.own_files;
        }
        index.nodes.insert(frn, dir);
    }
    if nested_files > 0 || nested_bytes > 0 {
        let anchor = index.nodes.get_mut(&100).expect("fabricated parent");
        anchor.subtree_bytes += nested_bytes;
        anchor.subtree_files += nested_files;
    }
    let rows: Vec<_> = (0..case.files)
        .map(|i| {
            let parent = if case.fanout == case.dirs || i.is_multiple_of(5) {
                5
            } else {
                100
            };
            IndexedFileEntry {
                path: fabricated_path(i + 1_000_000, names[i % names.len()]),
                name: format!("{}-{i}", names[i % names.len()]),
                size_bytes: if i.is_multiple_of(41) {
                    0
                } else if case.ties {
                    8 * 1_048_576
                } else {
                    (5 + (i % 120) as u64) * 1_048_576
                },
                mtime_secs: 10_000,
                parent_frn: parent,
                category: match i % 3 {
                    0 => SmartFileCategory::OldInstaller,
                    1 => SmartFileCategory::LogOrDump,
                    _ => SmartFileCategory::ArchiveOrBackup,
                },
            }
        })
        .collect();
    let root_file_bytes: u64 = rows
        .iter()
        .filter(|row| row.parent_frn == 5)
        .map(|row| row.size_bytes)
        .sum();
    let root_file_count = rows.iter().filter(|row| row.parent_frn == 5).count() as u32;
    let nested_file_bytes: u64 = rows
        .iter()
        .filter(|row| row.parent_frn != 5)
        .map(|row| row.size_bytes)
        .sum();
    let nested_file_count = rows.len() as u32 - root_file_count;
    if nested_file_count > 0 {
        let anchor = index.nodes.get_mut(&100).expect("fabricated file parent");
        anchor.own_bytes += nested_file_bytes;
        anchor.subtree_bytes += nested_file_bytes;
        anchor.own_files += nested_file_count;
        anchor.subtree_files += nested_file_count;
    }
    let mut root = fabricated_dir(
        5,
        5,
        "fabricated-root".into(),
        PathBuf::from(r"X:\Fabricated"),
        root_file_bytes,
    );
    root.own_files = root_file_count;
    root.subtree_bytes = total_bytes + root_file_bytes + nested_file_bytes;
    root.subtree_files = total_files + root_file_count + nested_file_count;
    index.nodes.insert(5, root);
    if case.known {
        index.record_file_candidates(rows);
    } else {
        // Stale fabricated rows must remain unavailable to this report.
        index.indexed_files = rows;
    }
    let analyzed: Vec<_> = (0..17)
        .map(|i| AnalyzedItem {
            path: fabricated_path(i + 2_000_000, "inert-observation"),
            size_bytes: (i as u64 + 1) * 1_048_576,
            file_count: i as u32,
            tier: if i.is_multiple_of(2) {
                VerdictTier::Review
            } else {
                VerdictTier::FoundByAi
            },
            rule_id: None,
            owner_app: None,
            reason_ar: "عرض وصفي مصطنع".into(),
            reason_en: "fabricated metadata only".into(),
            ai: None,
            netref: NetRefVerdict::default(),
            selected: false,
        })
        .collect();
    // Exactly the existing producer. Its sort, cap, rows, and coverage
    // have not been modified under this QA branch.
    let report = index.build_inventory_report("X", 42, 80_000_000, &analyzed);
    assert!(report.top_dirs.len() <= 150);
    if case.known {
        assert_eq!(
            report.file_candidate_coverage,
            FileCandidateCoverage::RecordedBounded {
                retained: case.files
            }
        );
        assert!(report.top_dirs_tracked_count.is_some());
    } else {
        assert_eq!(
            report.file_candidate_coverage,
            FileCandidateCoverage::RequiresFullAnalysis
        );
        assert!(report.top_dirs_tracked_count.is_none());
        assert!(report.top_dirs.iter().all(|row| row.is_dir));
        assert!(report.largest_files.is_empty());
    }
    report
}

fn assert_rows_exact(a: &[TreeNodeSummary], b: &[TreeNodeSummary]) {
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b) {
        assert_eq!(x.frn, y.frn);
        assert_eq!(x.parent_frn, y.parent_frn);
        assert_eq!(x.name, y.name);
        assert_eq!(x.full_path, y.full_path);
        assert_eq!(x.size_bytes, y.size_bytes);
        assert_eq!(
            x.pct_of_drive.map(f32::to_bits),
            y.pct_of_drive.map(f32::to_bits)
        );
        assert_eq!(x.file_count, y.file_count);
        assert_eq!(x.is_dir, y.is_dir);
        assert_eq!(x.mtime_secs, y.mtime_secs);
    }
}

fn assert_report_exact(a: &DriveInventoryReport, b: &DriveInventoryReport) {
    assert_eq!(a.drive_letter, b.drive_letter);
    assert_eq!(a.total_files, b.total_files);
    assert_eq!(a.total_dirs, b.total_dirs);
    assert_eq!(a.total_bytes, b.total_bytes);
    assert_eq!(a.elapsed_ms, b.elapsed_ms);
    assert_eq!(a.scan_mode, b.scan_mode);
    assert_rows_exact(&a.top_dirs, &b.top_dirs);
    assert_eq!(a.top_dirs_tracked_count, b.top_dirs_tracked_count);
    assert_eq!(a.file_candidate_coverage, b.file_candidate_coverage);
    assert_eq!(a.largest_files, b.largest_files);
    assert_eq!(a.smart_findings, b.smart_findings);
    assert_eq!(a.duplicate_groups, b.duplicate_groups);
    assert_eq!(a.duplicate_coverage, b.duplicate_coverage);
}

fn row_owners(rows: &[TreeNodeSummary]) -> Vec<(usize, usize, usize, usize)> {
    rows.iter()
        .map(|row| {
            let path = row.full_path.as_os_str().as_encoded_bytes();
            (
                row.name.as_ptr() as usize,
                row.name.capacity(),
                path.as_ptr() as usize,
                path.len(),
            )
        })
        .collect()
}

fn assert_compaction(
    rows: &mut Vec<TreeNodeSummary>,
    expected: PackResult,
) -> (usize, usize, AllocationEvents) {
    let old_rows = rows.clone();
    let owners = row_owners(rows);
    let capacity_before = rows.capacity();
    let pointer_before = rows.as_ptr();
    let len = rows.len();
    let unit = std::mem::size_of::<TreeNodeSummary>();
    let expected_slack = unused_bytes(rows);
    assert_eq!(
        expected_slack >= COMPACT_SLACK_BYTES,
        expected != PackResult::BelowFloor
    );
    let fail_size = (expected == PackResult::ReserveRefused).then_some(len * unit);
    let (actual, events) = count_allocations(fail_size, || compact_report_root_rows(rows));
    assert_eq!(actual, expected);
    assert_rows_exact(rows, &old_rows);
    assert_eq!(
        row_owners(rows),
        owners,
        "nested owned buffers must not be cloned"
    );
    assert_eq!(events.realloc_calls, 0);
    match expected {
        PackResult::BelowFloor => {
            assert_eq!(events, AllocationEvents::default());
            assert_eq!(rows.capacity(), capacity_before);
            assert_eq!(rows.as_ptr(), pointer_before);
        }
        PackResult::ReserveRefused => {
            assert_eq!(events.alloc_calls, 0);
            assert_eq!(events.alloc_bytes, 0);
            assert_eq!(events.dealloc_calls, 0);
            assert_eq!(events.dealloc_bytes, 0);
            assert_eq!(events.failed_calls, 1);
            assert_eq!(events.failed_bytes, len * unit);
            assert_eq!(rows.capacity(), capacity_before);
            assert_eq!(rows.as_ptr(), pointer_before);
        }
        PackResult::Packed => {
            assert!(len > 0);
            // Native actual capacity/requested bytes must meet the
            // predeclared reduction; reserve_exact only guarantees at least
            // len, not cross-platform exact capacity.
            assert!(rows.capacity() >= len);
            assert!(rows.capacity() < capacity_before);
            assert_ne!(rows.as_ptr(), pointer_before);
            assert_eq!(events.alloc_calls, 1);
            assert_eq!(events.alloc_bytes, rows.capacity() * unit);
            assert_eq!(events.dealloc_calls, 1);
            assert_eq!(events.dealloc_bytes, capacity_before * unit);
            assert_eq!(events.failed_calls, 0);
            assert_eq!(events.failed_bytes, 0);
            assert!(events.dealloc_bytes - events.alloc_bytes >= COMPACT_SLACK_BYTES);
        }
    }
    (capacity_before, rows.capacity(), events)
}

#[test]
fn pure_root_report_retained_backing_compaction_witness() {
    let mut packed_cases = 0;
    let mut below_cases = 0;
    let mut refusal_cases = 0;
    let unit = std::mem::size_of::<TreeNodeSummary>();
    let mut boundary_sample = None;
    for case in CASES {
        let mut report = fabricated_report(case);
        let old_report = report.clone();
        let tracked_before = report.top_dirs_tracked_count;
        let coverage_before = report.file_candidate_coverage;
        if case.label == "wide-cutoff-ties" {
            let before = assert_compaction(&mut report.top_dirs, PackResult::ReserveRefused);
            assert_report_exact(&old_report, &report);
            println!(
                "ROOT_PACK_REFUSAL {} rows={} cap_before={} cap_after={} \
                 failed_bytes={} exact_original=true",
                case.label,
                report.top_dirs.len(),
                before.0,
                before.1,
                before.2.failed_bytes,
            );
            refusal_cases += 1;
        }
        let expected = if case.expect_pack {
            packed_cases += 1;
            PackResult::Packed
        } else {
            below_cases += 1;
            PackResult::BelowFloor
        };
        let (before, after, events) = assert_compaction(&mut report.top_dirs, expected);
        assert_report_exact(&old_report, &report);
        assert_eq!(tracked_before, report.top_dirs_tracked_count);
        assert_eq!(coverage_before, report.file_candidate_coverage);
        if case.label == "normal-mixed" {
            boundary_sample = Some(report.top_dirs.clone());
        }
        println!(
            "ROOT_PACK {} dirs={} fanout={} known={} files={} returned={} tracked={tracked_before:?} \
             cap_before={before} cap_after={after} unit_bytes={unit} \
             unused_before={} unused_after={} alloc={} alloc_bytes={} dealloc={} dealloc_bytes={} \
             packed={} exact_all_fields=true moved_owners=true no_worker_or_scan=true",
            case.label,
            case.dirs,
            case.fanout,
            case.known,
            case.files,
            report.top_dirs.len(),
            (before - report.top_dirs.len()) * unit,
            (after - report.top_dirs.len()) * unit,
            events.alloc_calls,
            events.alloc_bytes,
            events.dealloc_calls,
            events.dealloc_bytes,
            case.expect_pack,
        );
    }

    // Pure explicit threshold neighbors, independent of the producer's
    // allocator growth pattern. No report count/order or value changes.
    let sample = boundary_sample.expect("ordinary root sample");
    let threshold_elements = COMPACT_SLACK_BYTES.div_ceil(unit);
    let mut boundary_cases = 0;
    for delta in [-1isize, 0, 1] {
        let spare = (threshold_elements as isize + delta) as usize;
        let mut rows = Vec::with_capacity(sample.len() + spare);
        rows.extend(sample.iter().cloned());
        // Native actual Vec capacity, not assumed allocator excess.
        assert_eq!(rows.capacity(), sample.len() + spare);
        let expected = if delta < 0 {
            PackResult::BelowFloor
        } else {
            PackResult::Packed
        };
        let (before, after, events) = assert_compaction(&mut rows, expected);
        assert_rows_exact(&rows, &sample);
        println!(
            "ROOT_PACK_BOUNDARY delta={delta} returned={} cap_before={before} cap_after={after} \
             unit_bytes={unit} slack_before={} alloc={} dealloc={} packed={}",
            rows.len(),
            (before - rows.len()) * unit,
            events.alloc_calls,
            events.dealloc_calls,
            expected == PackResult::Packed,
        );
        boundary_cases += 1;
    }
    assert_eq!(
        (packed_cases, below_cases, refusal_cases, boundary_cases),
        (3, 4, 1, 3)
    );
    println!(
        "ROOT_PACK_GATE report_cases=7/7 packed={packed_cases}/3 below={below_cases}/4 \
         refusal={refusal_cases}/1 boundary={boundary_cases}/3 \
         exact_order_fields_coverage=true moved_owners=true no_scan_or_worker=true"
    );
}
