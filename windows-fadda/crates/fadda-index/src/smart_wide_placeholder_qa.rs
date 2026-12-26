//! QA-only same-element-type placeholder sorting witness, never a product projection.
//! All candidate rows are inert synthetic metadata. No acquisition, files,
//! worker, proof, token, actions, or release.
use super::*;
use fadda_core::{AiSuggestion, DirAggregate, FileCandidateCoverage, NetRefVerdict};

#[cfg(wide_placeholder_alloc_qa)]
#[path = "smart_wide_placeholder_alloc_qa.rs"]
mod allocation;
#[cfg(not(wide_placeholder_alloc_qa))]
#[path = "smart_wide_placeholder_timing_qa.rs"]
mod timing;

const LIMIT: usize = 150;

trait MaterializeAudit {
    fn row(&mut self, make: impl FnOnce() -> TreeNodeSummary) -> TreeNodeSummary;
}

struct NoAudit;

impl MaterializeAudit for NoAudit {
    #[inline]
    fn row(&mut self, make: impl FnOnce() -> TreeNodeSummary) -> TreeNodeSummary {
        make()
    }
}

fn dir_row(n: &DirAggregate, indexed_total_bytes: Option<u64>) -> TreeNodeSummary {
    TreeNodeSummary {
        frn: n.frn,
        parent_frn: n.parent_frn,
        name: if n.name.is_empty() {
            n.full_path.to_string_lossy().into_owned()
        } else {
            n.name.clone()
        },
        full_path: n.full_path.clone(),
        size_bytes: n.subtree_bytes,
        pct_of_drive: indexed_share_pct(n.subtree_bytes, indexed_total_bytes),
        file_count: n.subtree_files,
        is_dir: true,
        mtime_secs: n.newest_mtime_secs,
    }
}

fn file_row(
    f: &IndexedFileEntry,
    parent_frn: u64,
    indexed_total_bytes: Option<u64>,
) -> TreeNodeSummary {
    TreeNodeSummary {
        frn: 0,
        parent_frn,
        name: f.name.clone(),
        full_path: f.path.clone(),
        size_bytes: f.size_bytes,
        pct_of_drive: indexed_share_pct(f.size_bytes, indexed_total_bytes),
        file_count: 1,
        is_dir: false,
        mtime_secs: f.mtime_secs,
    }
}

// Exact original projection construction, only for the allocation attribution
// witness. The public untouched projection is independently compared directly.
fn legacy_model(
    index: &PersistentIndex,
    parent_frn: u64,
    total_drive_bytes: u64,
    audit: &mut impl MaterializeAudit,
) -> TreeChildrenProjection {
    let indexed_total_bytes = (total_drive_bytes != 0).then_some(total_drive_bytes);
    let mut out: Vec<TreeNodeSummary> = Vec::new();
    for n in index.nodes.values() {
        if n.parent_frn == parent_frn && n.frn != parent_frn && n.subtree_bytes > 0 {
            out.push(audit.row(|| dir_row(n, indexed_total_bytes)));
        }
    }
    for f in index.recorded_file_candidates() {
        if f.parent_frn == parent_frn && f.size_bytes > 0 {
            out.push(audit.row(|| file_row(f, parent_frn, indexed_total_bytes)));
        }
    }
    let tracked_count = index
        .file_candidate_coverage()
        .retained_count()
        .map(|_| out.len());
    out.sort_unstable_by_key(|a| std::cmp::Reverse(a.size_bytes));
    out.truncate(LIMIT);
    TreeChildrenProjection {
        rows: out,
        tracked_count,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    None,
    MissingDir,
    MissingFile,
    WrongSize,
    WrongStoredFrn,
}

// Private shell row built with exactly the old sort's element type and key.
// frn is a locator, not an exposed FRN. parent_frn retains the original
// stored directory FRN as a local validation field; neither is published.
fn shell(locator: u64, stored: u64, size: u64, is_dir: bool) -> TreeNodeSummary {
    TreeNodeSummary {
        frn: locator,
        parent_frn: stored,
        name: String::new(),
        full_path: PathBuf::new(),
        size_bytes: size,
        pct_of_drive: None,
        file_count: 0,
        is_dir,
        mtime_secs: 0,
    }
}

#[derive(Debug)]
struct ProjectionResult {
    projection: TreeChildrenProjection,
    materialized: usize,
    used_shells: bool,
    fell_back: bool,
}

fn try_shell_projection(
    index: &PersistentIndex,
    parent_frn: u64,
    total_drive_bytes: u64,
    fault: Fault,
    audit: &mut impl MaterializeAudit,
) -> Option<ProjectionResult> {
    let indexed_total_bytes = (total_drive_bytes != 0).then_some(total_drive_bytes);
    let mut out: Vec<TreeNodeSummary> = Vec::new();
    // std::HashMap::values() is the same iter() with the key discarded on the
    // pinned Rust toolchain. The map is borrowed immutably for the entire operation.
    for (&key, n) in &index.nodes {
        if n.parent_frn == parent_frn && n.frn != parent_frn && n.subtree_bytes > 0 {
            out.push(shell(key, n.frn, n.subtree_bytes, true));
        }
    }
    let files = index.recorded_file_candidates();
    for (i, f) in files.iter().enumerate() {
        if f.parent_frn == parent_frn && f.size_bytes > 0 {
            let locator = u64::try_from(i).ok()?;
            out.push(shell(locator, 0, f.size_bytes, false));
        }
    }
    let tracked_count = index
        .file_candidate_coverage()
        .retained_count()
        .map(|_| out.len());

    // Same type, same ordered key sequence, same whole-sort, same truncation.
    // No alternate top-K algorithm or tie-breaking policy.
    out.sort_unstable_by_key(|a| std::cmp::Reverse(a.size_bytes));
    out.truncate(LIMIT);

    // QA-only fault injection after selection, at the last matching survivor
    // where possible. No production source uses or interprets these locators.
    match fault {
        Fault::None => {}
        Fault::MissingDir => {
            out.iter_mut().rev().find(|r| r.is_dir)?.frn = u64::MAX;
        }
        Fault::MissingFile => {
            out.iter_mut().rev().find(|r| !r.is_dir)?.frn = u64::MAX;
        }
        Fault::WrongSize => {
            out.last_mut()?.size_bytes = 0;
        }
        Fault::WrongStoredFrn => {
            out.iter_mut().rev().find(|r| r.is_dir)?.parent_frn ^= 1;
        }
    }

    // No row can escape until the entire reconstruction succeeded. On any
    // invalid locator or consistency failure discard all shells/constructed
    // rows and invoke untouched legacy. No raw pointers, no real paths.
    for row in &mut out {
        let full = if row.is_dir {
            let n = index.nodes.get(&row.frn)?;
            if n.frn != row.parent_frn
                || n.parent_frn != parent_frn
                || n.frn == parent_frn
                || n.subtree_bytes == 0
                || n.subtree_bytes != row.size_bytes
            {
                return None;
            }
            audit.row(|| dir_row(n, indexed_total_bytes))
        } else {
            let i = usize::try_from(row.frn).ok()?;
            let f = files.get(i)?;
            if f.parent_frn != parent_frn || f.size_bytes == 0 || f.size_bytes != row.size_bytes {
                return None;
            }
            audit.row(|| file_row(f, parent_frn, indexed_total_bytes))
        };
        *row = full;
    }
    let materialized = out.len();
    Some(ProjectionResult {
        projection: TreeChildrenProjection {
            rows: out,
            tracked_count,
        },
        materialized,
        used_shells: true,
        fell_back: false,
    })
}

fn candidate_projection(
    index: &PersistentIndex,
    parent_frn: u64,
    total_drive_bytes: u64,
    force_shells: bool,
    fault: Fault,
    audit: &mut impl MaterializeAudit,
) -> ProjectionResult {
    let upper_bound = index
        .nodes
        .len()
        .saturating_add(index.recorded_file_candidates().len());
    if !force_shells && upper_bound <= LIMIT {
        assert_eq!(fault, Fault::None);
        return ProjectionResult {
            projection: index.tree_children_projection(parent_frn, total_drive_bytes),
            materialized: 0, // Direct legacy path, not shell reconstruction.
            used_shells: false,
            fell_back: false,
        };
    }
    try_shell_projection(index, parent_frn, total_drive_bytes, fault, audit).unwrap_or_else(|| {
        ProjectionResult {
            projection: index.tree_children_projection(parent_frn, total_drive_bytes),
            materialized: 0,
            used_shells: false,
            fell_back: true,
        }
    })
}

fn assert_projection(a: &TreeChildrenProjection, b: &TreeChildrenProjection) {
    assert_eq!(a.tracked_count, b.tracked_count);
    assert_eq!(a.rows, b.rows);
    assert_eq!(a.rows.capacity(), b.rows.capacity());
    assert!(a.rows.len() <= LIMIT);
    for (x, y) in a.rows.iter().zip(&b.rows) {
        assert_eq!(
            x.pct_of_drive.map(f32::to_bits),
            y.pct_of_drive.map(f32::to_bits)
        );
        assert_eq!(x.full_path.as_os_str(), y.full_path.as_os_str());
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

fn root_args(index: &PersistentIndex) -> Option<(u64, u64)> {
    let root = index.root_frn();
    let total = root
        .and_then(|r| index.nodes.get(&r))
        .map(|n| n.subtree_bytes)
        .unwrap_or_else(|| index.nodes.values().map(|n| n.own_bytes).sum());
    root.map(|r| (r, total))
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

// Independent mixed and wide tie cohorts, with known/unknown coverage and
// distinct stored FRN versus map key. All paths are fabricated inert strings.
fn wide_tie_fixture(
    dirs: usize,
    fanout: usize,
    files: usize,
    known: bool,
    all_equal: bool,
    malformed: bool,
    seed: u64,
) -> Fixture {
    assert!(dirs > 0 && fanout < dirs && files <= MAX_TRACKED_FILES);
    let mut index = PersistentIndex::new(0, 0, 0);
    index.nodes.reserve(dirs);
    let root_path = PathBuf::from(r"Q:\synthetic-wide");
    let mut root_bytes = 0u64;
    for i in 1..dirs {
        let key = 1000 + i as u64;
        let h = hash((i as u64).wrapping_add(seed));
        let size = if all_equal {
            7 * 1024 * 1024
        } else if i.is_multiple_of(19) {
            0
        } else {
            7 * 1024 * 1024 + (h % 5) * 1024
        };
        let stored = if malformed && i.is_multiple_of(13) {
            if i.is_multiple_of(26) {
                5
            } else {
                777
            }
        } else {
            key
        };
        let parent = if i <= fanout {
            5
        } else if malformed && i.is_multiple_of(59) {
            9_999_991
        } else {
            1001
        };
        let mut node = inert_node(stored, parent, i, size);
        node.name = if i.is_multiple_of(17) {
            String::new()
        } else if i.is_multiple_of(7) {
            format!("مجلد_😀_{i}")
        } else {
            format!("wide_{i}")
        };
        node.full_path = root_path.join(format!("مسار_{i}_{}", h % 839));
        if malformed && i.is_multiple_of(31) {
            node.name.clear();
            node.full_path = fabricated_lossy_path(i);
        }
        node.newest_mtime_secs = NOW - (h % 3600);
        root_bytes = root_bytes.saturating_add(size.max(node.own_bytes));
        index.nodes.insert(key, node);
    }
    let mut entries: Vec<IndexedFileEntry> = Vec::with_capacity(files);
    for i in 0..files {
        let size = if all_equal {
            7 * 1024 * 1024
        } else if i.is_multiple_of(11) {
            0
        } else {
            7 * 1024 * 1024 + (hash(i as u64 + seed) % 5) * 1024
        };
        let name = format!("ملف_{i}.bin");
        let path = if malformed && i.is_multiple_of(7) && i > 0 {
            // A visible duplicate path but a distinct mtime/row identity.
            entries[i - 1].path.clone()
        } else {
            root_path.join(&name)
        };
        entries.push(IndexedFileEntry {
            path,
            name,
            size_bytes: size,
            mtime_secs: NOW - i as u64,
            parent_frn: if i.is_multiple_of(3) { 1001 } else { 5 },
            category: SmartFileCategory::LargeForgotten,
        });
        root_bytes = root_bytes.saturating_add(size);
    }
    let mut root = inert_node(5, 5, 0, root_bytes.max(1));
    root.full_path = root_path;
    root.name.clear();
    index.nodes.insert(5, root);
    if known {
        index.record_file_candidates(entries);
    } else {
        // Fabricated stale entries are deliberately not admitted by existing
        // coverage. The current projection must ignore all such entries.
        index.indexed_files = entries;
        assert_eq!(
            index.file_candidate_coverage(),
            FileCandidateCoverage::RequiresFullAnalysis
        );
        assert!(index.recorded_file_candidates().is_empty());
    }
    assert_eq!(index.root_frn(), Some(5));
    Fixture {
        index,
        analyzed: Vec::new(),
    }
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

// The original six phase shapes are retained exactly. One prior 120k-wide
// and one prior normal 47-node control are retained, with six fresh cohorts.
fn visit_fixtures(mut visit: impl FnMut(&'static str, Fixture, bool)) {
    for scenario in SCENARIOS {
        let gain = scenario.root_fanout + 1 == scenario.dirs;
        visit(scenario.name, fixture(scenario, 0), gain);
    }
    let prior_wide = Scenario {
        name: "prior-120k-wide-known",
        dirs: 120_000,
        root_fanout: 119_999,
        files: 6000,
        analyzed: 4000,
        unavailable: false,
    };
    visit(prior_wide.name, fixture(prior_wide, 831_127), true);

    visit(
        "fresh-240k-wide-known-ties",
        wide_tie_fixture(240_000, 239_999, 6000, true, false, false, 37_019),
        true,
    );
    visit(
        "fresh-850k-wide-unavailable-ties",
        wide_tie_fixture(850_000, 849_999, 4096, false, false, false, 97_019),
        true,
    );
    visit(
        "fresh-120k-wide-all-equal",
        wide_tie_fixture(120_000, 119_999, 4096, true, true, false, 31_127),
        true,
    );
    visit(
        "fresh-180k-mixed-malformed-duplicates",
        wide_tie_fixture(180_000, 650, 819, true, false, true, 71_117),
        false,
    );
    let small = Scenario {
        name: "prior-small-47",
        dirs: 47,
        root_fanout: 17,
        files: 13,
        analyzed: 5,
        unavailable: false,
    };
    visit(small.name, fixture(small, 9871), false);
    let narrow = Scenario {
        name: "fresh-120k-narrow",
        dirs: 120_000,
        root_fanout: 9,
        files: 40,
        analyzed: 0,
        unavailable: false,
    };
    visit(narrow.name, fixture(narrow, 89_129), false);
    visit(
        "empty-no-root",
        Fixture {
            index: PersistentIndex::new(0, 0, 0),
            analyzed: Vec::new(),
        },
        false,
    );
}

// Exact sort-boundary identity cases, independent of timing fixtures.
// All nodes with the same size are distinguishable by name/raw path/mtime,
// even when conventional stored FRN values collide or are malformed.
fn boundary_fixture(children: usize, shape: usize, known: bool) -> PersistentIndex {
    let mut index = PersistentIndex::new(0, 0, 0);
    let mut root = inert_node(5, 5, 0, (children as u64 + 10) * 1000);
    root.name.clear();
    index.nodes.insert(5, root);
    let file_count = if known {
        children.min(7)
    } else {
        children.min(5)
    };
    let dirs = if known {
        children - file_count
    } else {
        children
    };
    let size = |i: usize| match shape {
        0 => 3,
        1 => i as u64 + 1,
        2 => children.saturating_sub(i) as u64 + 1,
        3 => 1 + hash(i as u64) % 23,
        _ => {
            if i < children.min(149) {
                31
            } else {
                30
            }
        }
    };
    for i in 0..dirs {
        let key = 1000 + i as u64;
        let stored = if shape == 4 && i.is_multiple_of(13) {
            777
        } else {
            key
        };
        let mut n = inert_node(stored, 5, i + 1, size(i));
        n.newest_mtime_secs = NOW + i as u64;
        if i.is_multiple_of(11) {
            n.name.clear();
            n.full_path = fabricated_lossy_path(i);
        }
        index.nodes.insert(key, n);
    }
    let mut entries = Vec::with_capacity(file_count);
    for i in 0..file_count {
        entries.push(IndexedFileEntry {
            path: PathBuf::from(format!("fabricated-file-{}", i % 3)),
            name: format!("ملف-{i}"),
            size_bytes: size(dirs + i),
            mtime_secs: NOW + i as u64,
            parent_frn: 5,
            category: SmartFileCategory::ArchiveOrBackup,
        });
    }
    if known {
        index.record_file_candidates(entries);
    } else {
        index.indexed_files = entries;
    }
    index
}

#[test]
fn exact_same_type_shell_sort_and_locator_fallback() {
    let mut cases = 0usize;
    let mut fault_cases = 0usize;
    for children in [0, 1, 20, 21, 149, 150, 151, 152, 257, 1001] {
        for shape in 0..5 {
            for known in [false, true] {
                let index = boundary_fixture(children, shape, known);
                for total in [0, 1, 99_999_999] {
                    let prior = index.tree_children_projection(5, total);
                    let legacy = legacy_model(&index, 5, total, &mut NoAudit);
                    assert_projection(&prior, &legacy);
                    assert_eq!(prior.tracked_count, known.then_some(children));
                    let forced =
                        candidate_projection(&index, 5, total, true, Fault::None, &mut NoAudit);
                    assert!(forced.used_shells && !forced.fell_back);
                    assert_eq!(forced.materialized, prior.rows.len());
                    assert_projection(&prior, &forced.projection);
                    let gated =
                        candidate_projection(&index, 5, total, false, Fault::None, &mut NoAudit);
                    assert!(!gated.fell_back);
                    assert_projection(&prior, &gated.projection);
                    cases += 1;
                }
            }
        }
    }
    // The directory and file faults are injected into late selected rows
    // after construction; all partial rows must be discarded before fallback.
    let index = boundary_fixture(152, 0, true);
    let prior = index.tree_children_projection(5, 99_999_999);
    assert!(prior.rows.iter().any(|r| r.is_dir));
    assert!(prior.rows.iter().any(|r| !r.is_dir));
    struct CountRows(usize);
    impl MaterializeAudit for CountRows {
        fn row(&mut self, make: impl FnOnce() -> TreeNodeSummary) -> TreeNodeSummary {
            self.0 += 1;
            make()
        }
    }
    for fault in [
        Fault::MissingDir,
        Fault::MissingFile,
        Fault::WrongSize,
        Fault::WrongStoredFrn,
    ] {
        let mut count = CountRows(0);
        let got = candidate_projection(&index, 5, 99_999_999, true, fault, &mut count);
        assert!(!got.used_shells && got.fell_back && got.materialized == 0);
        assert!(count.0 > 0 && count.0 < prior.rows.len());
        assert_projection(&prior, &got.projection);
        fault_cases += 1;
    }
    assert_eq!(cases, 300);
    assert_eq!(fault_cases, 4);
    println!(
        "WIDE_SHELL_MODELS exact={cases}/300 fault_fallback={fault_cases}/4 raw_identity=true \
         ties=true cutoff=true unknown_coverage=true known_zero=true no_placeholder_escape=true partial_reconstruction_discarded=true"
    );
}
