//! Pure QA for the narrow root-summary product candidate, no acquisition.
use super::*;
use fadda_core::{AiSuggestion, DirAggregate, FileCandidateCoverage, NetRefVerdict};
use std::hint::black_box;
use std::time::Instant;

const NOW: u64 = 1_800_000_000;
const ROUNDS: usize = 36;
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

fn actual(f: &Fixture) -> DriveInventoryReport {
    f.index.build_inventory_report("q", 19, NOW, &f.analyzed)
}

fn assert_report(a: &DriveInventoryReport, b: &DriveInventoryReport) {
    assert_eq!(a.drive_letter, b.drive_letter);
    assert_eq!(a.total_files, b.total_files);
    assert_eq!(a.total_dirs, b.total_dirs);
    assert_eq!(a.total_bytes, b.total_bytes);
    assert_eq!(a.elapsed_ms, b.elapsed_ms);
    assert_eq!(a.scan_mode, b.scan_mode);
    assert_eq!(a.top_dirs, b.top_dirs);
    for (x, y) in a.top_dirs.iter().zip(&b.top_dirs) {
        assert_eq!(
            x.pct_of_drive.map(f32::to_bits),
            y.pct_of_drive.map(f32::to_bits)
        );
    }
    assert_eq!(a.top_dirs_tracked_count, b.top_dirs_tracked_count);
    assert_eq!(a.file_candidate_coverage, b.file_candidate_coverage);
    assert_eq!(a.largest_files, b.largest_files);
    assert_eq!(a.smart_findings, b.smart_findings);
    assert_eq!(a.duplicate_groups, b.duplicate_groups);
    assert_eq!(a.duplicate_coverage, b.duplicate_coverage);
    assert_eq!(a.top_dirs.capacity(), b.top_dirs.capacity());
    assert_eq!(a.largest_files.capacity(), b.largest_files.capacity());
    assert_eq!(a.smart_findings.capacity(), b.smart_findings.capacity());
    assert_eq!(a.duplicate_groups.capacity(), b.duplicate_groups.capacity());
    assert!(a.smart_findings.iter().all(|x| !x.selected));
    assert!(
        a.top_dirs.len() <= 150 && a.largest_files.len() <= 120 && a.smart_findings.len() <= 150
    );
    assert_eq!(a.duplicate_coverage, None);
    assert!(a.duplicate_groups.is_empty());
}

#[derive(Clone, Copy, Default, Debug)]
struct LookupCounts {
    visits_root: usize,
    visits_sum: usize,
    visits_fused: usize,
    parents: usize,
    seed_gets: usize,
    seed_parents: usize,
    pruned: usize,
}

fn legacy_summary(index: &PersistentIndex) -> (Option<u64>, u64) {
    (
        index.root_frn(),
        index.nodes.values().map(|n| n.own_files as u64).sum(),
    )
}

// Exact existing predicate/max-by-key traversal with observation counters.
// Compared against actual root_frn and ordinary sum, no instrumented timing.
fn legacy_counted(index: &PersistentIndex) -> ((Option<u64>, u64), LookupCounts) {
    let mut counts = LookupCounts::default();
    let root = index
        .nodes
        .values()
        .filter(|n| {
            counts.visits_root += 1;
            n.parent_frn == n.frn || {
                counts.parents += 1;
                !index.nodes.contains_key(&n.parent_frn)
            }
        })
        .max_by_key(|n| n.subtree_bytes)
        .map(|n| n.frn);
    let total_files = index
        .nodes
        .values()
        .map(|n| {
            counts.visits_sum += 1;
            n.own_files as u64
        })
        .sum();
    ((root, total_files), counts)
}

// Candidate only for the held report summary. Seed identity is never used
// as the answer. An eligible seed proves a lower bound; only strictly smaller
// rows may avoid the parent lookup. Equal eligible rows replace the selected
// FRN in original iteration order, preserving last-maximum semantics.
fn candidate_summary_impl<const COUNT: bool>(
    index: &PersistentIndex,
    counts: &mut LookupCounts,
) -> (Option<u64>, u64) {
    if COUNT {
        counts.seed_gets += 1;
    }
    let mut floor = index.nodes.get(&5).and_then(|n| {
        let eligible = n.parent_frn == n.frn || {
            if COUNT {
                counts.seed_parents += 1;
            }
            !index.nodes.contains_key(&n.parent_frn)
        };
        eligible.then_some(n.subtree_bytes)
    });
    let mut root = None;
    let mut total_files = 0u64;
    for n in index.nodes.values() {
        total_files += n.own_files as u64;
        if COUNT {
            counts.visits_fused += 1;
        }
        if floor.is_some_and(|bound| n.subtree_bytes < bound) {
            if COUNT {
                counts.pruned += 1;
            }
            continue;
        }
        let eligible = n.parent_frn == n.frn || {
            if COUNT {
                counts.parents += 1;
            }
            !index.nodes.contains_key(&n.parent_frn)
        };
        if eligible {
            floor = Some(n.subtree_bytes);
            root = Some(n.frn);
        }
    }
    (root, total_files)
}

fn candidate_summary(index: &PersistentIndex) -> (Option<u64>, u64) {
    candidate_summary_impl::<false>(index, &mut LookupCounts::default())
}

fn original_bytes_lookup(index: &PersistentIndex, root: Option<u64>) -> u64 {
    // Matching the existing report even if stored FRN and map key differ.
    root.and_then(|r| index.nodes.get(&r))
        .map(|n| n.subtree_bytes)
        .unwrap_or_else(|| index.nodes.values().map(|n| n.own_bytes).sum())
}

fn assert_summary_exact(
    index: &PersistentIndex,
    expect_prune: bool,
) -> (LookupCounts, LookupCounts) {
    let actual = legacy_summary(index);
    let (old, baseline) = legacy_counted(index);
    let mut candidate = LookupCounts::default();
    let new = candidate_summary_impl::<true>(index, &mut candidate);
    assert_eq!(actual, old);
    assert_eq!(actual, new);
    assert_eq!(actual, candidate_summary(index));
    assert_eq!(actual, index.root_and_file_summary());
    assert_eq!(
        original_bytes_lookup(index, actual.0),
        original_bytes_lookup(index, new.0)
    );
    let n = index.nodes.len();
    assert_eq!(baseline.visits_root, n);
    assert_eq!(baseline.visits_sum, n);
    assert_eq!(candidate.visits_fused, n);
    assert_eq!(candidate.seed_gets, 1);
    assert!(candidate.parents + candidate.seed_parents <= baseline.parents + 1);
    if expect_prune {
        assert!(baseline.parents > 0);
        assert!(
            (candidate.parents + candidate.seed_parents) * 100 <= baseline.parents * 10,
            "expected dominant eligible floor to prune at least 90% of membership lookups"
        );
    }
    (baseline, candidate)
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

fn model_variant(keys: [u64; 3], index: usize, code: usize) -> DirAggregate {
    let stored_frn = match code % 3 {
        0 => keys[index],
        1 => keys[(index + 1) % 3],
        _ => 999,
    };
    let parent_frn = match (code / 3) % 3 {
        0 => stored_frn,
        1 => keys[(index + 2) % 3],
        _ => 777,
    };
    let size = [0, 7, u64::MAX][(code / 9) % 3];
    let mut n = inert_node(stored_frn, parent_frn, index, size);
    if code.is_multiple_of(5) {
        n.own_files = u32::MAX;
    }
    n
}

#[test]
fn root_summary_exhaustive_inert_malformed_maps_exact() {
    let mut cases = 0;
    let empty = PersistentIndex::new(0, 0, 0);
    assert_summary_exact(&empty, false);
    cases += 1;
    for keys in [[5, 17, 29], [11, 17, 29]] {
        for a in 0..27 {
            for b in 0..27 {
                for c in 0..27 {
                    let codes = [a, b, c];
                    for order in [[0, 1, 2], [2, 1, 0]] {
                        let mut index = PersistentIndex::new(0, 0, 0);
                        for i in order {
                            index
                                .nodes
                                .insert(keys[i], model_variant(keys, i, codes[i]));
                        }
                        assert_summary_exact(&index, false);
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 78_733);
    println!(
        "ROOT_PRODUCT_MODELS exact={cases}/78733 stored_frn_mismatch=true ties=true \
         seed_present_absent=true missing_parent=true fallback_lookup=true no_scan=true"
    );
}

const FRESH: [(Scenario, u64, bool); 3] = [
    (
        Scenario {
            name: "fresh-900k-skew-known",
            dirs: 900_000,
            root_fanout: 641,
            files: 6000,
            analyzed: 3500,
            unavailable: false,
        },
        104_729,
        true,
    ),
    (
        Scenario {
            name: "fresh-900k-skew-unavailable",
            dirs: 900_000,
            root_fanout: 389,
            files: 0,
            analyzed: 15_000,
            unavailable: true,
        },
        27_739,
        true,
    ),
    (
        Scenario {
            name: "fresh-120k-wide-known",
            dirs: 120_000,
            root_fanout: 119_999,
            files: 6000,
            analyzed: 4000,
            unavailable: false,
        },
        831_127,
        false,
    ),
];

// Fresh holdouts frozen before any product measurement. Original scenarios,
// distributions, and individual gate classes remain unchanged.
const PRODUCT_FRESH: [(Scenario, u64, bool); 2] = [
    (
        Scenario {
            name: "product-fresh-770k-skew-known",
            dirs: 770_000,
            root_fanout: 1132,
            files: 6000,
            analyzed: 4500,
            unavailable: false,
        },
        19_081,
        true,
    ),
    (
        Scenario {
            name: "product-fresh-780k-skew-unavailable",
            dirs: 780_000,
            root_fanout: 431,
            files: 0,
            analyzed: 21_500,
            unavailable: true,
        },
        31_219,
        true,
    ),
];

// Deliberately mixed benign metadata: ineligible key5, equal eligible
// maxima, aliases/mismatched stored FRN, explicit missing parents, cycles,
// self-parents, and children for competing roots. No path access or scan.
fn fresh_mixed_fixture() -> Fixture {
    const N: usize = 180_000;
    let mut index = PersistentIndex::new(0, 0, 0);
    index.nodes.reserve(N);
    for i in 0..N {
        let key = if i == 0 { 5 } else { 1000 + i as u64 };
        let next = if i + 1 == N { 5 } else { 1000 + (i + 1) as u64 };
        let (stored, parent, size) = match i {
            0 => (5, 1001, 1_000_000),
            500 | 700 => (key, 333_333, 1_000_000),
            900 => (360_000, 333_333, 1_000_000),
            _ => {
                let parent = if i.is_multiple_of(13) {
                    key
                } else if i.is_multiple_of(17) {
                    333_333
                } else if i.is_multiple_of(97) {
                    next
                } else if i.is_multiple_of(3) {
                    1500
                } else if i.is_multiple_of(5) {
                    1700
                } else {
                    5
                };
                let stored = if i.is_multiple_of(59) { next } else { key };
                (stored, parent, 1024 * (i % 41) as u64)
            }
        };
        index.nodes.insert(key, inert_node(stored, parent, i, size));
    }
    index.record_file_candidates(Vec::new());
    Fixture {
        index,
        analyzed: Vec::new(),
    }
}

fn fallback_fixture(kind: usize) -> Fixture {
    const N: usize = 120_000;
    let mut index = PersistentIndex::new(0, 0, 0);
    index.nodes.reserve(N);
    for i in 0..N {
        let key = if kind != 0 && i == 0 {
            5
        } else {
            1000 + i as u64
        };
        let next_key = if kind != 0 && i + 1 == N {
            5
        } else {
            1000 + ((i + 1) % N) as u64
        };
        let (frn, parent, size) = match kind {
            // No key5, non-self cycle, every parent present, no root.
            0 => (key, next_key, 10 + (i % 37) as u64),
            // Ineligible key5. Two equally larger orphan candidates; one
            // stored FRN intentionally differs from its map key.
            1 if i == 0 => (5, 1001, u64::MAX),
            1 if i == N - 1 => (900_000_001, 900_000_000, u64::MAX - 5),
            1 if i == N / 2 => (key, 900_000_000, u64::MAX - 5),
            1 => (key, 5, 10 + (i % 371) as u64),
            // Key5 eligible but its lower bound is not the answer; later
            // larger/equal orphans must be examined, not pruned.
            2 if i == 0 => (5, 5, 1024),
            2 if i == N / 2 || i == N - 1 => (key, 900_000_000, 8_000_000),
            2 => (key, 5, 1024 + (i % 1900) as u64),
            // Every node eligible, all sizes equal: original last tie must win.
            _ => (key, key, 4096),
        };
        index.nodes.insert(key, inert_node(frn, parent, i, size));
    }
    Fixture {
        index,
        analyzed: Vec::new(),
    }
}

fn small_fixture(n: usize) -> Fixture {
    if n > 1 {
        return fixture(
            Scenario {
                name: "small-47",
                dirs: n,
                root_fanout: 17,
                files: 13,
                analyzed: 5,
                unavailable: false,
            },
            9871,
        );
    }
    let mut index = PersistentIndex::new(0, 0, 0);
    if n == 1 {
        index.nodes.insert(5, inert_node(5, 5, 0, 1024));
    }
    Fixture {
        index,
        analyzed: Vec::new(),
    }
}

fn report_with_summary(
    index: &PersistentIndex,
    drive_letter: &str,
    elapsed_ms: u64,
    now_secs: u64,
    analyzed_items: &[AnalyzedItem],
    summarize: impl FnOnce(&PersistentIndex) -> (Option<u64>, u64),
) -> DriveInventoryReport {
    let (root_frn, total_files) = summarize(index);
    let total_dirs = index.nodes.len() as u64;
    let total_bytes = root_frn
        .and_then(|r| index.nodes.get(&r))
        .map(|n| n.subtree_bytes)
        .unwrap_or_else(|| index.nodes.values().map(|n| n.own_bytes).sum());

    let mut root_projection = root_frn
        .map(|r| index.tree_children_projection(r, total_bytes))
        .unwrap_or_default();

    // Largest non-system files across the entire drive
    let largest_files = largest_non_system_files(index.recorded_file_candidates());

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
    for f in index.recorded_file_candidates() {
        let age_days = if f.mtime_secs > 0 && now_secs > f.mtime_secs {
            ((now_secs - f.mtime_secs) / 86_400) as u32
        } else {
            0
        };

        let maybe_reason: Option<(SmartFileCategory, String)> = match f.category {
            SmartFileCategory::OldInstaller if f.size_bytes >= 5 * 1024 * 1024 => Some((
                SmartFileCategory::OldInstaller,
                if age_days >= 14 {
                    format!("ملف تثبيت لم يُعدّل منذ {age_days} يوماً؛ مش دليل إنه اتثبت أو مش مطلوب.")
                } else {
                    "ملف تثبيت/صورة قرص للمراجعة؛ مش دليل إنه زائد.".into()
                },
            )),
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
        scan_mode: index.base_scan_mode,
        top_dirs: root_projection.rows,
        top_dirs_tracked_count: root_projection.tracked_count,
        file_candidate_coverage: index.file_candidate_coverage(),
        largest_files,
        smart_findings: findings,
        // None is deferred, not a completed search with zero matches.
        duplicate_groups: Vec::new(),
        duplicate_coverage: None,
    }
}

fn timed(make: impl FnOnce() -> DriveInventoryReport) -> (DriveInventoryReport, u128) {
    let start = Instant::now();
    let report = make();
    let elapsed = start.elapsed().as_nanos();
    black_box(&report);
    (report, elapsed)
}

fn legacy_reference(f: &Fixture) -> DriveInventoryReport {
    report_with_summary(&f.index, "q", 19, NOW, &f.analyzed, legacy_summary)
}

fn candidate_shadow(f: &Fixture) -> DriveInventoryReport {
    report_with_summary(&f.index, "q", 19, NOW, &f.analyzed, candidate_summary)
}

fn percentile(samples: &[u128]) -> (u128, u128) {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    assert_eq!(sorted.len(), ROUNDS);
    // Nearest rank p50 and p95, respectively, for exactly 36 observations.
    (sorted[17], sorted[34])
}

fn no_tail_regression(old: u128, new: u128) -> bool {
    !(new * 100 > old * 105 && new.saturating_sub(old) > 200_000)
}

fn measure_case(label: &str, f: Fixture, expect_gain: bool, expect_prune: bool) -> (bool, bool) {
    let (baseline_counts, candidate_counts) = assert_summary_exact(&f.index, expect_prune);
    println!(
        "ROOT_PRODUCT_COUNTS case={label} nodes={} analyzed={} known={} root={:?} \
         old_root_visits={} old_sum_visits={} old_parent_queries={} \
         new_fused_visits={} new_parent_queries={} seed_gets={} seed_parent_queries={} pruned={} \
         exact_summary=true",
        f.index.nodes.len(),
        f.analyzed.len(),
        f.index.file_candidate_coverage().retained_count().is_some(),
        f.index.root_frn(),
        baseline_counts.visits_root,
        baseline_counts.visits_sum,
        baseline_counts.parents,
        candidate_counts.visits_fused,
        candidate_counts.parents,
        candidate_counts.seed_gets,
        candidate_counts.seed_parents,
        candidate_counts.pruned,
    );

    // Baseline is the exact pre-change report body plus exact legacy root/sum.
    // The actual candidate entry point uses the private production helper;
    // a separate held candidate shadow checks timing attribution.
    let reference = legacy_reference(&f);
    for _ in 0..2 {
        assert_report(&reference, &legacy_reference(&f));
        assert_report(&reference, &candidate_shadow(&f));
        assert_report(&reference, &actual(&f));
    }
    let mut product_ns = Vec::with_capacity(ROUNDS);
    let mut prior_ns = Vec::with_capacity(ROUNDS);
    let mut shadow_ns = Vec::with_capacity(ROUNDS);
    let mut positions = [[0usize; 3]; 3];
    let functions: [fn(&Fixture) -> DriveInventoryReport; 3] =
        [actual, legacy_reference, candidate_shadow];
    const ORDERS: [[usize; 3]; 6] = [
        [0, 1, 2],
        [1, 2, 0],
        [2, 0, 1],
        [0, 2, 1],
        [2, 1, 0],
        [1, 0, 2],
    ];
    for round in 0..ROUNDS {
        // Each of the six permutations is executed six times. Every method
        // occupies each position exactly 12 times, with equal predecessor
        // exposure. Never hold the candidate constantly in the middle.
        let order = ORDERS[round % ORDERS.len()];
        let mut outcomes = [None, None, None];
        for (position, method) in order.into_iter().enumerate() {
            positions[method][position] += 1;
            outcomes[method] = Some(timed(|| functions[method](black_box(&f))));
        }
        let [Some(product), Some(prior), Some(shadow)] = outcomes else {
            panic!("missing balanced timing sample")
        };
        assert_report(&reference, &product.0);
        assert_report(&reference, &prior.0);
        assert_report(&reference, &shadow.0);
        product_ns.push(product.1);
        prior_ns.push(prior.1);
        shadow_ns.push(shadow.1);
    }
    assert_eq!(positions, [[12; 3]; 3]);
    let (p50, p95) = percentile(&product_ns);
    let (old50, old95) = percentile(&prior_ns);
    let (s50, s95) = percentile(&shadow_ns);
    // Exactly the previous attribution tolerance, applied to the actual
    // candidate and held candidate mirror. Tiny controls are absolute only.
    let attribution_close = if p50 < 200_000 {
        p50.abs_diff(s50) <= 200_000
    } else {
        s50 * 100 >= p50 * 80 && s50 * 100 <= p50 * 120
    };
    let gate = if expect_gain {
        p50 * 100 <= old50 * 80
            && s50 * 100 <= old50 * 80
            && p95 * 100 <= old95 * 85
            && s95 * 100 <= old95 * 85
    } else {
        no_tail_regression(old95, p95) && no_tail_regression(old95, s95)
    };
    let passed = attribution_close && gate;
    println!(
        "ROOT_PRODUCT_PAIRED case={label} product_ns={product_ns:?} \
         prior_reference_ns={prior_ns:?} candidate_shadow_ns={shadow_ns:?}"
    );
    println!(
        "ROOT_PRODUCT_TIME case={label} dirs={} top_rows={} top_cap={} \
         tracked={:?} product_p50_ns={p50} product_p95_ns={p95} \
         prior_p50_ns={old50} prior_p95_ns={old95} \
         shadow_p50_ns={s50} shadow_p95_ns={s95} \
         expect_gain={expect_gain} attribution_close={attribution_close} \
         passed={passed} exact_report=true positions={positions:?}",
        f.index.nodes.len(),
        reference.top_dirs.len(),
        reference.top_dirs.capacity(),
        reference.top_dirs_tracked_count
    );
    (passed, attribution_close)
}

#[test]
#[ignore = "release-only pure held report candidate benchmark; explicit selector"]
fn pure_root_summary_product_balanced_exact() {
    assert!(!black_box(cfg!(debug_assertions)), "release required");
    let mut gain_passed = 0;
    let mut no_regression_passed = 0;
    let mut attribution_passed = 0;
    let mut failure = Vec::new();

    for scenario in SCENARIOS {
        let gain = scenario.dirs == 1_000_000 && scenario.root_fanout != 999_999;
        let (passed, attribution) = measure_case(scenario.name, fixture(scenario, 0), gain, true);
        attribution_passed += attribution as usize;
        if passed {
            if gain {
                gain_passed += 1;
            } else {
                no_regression_passed += 1;
            }
        } else {
            failure.push(scenario.name);
        }
    }
    for (scenario, seed, gain) in FRESH.into_iter().chain(PRODUCT_FRESH) {
        let (passed, attribution) =
            measure_case(scenario.name, fixture(scenario, seed), gain, true);
        attribution_passed += attribution as usize;
        if passed {
            if gain {
                gain_passed += 1;
            } else {
                no_regression_passed += 1;
            }
        } else {
            failure.push(scenario.name);
        }
    }
    for (kind, label) in [
        "fallback-cycle-no-seed",
        "fallback-ineligible-seed-orphan-ties",
        "fallback-eligible-seed-loses-ties",
        "fallback-all-eligible-equal",
    ]
    .into_iter()
    .enumerate()
    {
        let (passed, attribution) = measure_case(label, fallback_fixture(kind), false, false);
        attribution_passed += attribution as usize;
        if passed {
            no_regression_passed += 1;
        } else {
            failure.push(label);
        }
    }
    let label = "product-fresh-180k-mixed";
    let (passed, attribution) = measure_case(label, fresh_mixed_fixture(), false, false);
    attribution_passed += attribution as usize;
    if passed {
        no_regression_passed += 1;
    } else {
        failure.push(label);
    }
    for (n, label) in [(0, "small-empty"), (1, "small-single"), (47, "small-47")] {
        let (passed, attribution) = measure_case(label, small_fixture(n), false, false);
        attribution_passed += attribution as usize;
        if passed {
            no_regression_passed += 1;
        } else {
            failure.push(label);
        }
    }
    println!(
        "ROOT_PRODUCT_BENCH_GATE cases=19/19 exact_triples=684/684 \
         gain={gain_passed}/6 no_regression={no_regression_passed}/13 \
         attribution={attribution_passed}/19 balanced_all_positions=true no_acquisition_worker_or_scan=true"
    );
    assert!(
        failure.is_empty(),
        "predeclared root-summary gate failed: {failure:?}"
    );
}
