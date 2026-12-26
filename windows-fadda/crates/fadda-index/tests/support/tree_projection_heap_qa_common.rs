//! Isolated pure inventory report baseline; all paths and metadata constructed in memory.
//! The instrumented shadow is copied from pinned Stage18 smart.rs for attribution
//! only. Actual baseline totals separately call production build_inventory_report.
use fadda_core::{
    AiSuggestion, AnalyzedItem, DirAggregate, DriveInventoryReport, FileCandidateCoverage,
    FolderClass, IndexedFileEntry, NetRefVerdict, SmartFileCategory, SmartFinding,
    SmartReviewOrigin, VerdictTier, TreeChildrenProjection, TreeNodeSummary,
};
use fadda_index::mft::{MftIndexBuilder, ParsedMftRecord};
use fadda_index::smart::{is_system_protected_path_lower, MAX_TRACKED_FILES};
use fadda_index::PersistentIndex;
use std::path::{Path, PathBuf};

pub const NOW: u64 = 1_800_000_000;
pub const PHASES: [&str; 7] = [
    "summary", "root_projection", "top120", "folder_findings", "file_findings",
    "finding_sort_cap", "report_return",
];

#[derive(Clone, Copy, Debug)]
pub enum Shape { Unique, BoundaryTie, TopTie, BelowTies, TopBlockTie, Mixed, FilesAscending, FilesDescending, FilesBoundaryTie }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Lane { FullLegacy, UniqueTop, TieFallback }

#[derive(Clone, Copy)]
pub struct Scenario {
    pub name: &'static str,
    pub dirs: usize,
    pub root_fanout: usize,
    pub files: usize,
    pub analyzed: usize,
    pub unavailable: bool,
    pub shape: Shape,
    pub expected: Option<Lane>,
}
pub const SCENARIOS: [Scenario; 16] = [
    Scenario { name: "empty_cold", dirs: 1, root_fanout: 0, files: 0, analyzed: 0, unavailable: false, shape: Shape::Unique, expected: Some(Lane::FullLegacy) },
    Scenario { name: "single_row", dirs: 2, root_fanout: 1, files: 0, analyzed: 0, unavailable: false, shape: Shape::Unique, expected: Some(Lane::FullLegacy) },
    Scenario { name: "cap73", dirs: 74, root_fanout: 73, files: 0, analyzed: 19, unavailable: false, shape: Shape::Unique, expected: Some(Lane::FullLegacy) },
    Scenario { name: "cap150_fresh", dirs: 151, root_fanout: 150, files: 0, analyzed: 31, unavailable: false, shape: Shape::Unique, expected: Some(Lane::FullLegacy) },
    Scenario { name: "cap151_fresh", dirs: 152, root_fanout: 151, files: 0, analyzed: 31, unavailable: false, shape: Shape::Unique, expected: Some(Lane::UniqueTop) },
    Scenario { name: "boundary151_fresh", dirs: 152, root_fanout: 151, files: 0, analyzed: 31, unavailable: false, shape: Shape::BoundaryTie, expected: Some(Lane::TieFallback) },
    Scenario { name: "top299", dirs: 300, root_fanout: 299, files: 0, analyzed: 39, unavailable: false, shape: Shape::TopTie, expected: Some(Lane::TieFallback) },
    Scenario { name: "wide_unique_g", dirs: 91_003, root_fanout: 91_002, files: 6000, analyzed: 1730, unavailable: false, shape: Shape::Unique, expected: Some(Lane::UniqueTop) },
    Scenario { name: "wide_below_ties_h", dirs: 167_017, root_fanout: 167_016, files: 6000, analyzed: 2750, unavailable: false, shape: Shape::BelowTies, expected: Some(Lane::UniqueTop) },
    Scenario { name: "wide_equal_i", dirs: 61_019, root_fanout: 61_018, files: 6000, analyzed: 1710, unavailable: false, shape: Shape::TopBlockTie, expected: Some(Lane::TieFallback) },
    Scenario { name: "wide_mixed_j", dirs: 44_029, root_fanout: 29_000, files: 6000, analyzed: 2080, unavailable: false, shape: Shape::Mixed, expected: None },
    Scenario { name: "skewed_mixed_k", dirs: 103_003, root_fanout: 831, files: 6000, analyzed: 1870, unavailable: false, shape: Shape::Mixed, expected: None },
    Scenario { name: "unknown_skew_l", dirs: 57_031, root_fanout: 733, files: 0, analyzed: 710, unavailable: true, shape: Shape::Mixed, expected: None },
    Scenario { name: "file_ascending", dirs: 1, root_fanout: 0, files: 6000, analyzed: 0, unavailable: false, shape: Shape::FilesAscending, expected: Some(Lane::UniqueTop) },
    Scenario { name: "file_descending", dirs: 1, root_fanout: 0, files: 6000, analyzed: 0, unavailable: false, shape: Shape::FilesDescending, expected: Some(Lane::UniqueTop) },
    Scenario { name: "file_cutoff_tie", dirs: 1, root_fanout: 0, files: 6000, analyzed: 0, unavailable: false, shape: Shape::FilesBoundaryTie, expected: Some(Lane::TieFallback) },
];

fn hash(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}
fn frn(ordinal: usize) -> u64 { if ordinal == 0 { 5 } else { 1000 + ordinal as u64 } }

// Builder setup uses typed, fabricated metadata only. Never reads a record,
// opens a path, enumerates a directory, calls the scanner, or samples a volume.
// The sole purpose is to establish valid private RecordedBounded coverage via
// the public pure builder; the benchmark never times builder or aggregation.
fn record(index: u64, dir: bool) -> ParsedMftRecord {
    ParsedMftRecord {
        record_index: index, frn: index, parent_frn: 5,
        is_dir: dir, is_reparse_or_offline: false, is_junction_or_symlink: false,
        is_cloud_placeholder: false, is_wof_file: false,
        name: if dir { String::new() } else { format!("fixture_{index}.bin") },
        size_bytes: if dir { 0 } else { 2 * 1024 * 1024 },
        allocated_bytes: if dir { 0 } else { 2 * 1024 * 1024 },
        has_explicit_data: !dir, ads_stream_count: 0, ads_bytes: 0,
        dir_index_alloc_bytes: 0, extra_hardlinks: 0, mtime_secs: NOW,
    }
}

pub struct Fixture {
    pub index: PersistentIndex,
    pub analyzed: Vec<AnalyzedItem>,
}

pub fn fixture(s: Scenario) -> Fixture {
    assert!(s.files <= MAX_TRACKED_FILES);
    let root = PathBuf::from(r"Q:\synthetic");
    let mut builder = MftIndexBuilder::with_capacity_hint(&root, s.files + 1);
    builder.ingest(record(5, true));
    for i in 0..s.files {
        builder.ingest(record(16 + i as u64, false));
    }
    let mut index = builder.finish(0, 0, 0);
    assert_eq!(index.recorded_file_candidates().len(), s.files);
    assert_eq!(index.file_candidate_coverage(), FileCandidateCoverage::RecordedBounded { retained: s.files });
    index.nodes.clear();
    index.nodes.reserve(s.dirs);
    for ordinal in 0..s.dirs {
        let id = frn(ordinal);
        let parent = if ordinal <= s.root_fanout { 0 } else { 1 + (hash(ordinal as u64 + 51) as usize % (ordinal - 1)) };
        let m = hash(ordinal as u64 + 107);
        let name = if ordinal == 0 { String::new() } else if ordinal % 9 == 0 {
            format!("مجلد_😀_{ordinal}")
        } else { format!("folder_{ordinal}") };
        let path = if ordinal == 0 { root.clone() } else { index.nodes[&frn(parent)].full_path.join(&name) };
        let own_bytes = match s.shape {
            Shape::Unique => ordinal as u64 * (1024 * 1024 + 1),
            Shape::BoundaryTie => 1_000_000_000 - ordinal.min(150) as u64 * 1000,
            Shape::TopTie => 1_000_000_000 - ordinal.max(2) as u64 * 1000,
            Shape::BelowTies => if ordinal > s.dirs - 201 { ordinal as u64 * (1024 * 1024 + 1) } else { (ordinal as u64 % 5 + 1) * 1024 * 1024 },
            Shape::TopBlockTie => if ordinal > 0 && ordinal <= 300 { 2 * 1024_u64.pow(4) } else { (m % 1024 + 1) * 1024 * 1024 },
            Shape::FilesAscending | Shape::FilesDescending | Shape::FilesBoundaryTie => 0,
            Shape::Mixed => if ordinal % 17 == 0 { 0 } else if ordinal % 11 == 0 { 7 * 1024 * 1024 } else { (m % 1024 + 1) * 1024 * 1024 },
        };
        let own_files = (m % 89) as u32;
        index.nodes.insert(id, DirAggregate {
            frn: id, parent_frn: frn(parent), name, full_path: path,
            own_bytes, own_files, subtree_bytes: own_bytes, subtree_files: own_files,
            newest_mtime_secs: NOW - m % 3600,
            oldest_mtime_secs: NOW - m % 3_600_000,
            ext_hist: [0; 16], has_cache_tag: false, has_executables: false,
            dirty: false, cached_ai: None,
        });
    }
    let mut entries: Vec<IndexedFileEntry> = Vec::with_capacity(s.files);
    for i in 0..s.files {
        let h = hash(i as u64 + 8080);
        let mut parent = if s.dirs == 1 || i % 5 == 0 { 5 } else { frn(1 + (h as usize % (s.dirs - 1))) };
        if matches!(s.shape, Shape::TopBlockTie) && parent > 1000 && parent <= 1300 { parent = 5; }
        let ext = ["msi", "zip", "dmp", "bin"][i % 4];
        let name = format!("ملف_{i}.{ext}");
        let mut path = index.nodes[&parent].full_path.join(&name);
        if i % 19 == 0 { path = path.with_file_name(format!("مجلد/Downloads/{name}")); }
        if i % 31 == 0 { path = PathBuf::from(format!(r"Q:\Windows\System32\{name}")); }
        if i % 23 == 0 && i > 0 {
            path = PathBuf::from(entries[i-1].path.to_string_lossy().to_ascii_uppercase());
        }
        let size = match s.shape {
            Shape::FilesAscending => (i as u64 + 1) * (1024 * 1024 + 1),
            Shape::FilesDescending => (s.files - i) as u64 * (1024 * 1024 + 1),
            Shape::FilesBoundaryTie => (s.files - if i == 150 { 149 } else { i }) as u64 * (1024 * 1024 + 1),
            _ => if i % 7 == 0 { 120 * 1024 * 1024 } else { (h % 400 + 1) * 1024 * 1024 },
        };
        let category = [
            SmartFileCategory::OldInstaller, SmartFileCategory::ArchiveOrBackup,
            SmartFileCategory::LogOrDump, SmartFileCategory::LargeForgotten,
        ][i % 4];
        entries.push(IndexedFileEntry {
            path, name, size_bytes: size, mtime_secs: NOW - (h % 100) * 86_400,
            parent_frn: parent, category,
        });
        let node = index.nodes.get_mut(&parent).unwrap();
        node.own_bytes = node.own_bytes.saturating_add(size);
        node.own_files = node.own_files.saturating_add(1);
    }
    index.indexed_files = entries;
    if s.unavailable { index.invalidate_file_candidates(); }
    assert_eq!(index.recorded_file_candidates().len(), s.files);
    assert_eq!(index.nodes.len(), s.dirs);
    index.recompute_subtrees();

    let mut analyzed: Vec<AnalyzedItem> = Vec::with_capacity(s.analyzed);
    for i in 0..s.analyzed {
        let h = hash(i as u64 + 7051);
        let node = &index.nodes[&frn(1 + h as usize % (s.dirs - 1))];
        let path = if i % 13 == 0 && i > 0 { analyzed[i-1].path.clone() } else { node.full_path.clone() };
        let ai = (i % 3 != 0).then(|| AiSuggestion {
            probs: [0.0; 10],
            top_class: [FolderClass::Cache, FolderClass::TempLog, FolderClass::DeadLeftover,
                FolderClass::InstallerArchive, FolderClass::BigBackupVm, FolderClass::PersonalData][i % 6],
            top_confidence: 0.0, junk_confidence: 0.0, veto_confidence: 0.0,
            abstained: false, explanation_ar: "اختبار".into(), explanation_en: "fixture".into(),
        });
        analyzed.push(AnalyzedItem {
            path, size_bytes: if i % 17 == 0 { 1 } else { node.subtree_bytes },
            file_count: node.subtree_files,
            tier: [VerdictTier::Review, VerdictTier::FoundByAi, VerdictTier::Review, VerdictTier::ProtectedOrUnknown, VerdictTier::Safe][i % 5],
            rule_id: match i % 4 { 0 => Some("sys_fixture".into()), 1 => Some("fixture_review".into()), 2 => Some(String::new()), _ => None },
            owner_app: None, reason_ar: "مراجعة تجريبية".into(), reason_en: "synthetic review".into(),
            ai, netref: NetRefVerdict::default(), selected: i % 2 == 0,
        });
    }
    Fixture { index, analyzed }
}

pub fn actual(f: &Fixture) -> DriveInventoryReport {
    f.index.build_inventory_report("q", 19, NOW, &f.analyzed)
}

pub fn report_with(f: &Fixture, candidate: bool) -> DriveInventoryReport {
    shadow_report(&f.index, "q", 19, NOW, &f.analyzed, |_| {}, candidate)
}

pub fn assert_report(a: &DriveInventoryReport, b: &DriveInventoryReport) {
    assert_eq!(a.drive_letter, b.drive_letter);
    assert_eq!((a.total_files, a.total_dirs, a.total_bytes, a.elapsed_ms, a.scan_mode), (b.total_files, b.total_dirs, b.total_bytes, b.elapsed_ms, b.scan_mode));
    assert_eq!(a.top_dirs, b.top_dirs);
    for (x, y) in a.top_dirs.iter().zip(&b.top_dirs) {
        assert_eq!(x.pct_of_drive.map(f32::to_bits), y.pct_of_drive.map(f32::to_bits));
    }
    assert_eq!(a.top_dirs_tracked_count, b.top_dirs_tracked_count);
    assert_eq!(a.file_candidate_coverage, b.file_candidate_coverage);
    assert_eq!(a.largest_files, b.largest_files);
    assert_eq!(a.smart_findings, b.smart_findings);
    assert_eq!(a.duplicate_groups, b.duplicate_groups);
    assert_eq!(a.duplicate_coverage, b.duplicate_coverage);
    assert!(a.smart_findings.iter().all(|x| !x.selected));
    assert!(a.top_dirs.len() <= 150 && a.largest_files.len() <= 120 && a.smart_findings.len() <= 150);
    assert_eq!(a.duplicate_coverage, None);
    assert!(a.duplicate_groups.is_empty());
}

pub fn shadow_report(
        index: &PersistentIndex,
        drive_letter: &str,
        elapsed_ms: u64,
        now_secs: u64,
        analyzed_items: &[AnalyzedItem],
        mut checkpoint: impl FnMut(usize),
        use_candidate: bool,
    ) -> DriveInventoryReport {
        let root_frn = index.root_frn();
        let total_files: u64 = index.nodes.values().map(|n| n.own_files as u64).sum();
        let total_dirs = index.nodes.len() as u64;
        let total_bytes = root_frn
            .and_then(|r| index.nodes.get(&r))
            .map(|n| n.subtree_bytes)
            .unwrap_or_else(|| index.nodes.values().map(|n| n.own_bytes).sum());

        checkpoint(0);
        let root_projection = root_frn
            .map(|r| if use_candidate {
                candidate_projection(index, r, total_bytes).0
            } else {
                index.tree_children_projection(r, total_bytes)
            })
            .unwrap_or_default();

        checkpoint(1);
        // Largest non-system files across the entire drive
        let largest_files = largest_non_system_files(index.recorded_file_candidates());

        checkpoint(2);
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

        checkpoint(3);
        // 2. Smart single-file useless analysis (old installers, archives/backups, dumps/logs, large forgotten)
        for f in index.recorded_file_candidates() {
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
                        format!("ملف ضخم لم يُعدّل منذ {age_days} يوماً — راجعه لتوفير مساحة كبيرة"),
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

        checkpoint(4);
        findings.sort_unstable_by_key(|a| std::cmp::Reverse(a.size_bytes));
        findings.truncate(150);

        checkpoint(5);
        let report = DriveInventoryReport {
            drive_letter: drive_letter.to_ascii_uppercase(),
            total_files,
            total_dirs,
            total_bytes,
            elapsed_ms,
            scan_mode: index.base_scan_mode,
            top_dirs: root_projection.rows,
            top_dirs_tracked_count: root_projection.tracked_count,
            file_candidate_coverage: index.file_candidate_coverage(),
            largest_files,
            smart_findings: findings,
            // None is deferred, not a completed search with zero matches.
            duplicate_groups: Vec::new(),
            duplicate_coverage: None,
        };
        checkpoint(6);
        report
    }

fn largest_non_system_files(rows: &[IndexedFileEntry]) -> Vec<IndexedFileEntry> {
    const LIMIT: usize = 120;
    let eligible = |f: &&IndexedFileEntry| {
        let pl = f.path.to_string_lossy().to_ascii_lowercase();
        !is_system_protected_path_lower(&pl)
    };
    let mut largest_files: Vec<IndexedFileEntry> = if rows.len() <= LIMIT {
        rows.iter().filter(eligible).cloned().collect()
    } else {
        let original: Vec<&IndexedFileEntry> = rows.iter().filter(eligible).collect();
        if original.len() > LIMIT {
            let mut work = original.clone();
            let (_, excluded, _) =
                work.select_nth_unstable_by_key(LIMIT, |f| std::cmp::Reverse(f.size_bytes));
            let excluded_size = excluded.size_bytes;
            work.truncate(LIMIT);
            work.sort_unstable_by_key(|f| std::cmp::Reverse(f.size_bytes));

            // Sorting references cannot reproduce unspecified equal-key order.
            // Keep the exact old owned sort on original order for ANY such tie.
            if work.windows(2).all(|w| w[0].size_bytes > w[1].size_bytes)
                && work
                    .last()
                    .is_some_and(|last| last.size_bytes > excluded_size)
            {
                return work.iter().copied().cloned().collect();
            }
        }
        original.iter().copied().cloned().collect()
    };
    largest_files.sort_unstable_by_key(|a| std::cmp::Reverse(a.size_bytes));
    largest_files.truncate(LIMIT);
    largest_files
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}



#[derive(Clone, Copy)]
enum RowRef<'a> {
    Directory(&'a DirAggregate),
    File(&'a IndexedFileEntry),
}
impl RowRef<'_> {
    fn size(self) -> u64 {
        match self { Self::Directory(n) => n.subtree_bytes, Self::File(f) => f.size_bytes }
    }
}
fn share(row_bytes: u64, total: Option<u64>) -> Option<f32> {
    let total = total?;
    if total == 0 || row_bytes > total { return None; }
    Some((100.0 * (row_bytes as f64 / total as f64)) as f32)
}
fn materialize(row: RowRef<'_>, parent_frn: u64, total: Option<u64>) -> TreeNodeSummary {
    match row {
        RowRef::Directory(n) => TreeNodeSummary {
            frn: n.frn, parent_frn: n.parent_frn,
            name: if n.name.is_empty() { n.full_path.to_string_lossy().into_owned() } else { n.name.clone() },
            full_path: n.full_path.clone(), size_bytes: n.subtree_bytes,
            pct_of_drive: share(n.subtree_bytes, total), file_count: n.subtree_files,
            is_dir: true, mtime_secs: n.newest_mtime_secs,
        },
        RowRef::File(f) => TreeNodeSummary {
            frn: 0, parent_frn, name: f.name.clone(), full_path: f.path.clone(),
            size_bytes: f.size_bytes, pct_of_drive: share(f.size_bytes, total),
            file_count: 1, is_dir: false, mtime_secs: f.mtime_secs,
        },
    }
}

// Fixed-capacity min heap. Called only with all slots Some. Ties can use
// arbitrary identities here because the final admission requires unique
// selected sizes and strict cutoff; otherwise exact legacy is called.
fn sift_down(heap: &mut [Option<RowRef<'_>>], mut root: usize) {
    loop {
        let left = root * 2 + 1;
        if left >= heap.len() { break; }
        let right = left + 1;
        let child = if right < heap.len() && heap[right].unwrap().size() < heap[left].unwrap().size() {
            right
        } else {
            left
        };
        if heap[root].unwrap().size() <= heap[child].unwrap().size() { break; }
        heap.swap(root, child);
        root = child;
    }
}
fn retain<'a>(heap: &mut [Option<RowRef<'a>>; 151], count: &mut usize, row: RowRef<'a>) {
    *count += 1;
    if *count <= heap.len() {
        heap[*count - 1] = Some(row);
        if *count == heap.len() {
            for pos in (0..heap.len()/2).rev() { sift_down(heap, pos); }
        }
    } else if row.size() > heap[0].unwrap().size() {
        heap[0] = Some(row);
        sift_down(heap, 0);
    }
}

/// Stack-bounded hypothesis. No heap allocation for ranking scratch state.
/// On a selected/cutoff tie rerun the actual legacy projection, including
/// its exact original traversal and owned unstable sort. This rereads only
/// synthetic/in-memory metadata; its full cost is included in measurement.
pub fn candidate_projection(index: &PersistentIndex, parent_frn: u64, total_drive_bytes: u64) -> (TreeChildrenProjection, Lane) {
    const LIMIT: usize = 150;
    let total = (total_drive_bytes != 0).then_some(total_drive_bytes);
    let mut heap = [None; 151];
    let mut count = 0;
    for n in index.nodes.values() {
        if n.parent_frn == parent_frn && n.frn != parent_frn && n.subtree_bytes > 0 {
            retain(&mut heap, &mut count, RowRef::Directory(n));
        }
    }
    for f in index.recorded_file_candidates() {
        if f.parent_frn == parent_frn && f.size_bytes > 0 {
            retain(&mut heap, &mut count, RowRef::File(f));
        }
    }
    let tracked_count = index.file_candidate_coverage().retained_count().map(|_| count);
    let mut rows = Vec::new();
    if count <= LIMIT {
        // Slots still contain exact legacy traversal order; same owned sort.
        for r in &heap[..count] {
            rows.push(materialize(r.unwrap(), parent_frn, total));
        }
        rows.sort_unstable_by_key(|a| std::cmp::Reverse(a.size_bytes));
        return (TreeChildrenProjection { rows, tracked_count }, Lane::FullLegacy);
    }
    heap.sort_unstable_by_key(|r| std::cmp::Reverse(r.unwrap().size()));
    if heap[..LIMIT].windows(2).all(|w| w[0].unwrap().size() > w[1].unwrap().size())
        && heap[LIMIT-1].unwrap().size() > heap[LIMIT].unwrap().size() {
        for r in &heap[..LIMIT] {
            rows.push(materialize(r.unwrap(), parent_frn, total));
        }
        return (TreeChildrenProjection { rows, tracked_count }, Lane::UniqueTop);
    }
    // Calls existing method without changing input or ordering.
    (index.tree_children_projection(parent_frn, total_drive_bytes), Lane::TieFallback)
}

pub fn assert_projection(a: &TreeChildrenProjection, b: &TreeChildrenProjection) {
    assert_eq!(a, b);
    for (x, y) in a.rows.iter().zip(&b.rows) {
        assert_eq!(x.pct_of_drive.map(f32::to_bits), y.pct_of_drive.map(f32::to_bits));
    }
}
