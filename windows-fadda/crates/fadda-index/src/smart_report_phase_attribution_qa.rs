//! QA-only pure held metadata report phase attribution, no product change.
//! The instrumented shadow is copied from the exact pinned producer and
//! projection with checkpoint calls only. Actual totals call the original
//! build_inventory_report. No Engine, acquisition, scan, filesystem, device,
//! worker, token, content or action. All setup and output-drop outside timing.
use super::*;
use fadda_core::{AiSuggestion, DirAggregate, FileCandidateCoverage, NetRefVerdict};
use std::hint::black_box;
use std::time::Instant;

const NOW: u64 = 1_800_000_000;
const ROUNDS: usize = 31;
const PHASES: [&str; 13] = [
    "root_frn_scan",
    "summary_node_scan",
    "root_directory_materialize",
    "root_file_append",
    "root_count_sort",
    "root_truncate_drop",
    "top120_existing",
    "folder_findings",
    "file_findings",
    "finding_sort_cap",
    "root_backing_compact",
    "report_construction",
    "temporary_cleanup_return",
];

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
fn fixture(s: Scenario) -> Fixture {
    assert!(s.files <= MAX_TRACKED_FILES);
    let root = PathBuf::from(r"Q:\synthetic");
    let mut index = PersistentIndex::new(0, 0, 0);
    index.nodes.reserve(s.dirs);
    for ordinal in 0..s.dirs {
        let id = frn(ordinal);
        let parent = if ordinal <= s.root_fanout {
            0
        } else {
            1 + (hash(ordinal as u64 + 51) as usize % (ordinal - 1))
        };
        let m = hash(ordinal as u64 + 107);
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
        let h = hash(i as u64 + 8080);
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
        let h = hash(i as u64 + 7051);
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
    assert!(a.top_dirs.len() <= 150 && a.largest_files.len() <= 120 && a.smart_findings.len() <= 150);
    assert_eq!(a.duplicate_coverage, None);
    assert!(a.duplicate_groups.is_empty());
}

fn shadow_root_projection(
    index: &PersistentIndex,
    parent_frn: u64,
    total_drive_bytes: u64,
    mut checkpoint: impl FnMut(usize),
) -> TreeChildrenProjection {
    let indexed_total_bytes = (total_drive_bytes != 0).then_some(total_drive_bytes);
    let mut out: Vec<TreeNodeSummary> = Vec::new();

    for n in index.nodes.values() {
        if n.parent_frn == parent_frn && n.frn != parent_frn && n.subtree_bytes > 0 {
            out.push(TreeNodeSummary {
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
            });
        }
    }

    checkpoint(2);
    // Include direct tracked files inside this folder too (just like WizTree!)
    for f in index.recorded_file_candidates() {
        if f.parent_frn == parent_frn && f.size_bytes > 0 {
            out.push(TreeNodeSummary {
                frn: 0,
                parent_frn,
                name: f.name.clone(),
                full_path: f.path.clone(),
                size_bytes: f.size_bytes,
                pct_of_drive: indexed_share_pct(f.size_bytes, indexed_total_bytes),
                file_count: 1,
                is_dir: false,
                mtime_secs: f.mtime_secs,
            });
        }
    }

    checkpoint(3);
    let tracked_count = index
        .file_candidate_coverage()
        .retained_count()
        .map(|_| out.len());
    out.sort_unstable_by_key(|a| std::cmp::Reverse(a.size_bytes));
    checkpoint(4);
    out.truncate(150);
    checkpoint(5);
    TreeChildrenProjection {
        rows: out,
        tracked_count,
    }
}

fn shadow_report(
    index: &PersistentIndex,
    drive_letter: &str,
    elapsed_ms: u64,
    now_secs: u64,
    analyzed_items: &[AnalyzedItem],
    mut checkpoint: impl FnMut(usize),
) -> DriveInventoryReport {
    let root_frn = index.root_frn();
    checkpoint(0);
    let total_files: u64 = index.nodes.values().map(|n| n.own_files as u64).sum();
    let total_dirs = index.nodes.len() as u64;
    let total_bytes = root_frn
        .and_then(|r| index.nodes.get(&r))
        .map(|n| n.subtree_bytes)
        .unwrap_or_else(|| index.nodes.values().map(|n| n.own_bytes).sum());

    checkpoint(1);
    let mut root_projection = root_frn
        .map(|r| shadow_root_projection(index, r, total_bytes, &mut checkpoint))
        .unwrap_or_default();

    // Largest non-system files across the entire drive
    let largest_files = largest_non_system_files(index.recorded_file_candidates());
    checkpoint(6);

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

    checkpoint(7);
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

    checkpoint(8);
    findings.sort_unstable_by_key(|a| std::cmp::Reverse(a.size_bytes));
    findings.truncate(150);
    checkpoint(9);
    compact_root_report_rows(&mut root_projection.rows);
    checkpoint(10);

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
    checkpoint(11);
    report
}

fn actual_timed(f: &Fixture) -> (DriveInventoryReport, u128) {
    let start = Instant::now();
    let report = actual(black_box(f));
    let elapsed = start.elapsed().as_nanos();
    black_box(&report);
    (report, elapsed)
}

fn shadow_timed(f: &Fixture) -> (DriveInventoryReport, u128, [u128; 13]) {
    let mut phases = [0u128; 13];
    let start = Instant::now();
    let mut previous_ns = 0;
    let report = shadow_report(&f.index, "q", 19, NOW, &f.analyzed, |phase| {
        let now_ns = start.elapsed().as_nanos();
        phases[phase] = now_ns - previous_ns;
        previous_ns = now_ns;
    });
    // Includes the lifetime-end cleanup of local temporary structures
    // after the final in-body checkpoint, before output drop. Cumulative
    // clock reads telescope without per-interval rounding differences.
    let elapsed = start.elapsed().as_nanos();
    phases[12] = elapsed - previous_ns;
    assert_eq!(phases.iter().sum::<u128>(), elapsed);
    black_box(&report);
    (report, elapsed, phases)
}

fn percentile(samples: &[u128]) -> (u128, u128) {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    assert_eq!(sorted.len(), ROUNDS);
    (sorted[15], sorted[29])
}

fn median_share(samples: &[(u128, u128)]) -> f64 {
    let mut shares: Vec<_> = samples
        .iter()
        .map(|(phase, total)| 100.0 * (*phase as f64) / (*total as f64))
        .collect();
    shares.sort_by(f64::total_cmp);
    shares[15]
}

#[test]
#[ignore = "release-only pure 100k/1M metadata phase attribution; explicit selector"]
fn pure_report_phase_attribution_100k_1m() {
    assert!(!cfg!(debug_assertions), "release required");
    let mut attribution_cases = 0;
    let mut exact_cases = 0;
    for scenario in SCENARIOS {
        // One scenario at a time; prior report destructors and fixture
        // construction are explicitly outside every timed call.
        let f = fixture(scenario);
        let reference = actual(&f);
        for _ in 0..2 {
            let a = actual(&f);
            let (b, _, _) = shadow_timed(&f);
            assert_report(&reference, &a);
            assert_report(&reference, &b);
        }
        let mut actual_ns = Vec::with_capacity(ROUNDS);
        let mut shadow_ns = Vec::with_capacity(ROUNDS);
        let mut slices: [Vec<u128>; 13] = std::array::from_fn(|_| Vec::with_capacity(ROUNDS));
        let mut shares: [Vec<(u128, u128)>; 13] =
            std::array::from_fn(|_| Vec::with_capacity(ROUNDS));
        for round in 0..ROUNDS {
            let (a, b) = if round.is_multiple_of(2) {
                let a = actual_timed(&f);
                (a, shadow_timed(&f))
            } else {
                let b = shadow_timed(&f);
                (actual_timed(&f), b)
            };
            assert_report(&reference, &a.0);
            assert_report(&reference, &b.0);
            actual_ns.push(a.1);
            shadow_ns.push(b.1);
            for i in 0..PHASES.len() {
                slices[i].push(b.2[i]);
                shares[i].push((b.2[i], b.1));
            }
            exact_cases += 1;
        }
        let (actual50, actual95) = percentile(&actual_ns);
        let (shadow50, shadow95) = percentile(&shadow_ns);
        let attribution_close = shadow50 * 100 >= actual50 * 80
            && shadow50 * 100 <= actual50 * 120;
        attribution_cases += attribution_close as usize;
        println!(
            "REPORT_PHASE_TOTAL case={} dirs={} root_fanout={} files={} analyzed={} \
             coverage={:?} tracked={:?} top_rows={} top_capacity={} largest_rows={} \
             findings={} rounds={ROUNDS} actual_p50_ns={actual50} \
             actual_p95_ns={actual95} shadow_p50_ns={shadow50} shadow_p95_ns={shadow95} \
             attribution_close={attribution_close} full_exact=true",
            scenario.name,
            scenario.dirs,
            scenario.root_fanout,
            scenario.files,
            scenario.analyzed,
            reference.file_candidate_coverage,
            reference.top_dirs_tracked_count,
            reference.top_dirs.len(),
            reference.top_dirs.capacity(),
            reference.largest_files.len(),
            reference.smart_findings.len(),
        );
        println!(
            "REPORT_PHASE_PAIRED case={} actual_ns={actual_ns:?} shadow_ns={shadow_ns:?}",
            scenario.name
        );
        for (i, phase) in PHASES.iter().enumerate() {
            let (p50, p95) = percentile(&slices[i]);
            let share = median_share(&shares[i]);
            println!(
                "REPORT_PHASE_SLICE case={} phase={phase} p50_ns={p50} p95_ns={p95} \
                 median_sample_share_pct={share:.4} attribution_close={attribution_close} \
                 raw_ns={:?}",
                scenario.name, slices[i]
            );
        }
        if !attribution_close {
            println!(
                "REPORT_PHASE_WITHHELD case={} reason=shadow_actual_median_outside_20pct",
                scenario.name
            );
        }
    }
    assert_eq!(exact_cases, SCENARIOS.len() * ROUNDS);
    println!(
        "REPORT_PHASE_GATE scenarios=6/6 exact_pairs={exact_cases}/186 \
         attribution_close={attribution_cases}/6 default_allocator=true \
         pure_report_wall_time=true setup_drop_outside=true no_acquisition_or_worker=true"
    );
}
