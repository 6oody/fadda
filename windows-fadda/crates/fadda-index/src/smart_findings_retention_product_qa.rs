//! Pure QA for actual SmartFinding report backing compaction.
//! Actual candidate entry point versus exact pinned previous report body.
//! No actual paths/files/device/acquisition/scan/worker/action or policy.
use super::*;
use fadda_core::{AiSuggestion, DirAggregate, FileCandidateCoverage, NetRefVerdict};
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

const NOW: u64 = 1_800_000_000;
#[derive(Clone, Copy)]
struct Scenario {
    name: &'static str,
    dirs: usize,
    root_fanout: usize,
    files: usize,
    analyzed: usize,
    unavailable: bool,
}

const SCENARIOS: [Scenario; 6] = [
    Scenario {
        name: "100k-skew-known",
        dirs: 100_000,
        root_fanout: 257,
        files: 6000,
        analyzed: 3000,
        unavailable: false,
    },
    Scenario {
        name: "100k-wide-known",
        dirs: 100_000,
        root_fanout: 99_999,
        files: 6000,
        analyzed: 3000,
        unavailable: false,
    },
    Scenario {
        name: "100k-skew-unavailable-folder-stress",
        dirs: 100_000,
        root_fanout: 257,
        files: 0,
        analyzed: 30_000,
        unavailable: true,
    },
    Scenario {
        name: "1m-skew-known",
        dirs: 1_000_000,
        root_fanout: 903,
        files: 6000,
        analyzed: 3000,
        unavailable: false,
    },
    Scenario {
        name: "1m-wide-known",
        dirs: 1_000_000,
        root_fanout: 999_999,
        files: 6000,
        analyzed: 3000,
        unavailable: false,
    },
    Scenario {
        name: "1m-skew-unavailable-folder-stress",
        dirs: 1_000_000,
        root_fanout: 903,
        files: 0,
        analyzed: 30_000,
        unavailable: true,
    },
];

fn hash(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn frn(ordinal: usize) -> u64 {
    if ordinal == 0 {
        5
    } else {
        1000 + ordinal as u64
    }
}

struct Fixture {
    index: PersistentIndex,
    analyzed: Vec<AnalyzedItem>,
}

// This is the held synthetic fixture hash, path/name, size and age pattern
// scaled to the six frozen scenarios, with direct typed metadata construction
// instead of even the prior synthetic builder. No real acquisition.
fn fixture(s: Scenario, seed_bias: u64) -> Fixture {
    assert!(s.files <= MAX_TRACKED_FILES);
    let root = PathBuf::from(r"Q:\synthetic");
    let mut index = PersistentIndex::new(0, 0, 0);
    index.nodes.reserve(s.dirs);
    for ordinal in 0..s.dirs {
        let id = frn(ordinal);
        let parent = if ordinal <= s.root_fanout {
            0
        } else {
            1 + (hash((ordinal as u64 + 51).wrapping_add(seed_bias)) as usize % (ordinal - 1))
        };
        let m = hash((ordinal as u64 + 107).wrapping_add(seed_bias));
        let name = if ordinal == 0 {
            String::new()
        } else if ordinal.is_multiple_of(9) {
            format!("مجلد_😀_{ordinal}")
        } else {
            format!("folder_{ordinal}")
        };
        let path = if ordinal == 0 {
            root.clone()
        } else {
            index.nodes[&frn(parent)].full_path.join(&name)
        };
        let own_bytes = if ordinal.is_multiple_of(17) {
            0
        } else if ordinal.is_multiple_of(11) {
            7 * 1024 * 1024
        } else {
            (m % 1024 + 1) * 1024 * 1024
        };
        let own_files = (m % 89) as u32;
        index.nodes.insert(
            id,
            DirAggregate {
                frn: id,
                parent_frn: frn(parent),
                name,
                full_path: path,
                own_bytes,
                own_files,
                subtree_bytes: own_bytes,
                subtree_files: own_files,
                newest_mtime_secs: NOW - m % 3600,
                oldest_mtime_secs: NOW - m % 3_600_000,
                ext_hist: [0; 16],
                has_cache_tag: false,
                has_executables: false,
                dirty: false,
                cached_ai: None,
            },
        );
    }
    let mut entries: Vec<IndexedFileEntry> = Vec::with_capacity(s.files);
    for i in 0..s.files {
        let h = hash((i as u64 + 8080).wrapping_add(seed_bias));
        let parent = if i.is_multiple_of(5) {
            5
        } else {
            frn(1 + (h as usize % (s.dirs - 1)))
        };
        let ext = ["msi", "zip", "dmp", "bin"][i % 4];
        let name = format!("ملف_{i}.{ext}");
        let mut path = index.nodes[&parent].full_path.join(&name);
        if i.is_multiple_of(19) {
            path = path.with_file_name(format!("مجلد/Downloads/{name}"));
        }
        if i.is_multiple_of(31) {
            path = PathBuf::from(format!(r"Q:\Windows\System32\{name}"));
        }
        if i.is_multiple_of(23) && i > 0 {
            path = PathBuf::from(entries[i - 1].path.to_string_lossy().to_ascii_uppercase());
        }
        let size = if i.is_multiple_of(7) {
            120 * 1024 * 1024
        } else {
            (h % 400 + 1) * 1024 * 1024
        };
        let category = [
            SmartFileCategory::OldInstaller,
            SmartFileCategory::ArchiveOrBackup,
            SmartFileCategory::LogOrDump,
            SmartFileCategory::LargeForgotten,
        ][i % 4];
        entries.push(IndexedFileEntry {
            path,
            name,
            size_bytes: size,
            mtime_secs: NOW - (h % 100) * 86_400,
            parent_frn: parent,
            category,
        });
        let node = index.nodes.get_mut(&parent).unwrap();
        node.own_bytes = node.own_bytes.saturating_add(size);
        node.own_files = node.own_files.saturating_add(1);
    }
    if s.unavailable {
        assert!(entries.is_empty());
        assert_eq!(
            index.file_candidate_coverage(),
            FileCandidateCoverage::RequiresFullAnalysis
        );
    } else {
        index.record_file_candidates(entries);
        assert_eq!(
            index.file_candidate_coverage(),
            FileCandidateCoverage::RecordedBounded { retained: s.files }
        );
    }
    assert_eq!(index.recorded_file_candidates().len(), s.files);
    assert_eq!(index.nodes.len(), s.dirs);
    // Only setup over already-fabricated nodes. The old aggregation method
    // is untouched and never timed as report work.
    index.recompute_subtrees();
    assert_eq!(index.root_frn(), Some(5));

    let mut analyzed: Vec<AnalyzedItem> = Vec::with_capacity(s.analyzed);
    for i in 0..s.analyzed {
        let h = hash((i as u64 + 7051).wrapping_add(seed_bias));
        let node = &index.nodes[&frn(1 + h as usize % (s.dirs - 1))];
        let path = if i.is_multiple_of(13) && i > 0 {
            analyzed[i - 1].path.clone()
        } else {
            node.full_path.clone()
        };
        let ai = (!i.is_multiple_of(3)).then(|| AiSuggestion {
            probs: [0.0; 10],
            top_class: [
                FolderClass::Cache,
                FolderClass::TempLog,
                FolderClass::DeadLeftover,
                FolderClass::InstallerArchive,
                FolderClass::BigBackupVm,
                FolderClass::PersonalData,
            ][i % 6],
            top_confidence: 0.0,
            junk_confidence: 0.0,
            veto_confidence: 0.0,
            abstained: false,
            explanation_ar: "اختبار".into(),
            explanation_en: "fixture".into(),
        });
        analyzed.push(AnalyzedItem {
            path,
            size_bytes: if i.is_multiple_of(17) {
                1
            } else {
                node.subtree_bytes
            },
            file_count: node.subtree_files,
            tier: [
                VerdictTier::Review,
                VerdictTier::FoundByAi,
                VerdictTier::Review,
                VerdictTier::ProtectedOrUnknown,
                VerdictTier::Safe,
            ][i % 5],
            rule_id: match i % 4 {
                0 => Some("sys_fixture".into()),
                1 => Some("fixture_review".into()),
                2 => Some(String::new()),
                _ => None,
            },
            owner_app: None,
            reason_ar: "مراجعة تجريبية".into(),
            reason_en: "synthetic review".into(),
            ai,
            netref: NetRefVerdict::default(),
            selected: i.is_multiple_of(2),
        });
    }
    Fixture { index, analyzed }
}

fn inert_node(frn: u64, parent_frn: u64, label: usize, size: u64) -> DirAggregate {
    DirAggregate {
        frn,
        parent_frn,
        name: format!("inert-{label}"),
        full_path: PathBuf::from(format!("fabricated-{label}")),
        own_bytes: 17 + (label % 47) as u64,
        own_files: (label % 17) as u32,
        subtree_bytes: size,
        subtree_files: (label % 23) as u32,
        newest_mtime_secs: 0,
        oldest_mtime_secs: 0,
        ext_hist: [0; 16],
        has_cache_tag: false,
        has_executables: false,
        dirty: false,
        cached_ai: None,
    }
}

const MIN_UNUSED_BYTES: usize = 1_048_576;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PackResult {
    BelowFloor,
    Packed,
    ReserveRefused,
}

fn unused_bytes(rows: &Vec<SmartFinding>) -> usize {
    rows.capacity()
        .saturating_sub(rows.len())
        .saturating_mul(std::mem::size_of::<SmartFinding>())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expect {
    RequirePack,
    RequireBelow,
    Observe,
}

fn actual(f: &Fixture) -> DriveInventoryReport {
    f.index.build_inventory_report("q", 19, NOW, &f.analyzed)
}

// Byte-identical pinned Stage40 report producer body, only private method name differs.
impl PersistentIndex {
    fn prior_smart_report_qa(
        &self,
        drive_letter: &str,
        elapsed_ms: u64,
        now_secs: u64,
        analyzed_items: &[AnalyzedItem],
    ) -> DriveInventoryReport {
        let root_frn = self.root_frn();
        let total_files: u64 = self.nodes.values().map(|n| n.own_files as u64).sum();
        let total_dirs = self.nodes.len() as u64;
        let total_bytes = root_frn
            .and_then(|r| self.nodes.get(&r))
            .map(|n| n.subtree_bytes)
            .unwrap_or_else(|| self.nodes.values().map(|n| n.own_bytes).sum());

        let mut root_projection = root_frn
            .map(|r| self.tree_children_projection(r, total_bytes))
            .unwrap_or_default();

        // Largest non-system files across the entire drive
        let largest_files = largest_non_system_files(self.recorded_file_candidates());

        // Smart findings combine AI/Review folders and metadata-based file heuristics.
        let mut findings: Vec<SmartFinding> = Vec::new();
        let mut seen_paths: fadda_core::FxHashSet<String> = fadda_core::FxHashSet::default();

        // 1. Surface Review + FoundByAi items from fadda-proof + fadda-ai (no longer hidden!)
        for item in analyzed_items {
            if matches!(item.tier, VerdictTier::Review | VerdictTier::FoundByAi)
                && item.size_bytes >= 512 * 1024
            {
                let key = item.path.to_string_lossy().to_ascii_lowercase();
                if !seen_paths.insert(key) {
                    continue;
                }
                // The Smart projection does not carry tag proof/time-of-action evidence.
                // An unmatched model result or ruleless review is useful only as an observation.
                let observation_only = item.tier == VerdictTier::FoundByAi
                    || item.rule_id.as_deref().is_none_or(str::is_empty);
                // Carry only the actual Review rule directly into this finding.
                // No rematch, inferred provenance, or new cleanup authority.
                let review_origin = match (item.tier, item.rule_id.as_ref()) {
                    (VerdictTier::Review, Some(rule_id)) if !rule_id.is_empty() => {
                        SmartReviewOrigin::RecordedReviewRule {
                            rule_id: rule_id.clone(),
                        }
                    }
                    _ => SmartReviewOrigin::AnalyzedObservation,
                };
                let cat = match item.ai.as_ref().map(|a| a.top_class) {
                    _ if observation_only => SmartFileCategory::ObservationOnly,
                    Some(FolderClass::DeadLeftover) => SmartFileCategory::DeadLeftover,
                    Some(FolderClass::InstallerArchive) => SmartFileCategory::OldInstaller,
                    Some(FolderClass::BigBackupVm) => SmartFileCategory::ArchiveOrBackup,
                    Some(FolderClass::TempLog) => SmartFileCategory::LogOrDump,
                    Some(FolderClass::Cache) => SmartFileCategory::TempOrCache,
                    _ => {
                        if item.rule_id.as_deref().unwrap_or("").starts_with("sys_") {
                            SmartFileCategory::SystemReview
                        } else {
                            SmartFileCategory::DeadLeftover
                        }
                    }
                };
                let name = item
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| item.path.to_string_lossy().into_owned());
                findings.push(SmartFinding {
                    id: format!("dir:{:x}", fnv1a_64(item.path.to_string_lossy().as_bytes())),
                    path: item.path.clone(),
                    name,
                    size_bytes: item.size_bytes,
                    file_count: item.file_count,
                    age_days: 0,
                    category: cat,
                    reason_ar: if observation_only {
                        "الأدلة المتاحة لا تكفي للتنظيف الآمن؛ للعرض فقط".into()
                    } else {
                        item.reason_ar.clone()
                    },
                    review_origin,
                    is_dir: true,
                    selected: false, // Always unticked by default for transparent user control
                });
            }
        }

        // 2. Smart single-file useless analysis (old installers, archives/backups, dumps/logs, large forgotten)
        for f in self.recorded_file_candidates() {
            let age_days = if f.mtime_secs > 0 && now_secs > f.mtime_secs {
                ((now_secs - f.mtime_secs) / 86_400) as u32
            } else {
                0
            };

            let maybe_reason: Option<(SmartFileCategory, String)> = match f.category {
                SmartFileCategory::OldInstaller if f.size_bytes >= 5 * 1024 * 1024 => {
                    Some((
                        SmartFileCategory::OldInstaller,
                        if age_days >= 14 {
                            format!("ملف تثبيت لم يُعدّل منذ {age_days} يوماً؛ مش دليل إنه اتثبت أو مش مطلوب.")
                        } else {
                            "ملف تثبيت/صورة قرص للمراجعة؛ مش دليل إنه زائد.".into()
                        },
                    ))
                }
                SmartFileCategory::LogOrDump if f.size_bytes >= 1024 * 1024 => Some((
                    SmartFileCategory::LogOrDump,
                    "ملف تشخيص للمراجعة؛ ممكن يحتوي بيانات شخصية.".into(),
                )),
                SmartFileCategory::ArchiveOrBackup
                    if f.size_bytes >= 25 * 1024 * 1024 && age_days >= 30 =>
                {
                    Some((
                        SmartFileCategory::ArchiveOrBackup,
                        format!("ملف أرشيف أو نسخة احتياطية قديمة لم تُلمس منذ {age_days} يوماً"),
                    ))
                }
                SmartFileCategory::LargeForgotten
                    if f.size_bytes >= 100 * 1024 * 1024 && age_days >= 60 =>
                {
                    Some((
                        SmartFileCategory::LargeForgotten,
                        format!("حجم منطقي كبير؛ تعديل {age_days} يوم؛ راجع"),
                    ))
                }
                _ => None,
            };

            if let Some((cat, reason_ar)) = maybe_reason {
                // Downloads are personal files; never turn their size or age
                // observation into an offered cleanup action.
                let personal_download = f
                    .path
                    .to_string_lossy()
                    .split(['\\', '/'])
                    .any(|part| part.eq_ignore_ascii_case("downloads"));
                let (cat, reason_ar) = if personal_download {
                    (
                        SmartFileCategory::ObservationOnly,
                        "ملف في التنزيلات الشخصية؛ للعرض فقط، مش ترشيح للحذف.".into(),
                    )
                } else {
                    (cat, reason_ar)
                };
                let key = f.path.to_string_lossy().to_ascii_lowercase();
                if !seen_paths.insert(key) {
                    continue;
                }
                findings.push(SmartFinding {
                    id: format!("file:{:x}", fnv1a_64(f.path.to_string_lossy().as_bytes())),
                    path: f.path.clone(),
                    name: f.name.clone(),
                    size_bytes: f.size_bytes,
                    file_count: 1,
                    age_days,
                    category: cat,
                    reason_ar,
                    review_origin: SmartReviewOrigin::IndexedFileMetadata,
                    is_dir: false,
                    selected: false,
                });
            }
        }

        findings.sort_unstable_by_key(|a| std::cmp::Reverse(a.size_bytes));
        findings.truncate(150);
        compact_root_report_rows(&mut root_projection.rows);

        DriveInventoryReport {
            drive_letter: drive_letter.to_ascii_uppercase(),
            total_files,
            total_dirs,
            total_bytes,
            elapsed_ms,
            scan_mode: self.base_scan_mode,
            top_dirs: root_projection.rows,
            top_dirs_tracked_count: root_projection.tracked_count,
            file_candidate_coverage: self.file_candidate_coverage(),
            largest_files,
            smart_findings: findings,
            // None is deferred, not a completed search with zero matches.
            duplicate_groups: Vec::new(),
            duplicate_coverage: None,
        }
    }
}

fn prior(f: &Fixture) -> DriveInventoryReport {
    f.index.prior_smart_report_qa("q", 19, NOW, &f.analyzed)
}

// Fresh benign synthetic analyzed metadata; not a scan, classification
// policy, or proof producer. Mix ties, duplicate visible paths, exact review
// rule IDs, ruleless/AI observations, and metadata-only file rows.
fn dense_fixture(analyzed_count: usize, files: usize, known: bool, ties: bool) -> Fixture {
    assert!(files <= MAX_TRACKED_FILES);
    let mut index = PersistentIndex::new(0, 0, 0);
    let root_path = PathBuf::from(r"Q:\synthetic-smart");
    let mut root = inert_node(5, 5, 0, 100 * 1024 * 1024 * 1024);
    root.full_path = root_path.clone();
    root.name.clear();
    index.nodes.insert(5, root);
    let mut entries: Vec<IndexedFileEntry> = Vec::with_capacity(files);
    for i in 0..files {
        let size = if ties || i.is_multiple_of(111) {
            900 * 1024 * 1024
        } else {
            (111 + hash(i as u64 + 19_973) % 500) * 1024 * 1024
        };
        let name = format!("ملف_{i}.bin");
        let path = if i.is_multiple_of(37) && i > 0 {
            entries[i - 1].path.clone()
        } else if i.is_multiple_of(11) {
            root_path.join("Downloads").join(&name)
        } else {
            root_path.join(&name)
        };
        entries.push(IndexedFileEntry {
            path,
            name,
            size_bytes: size,
            mtime_secs: NOW - 120 * 86_400,
            parent_frn: 5,
            category: SmartFileCategory::LargeForgotten,
        });
    }
    if known {
        index.record_file_candidates(entries);
    } else {
        // Deliberately stale and not admitted under existing coverage.
        index.indexed_files = entries;
        assert!(index.recorded_file_candidates().is_empty());
        assert_eq!(
            index.file_candidate_coverage(),
            FileCandidateCoverage::RequiresFullAnalysis
        );
    }
    let mut analyzed: Vec<AnalyzedItem> = Vec::with_capacity(analyzed_count);
    for i in 0..analyzed_count {
        let h = hash(i as u64 + 83_031);
        let path = if i.is_multiple_of(17) && i > 0 {
            PathBuf::from(analyzed[i - 1].path.to_string_lossy().to_ascii_uppercase())
        } else if i.is_multiple_of(101) {
            fabricated_lossy_path(i)
        } else {
            root_path.join(format!("مجلد_😀_{i}"))
        };
        let size = if ties || i.is_multiple_of(251) {
            900 * 1024 * 1024
        } else {
            (40 + h % 560) * 1024 * 1024
        };
        let ai = (!i.is_multiple_of(3)).then(|| AiSuggestion {
            probs: [0.0; 10],
            top_class: [
                FolderClass::Cache,
                FolderClass::TempLog,
                FolderClass::DeadLeftover,
                FolderClass::InstallerArchive,
                FolderClass::BigBackupVm,
                FolderClass::PersonalData,
            ][i % 6],
            top_confidence: 0.0,
            junk_confidence: 0.0,
            veto_confidence: 0.0,
            abstained: false,
            explanation_ar: "مراجعة تجريبية".into(),
            explanation_en: "synthetic".into(),
        });
        analyzed.push(AnalyzedItem {
            path,
            size_bytes: size,
            file_count: (i % 97) as u32,
            tier: [
                VerdictTier::Review,
                VerdictTier::FoundByAi,
                VerdictTier::Review,
                VerdictTier::Review,
                VerdictTier::ProtectedOrUnknown,
            ][i % 5],
            rule_id: match i % 4 {
                0 => Some("sys_fixture".into()),
                1 => Some("fixture_review".into()),
                2 => Some(String::new()),
                _ => None,
            },
            owner_app: None,
            reason_ar: format!("مراجعة تجريبية رقم {i}"),
            reason_en: "synthetic review".into(),
            ai,
            netref: NetRefVerdict::default(),
            selected: i.is_multiple_of(2),
        });
    }
    Fixture { index, analyzed }
}

fn fabricated_lossy_path(i: usize) -> PathBuf {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        PathBuf::from(std::ffi::OsString::from_wide(&[
            0x51,
            0x3a,
            0x5c,
            0xd800,
            0x41,
            (0x30 + i % 10) as u16,
        ]))
    }
    #[cfg(not(windows))]
    {
        PathBuf::from(format!("fabricated-�-{i}"))
    }
}

fn visit_cases(mut visit: impl FnMut(&'static str, Fixture, Expect)) {
    visit(
        SCENARIOS[2].name,
        fixture(SCENARIOS[2], 0),
        Expect::RequirePack,
    );
    visit(
        SCENARIOS[5].name,
        fixture(SCENARIOS[5], 0),
        Expect::RequirePack,
    );
    visit(SCENARIOS[0].name, fixture(SCENARIOS[0], 0), Expect::Observe);
    visit(
        "fresh-dense-known",
        dense_fixture(28_000, 6000, true, false),
        Expect::RequirePack,
    );
    visit(
        "fresh-dense-unavailable-all-equal",
        dense_fixture(34_000, 4096, false, true),
        Expect::RequirePack,
    );
    visit(
        "fresh-small-mixed",
        dense_fixture(52, 13, true, false),
        Expect::RequireBelow,
    );
    visit(
        "known-zero",
        dense_fixture(0, 0, true, false),
        Expect::RequireBelow,
    );
    let small = Scenario {
        name: "prior-small-47",
        dirs: 47,
        root_fanout: 17,
        files: 13,
        analyzed: 5,
        unavailable: false,
    };
    visit(small.name, fixture(small, 9871), Expect::RequireBelow);
}

fn assert_rows(a: &[SmartFinding], b: &[SmartFinding]) {
    assert_eq!(a, b);
    for (x, y) in a.iter().zip(b) {
        assert_eq!(x.path.as_os_str(), y.path.as_os_str());
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            assert!(x
                .path
                .as_os_str()
                .encode_wide()
                .eq(y.path.as_os_str().encode_wide()));
        }
    }
}

fn assert_report_values(a: &DriveInventoryReport, b: &DriveInventoryReport) {
    assert_eq!(a.drive_letter, b.drive_letter);
    assert_eq!(a.total_files, b.total_files);
    assert_eq!(a.total_dirs, b.total_dirs);
    assert_eq!(a.total_bytes, b.total_bytes);
    assert_eq!(a.elapsed_ms, b.elapsed_ms);
    assert_eq!(a.scan_mode, b.scan_mode);
    assert_eq!(a.top_dirs, b.top_dirs);
    for (x, y) in a.top_dirs.iter().zip(&b.top_dirs) {
        assert_eq!(x.full_path.as_os_str(), y.full_path.as_os_str());
        assert_eq!(
            x.pct_of_drive.map(f32::to_bits),
            y.pct_of_drive.map(f32::to_bits)
        );
    }
    assert_eq!(a.top_dirs_tracked_count, b.top_dirs_tracked_count);
    assert_eq!(a.file_candidate_coverage, b.file_candidate_coverage);
    assert_eq!(a.largest_files, b.largest_files);
    for (x, y) in a.largest_files.iter().zip(&b.largest_files) {
        assert_eq!(x.path.as_os_str(), y.path.as_os_str());
    }
    assert_rows(&a.smart_findings, &b.smart_findings);
    assert_eq!(a.duplicate_groups, b.duplicate_groups);
    assert_eq!(a.duplicate_coverage, b.duplicate_coverage);
    assert!(a.visible_smart_findings().eq(b.visible_smart_findings()));
    assert!(b.smart_findings.iter().all(|f| !f.selected));
    assert!(b.smart_findings.len() <= 150);
    if !b.file_candidates_recorded() {
        assert!(b.smart_findings.iter().all(|f| f.is_dir));
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Owners {
    id: (usize, usize),
    path: (usize, usize, usize),
    name: (usize, usize),
    reason: (usize, usize),
    rule: Option<(usize, usize)>,
}

fn str_owner(s: &String) -> (usize, usize) {
    (s.as_ptr() as usize, s.capacity())
}

fn owners(rows: &[SmartFinding]) -> Vec<Owners> {
    rows.iter()
        .map(|row| {
            let raw = row.path.as_os_str().as_encoded_bytes();
            Owners {
                id: str_owner(&row.id),
                path: (raw.as_ptr() as usize, raw.len(), row.path.capacity()),
                name: str_owner(&row.name),
                reason: str_owner(&row.reason_ar),
                rule: match &row.review_origin {
                    SmartReviewOrigin::RecordedReviewRule { rule_id } => Some(str_owner(rule_id)),
                    _ => None,
                },
            }
        })
        .collect()
}

fn other_capacities(report: &DriveInventoryReport) -> [usize; 3] {
    [
        report.top_dirs.capacity(),
        report.largest_files.capacity(),
        report.duplicate_groups.capacity(),
    ]
}

fn assert_compaction(
    rows: &mut Vec<SmartFinding>,
    expected: PackResult,
) -> (usize, usize, AllocationEvents) {
    let snapshot = rows.clone();
    let before_owners = owners(rows);
    let before = rows.capacity();
    let before_ptr = rows.as_ptr();
    let len = rows.len();
    let unit = std::mem::size_of::<SmartFinding>();
    assert_eq!(
        unused_bytes(rows) >= MIN_UNUSED_BYTES,
        expected != PackResult::BelowFloor
    );
    let fail_size = (expected == PackResult::ReserveRefused).then_some(len * unit);
    let (_, events) = count_allocations(fail_size, || compact_smart_report_rows(rows));
    assert_rows(&snapshot, rows);
    assert_eq!(
        before_owners,
        owners(rows),
        "all nested owners must move, not clone"
    );
    assert_eq!(events.realloc_calls, 0);
    match expected {
        PackResult::BelowFloor => {
            assert_eq!(events, AllocationEvents::default());
            assert_eq!(rows.capacity(), before);
            assert_eq!(rows.as_ptr(), before_ptr);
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
            assert_eq!(rows.as_ptr(), before_ptr);
        }
        PackResult::Packed => {
            // Request actual measured capacity, not an assumption that
            // reserve_exact universally allocates exactly len elements.
            assert!(rows.capacity() >= len && rows.capacity() < before);
            assert_ne!(rows.as_ptr(), before_ptr);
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

#[test]
fn pure_smart_report_product_compaction_exact() {
    let unit = std::mem::size_of::<SmartFinding>();
    let mut packed = 0usize;
    let mut below = 0usize;
    let mut refused = 0usize;
    let mut cases = 0usize;
    let mut origin_mix = [0usize; 4];
    let mut boundary_sample = Vec::new();
    visit_cases(|label, f, expectation| {
        // Compare the actual product entry point with the exact pinned prior
        // report method on the same immutable fixture and exact row order.
        let product = actual(&f);
        let mut report = prior(&f);
        assert_report_values(&report, &product);
        assert_eq!(other_capacities(&report), other_capacities(&product));
        let original_capacity = report.smart_findings.capacity();
        let snapshot = report.clone();
        let other_caps = other_capacities(&report);
        let old_unused = unused_bytes(&report.smart_findings);
        for row in &report.smart_findings {
            match &row.review_origin {
                SmartReviewOrigin::RecordedReviewRule { .. } => origin_mix[0] += 1,
                SmartReviewOrigin::AnalyzedObservation => origin_mix[1] += 1,
                SmartReviewOrigin::IndexedFileMetadata => origin_mix[2] += 1,
                SmartReviewOrigin::Unavailable => origin_mix[3] += 1,
            }
        }
        match expectation {
            Expect::RequirePack => assert!(
                old_unused >= MIN_UNUSED_BYTES,
                "dense slack below floor: {label}"
            ),
            Expect::RequireBelow => assert!(
                old_unused < MIN_UNUSED_BYTES,
                "small control above floor: {label}"
            ),
            Expect::Observe => {}
        }
        if label == "fresh-dense-known" {
            let (before, after, events) =
                assert_compaction(&mut report.smart_findings, PackResult::ReserveRefused);
            assert_report_values(&snapshot, &report);
            assert_eq!(other_caps, other_capacities(&report));
            println!(
                "SMART_PRODUCT_REFUSAL case={label} rows={} cap_before={before} cap_after={after} \
                 failed_bytes={} exact_original=true nested_owners_exact=true",
                report.smart_findings.len(),
                events.failed_bytes
            );
            refused += 1;
        }
        let expected = if old_unused >= MIN_UNUSED_BYTES {
            packed += 1;
            PackResult::Packed
        } else {
            below += 1;
            PackResult::BelowFloor
        };
        // Test the actual private helper itself on the old produced snapshot,
        // including exact nested owner identity and scoped refusal.
        let (before, after, events) = assert_compaction(&mut report.smart_findings, expected);
        assert_eq!(before, original_capacity);
        assert_report_values(&snapshot, &report);
        assert_report_values(&report, &product);
        assert_eq!(product.smart_findings.capacity(), after);
        assert_eq!(other_caps, other_capacities(&report));
        assert_eq!(other_caps, other_capacities(&product));
        if label == "fresh-small-mixed" {
            boundary_sample = report.smart_findings.iter().take(5).cloned().collect();
        }
        cases += 1;
        println!(
            "SMART_PRODUCT_PACK case={label} nodes={} analyzed={} coverage={:?} rows={} \
             cap_before={before} cap_after={after} unit_bytes={unit} \
             unused_before={old_unused} unused_after={} net_backing_bytes={} \
             alloc={} alloc_bytes={} dealloc={} dealloc_bytes={} packed={} \
             actual_prior_exact=true nested_owners_exact=true other_caps_exact=true",
            f.index.nodes.len(),
            f.analyzed.len(),
            report.file_candidate_coverage,
            report.smart_findings.len(),
            unused_bytes(&report.smart_findings),
            (before - after) * unit,
            events.alloc_calls,
            events.alloc_bytes,
            events.dealloc_calls,
            events.dealloc_bytes,
            expected == PackResult::Packed,
        );
    });
    assert_eq!(cases, 8);
    assert_eq!(packed, 5);
    assert_eq!(below, 3);
    assert_eq!(refused, 1);
    assert!(origin_mix[0] > 0 && origin_mix[1] > 0 && origin_mix[2] > 0);
    assert_eq!(origin_mix[3], 0);
    assert_eq!(boundary_sample.len(), 5);

    // Artificial backing sizes only: decision is based on actual measured
    // native capacity, not a claim about actual report traffic.
    let slots = MIN_UNUSED_BYTES.div_ceil(unit);
    let mut boundary = [
        (
            "below-floor",
            Vec::with_capacity(boundary_sample.len() + slots - 1),
            PackResult::BelowFloor,
        ),
        (
            "at-or-above-floor",
            Vec::with_capacity(boundary_sample.len() + slots),
            PackResult::Packed,
        ),
        (
            "zero-row-above-floor",
            Vec::with_capacity(slots + 1),
            PackResult::Packed,
        ),
    ];
    let mut boundaries = 0usize;
    for (label, rows, expected) in &mut boundary {
        if *label != "zero-row-above-floor" {
            rows.extend(boundary_sample.iter().cloned());
        }
        let len = rows.len();
        let old_unused = unused_bytes(rows);
        let (before, after, events) = assert_compaction(rows, *expected);
        println!(
            "SMART_PRODUCT_BOUNDARY case={label} rows={len} cap_before={before} cap_after={after} \
             unused_before={old_unused} net_backing_bytes={} alloc={} dealloc={} \
             packed={} exact=true",
            (before - after) * unit,
            events.alloc_calls,
            events.dealloc_calls,
            *expected == PackResult::Packed,
        );
        boundaries += 1;
    }
    assert_eq!(boundaries, 3);
    println!(
        "SMART_PRODUCT_GATE actual={cases}/8 packed={packed} below={below} refused={refused}/1 \
         boundaries={boundaries}/3 origins={origin_mix:?} exact=true no_timing_or_rss=true"
    );
}
