//! Separate release timing module, no custom allocator compiled into this executable.
use super::*;
use std::hint::black_box;
use std::time::Instant;

const ROUNDS: usize = 36;

fn assert_report(a: &DriveInventoryReport, b: &DriveInventoryReport) {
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

fn report_shadow(
    index: &PersistentIndex,
    drive_letter: &str,
    elapsed_ms: u64,
    now_secs: u64,
    analyzed_items: &[AnalyzedItem],
    candidate: bool,
) -> DriveInventoryReport {
    let root_frn = index.root_frn();
    let total_files: u64 = index.nodes.values().map(|n| n.own_files as u64).sum();
    let total_dirs = index.nodes.len() as u64;
    let total_bytes = root_frn
        .and_then(|r| index.nodes.get(&r))
        .map(|n| n.subtree_bytes)
        .unwrap_or_else(|| index.nodes.values().map(|n| n.own_bytes).sum());

    let mut root_projection = root_frn
        .map(|r| {
            if candidate {
                candidate_projection(index, r, total_bytes, false, Fault::None, &mut NoAudit)
                    .projection
            } else {
                index.tree_children_projection(r, total_bytes)
            }
        })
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

fn actual(f: &Fixture) -> DriveInventoryReport {
    f.index.build_inventory_report("q", 19, NOW, &f.analyzed)
}

fn legacy_shadow(f: &Fixture) -> DriveInventoryReport {
    report_shadow(&f.index, "q", 19, NOW, &f.analyzed, false)
}

fn candidate_shadow(f: &Fixture) -> DriveInventoryReport {
    report_shadow(&f.index, "q", 19, NOW, &f.analyzed, true)
}

fn timed(make: impl FnOnce() -> DriveInventoryReport) -> (DriveInventoryReport, u128) {
    let start = Instant::now();
    let report = make();
    let elapsed = start.elapsed().as_nanos();
    black_box(&report);
    (report, elapsed)
}

fn percentile(samples: &[u128]) -> (u128, u128) {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    assert_eq!(sorted.len(), ROUNDS);
    (sorted[17], sorted[34])
}

fn no_tail_regression(old: u128, new: u128) -> bool {
    !(new * 100 > old * 105 && new.saturating_sub(old) > 200_000)
}

fn measure_case(label: &str, f: Fixture, expect_gain: bool) -> (bool, bool) {
    let reference = actual(&f);
    let direct = root_args(&f.index);
    let (eligible, retained, materialized) = if let Some((r, total)) = direct {
        let prior = f.index.tree_children_projection(r, total);
        let modeled = legacy_model(&f.index, r, total, &mut NoAudit);
        let candidate = candidate_projection(&f.index, r, total, false, Fault::None, &mut NoAudit);
        assert_projection(&prior, &modeled);
        assert_projection(&prior, &candidate.projection);
        assert!(!candidate.fell_back);
        if candidate.used_shells {
            assert_eq!(candidate.materialized, prior.rows.len());
        }
        (
            prior.tracked_count,
            prior.rows.len(),
            candidate.materialized,
        )
    } else {
        (None, 0, 0)
    };
    println!(
        "WIDE_SHELL_SCOPE case={label} nodes={} analyzed={} coverage={:?} eligible={eligible:?} \
         retained={retained} materialized={materialized} root={direct:?} exact_direct=true",
        f.index.nodes.len(),
        f.analyzed.len(),
        f.index.file_candidate_coverage(),
    );
    for _ in 0..2 {
        assert_report(&reference, &actual(&f));
        assert_report(&reference, &legacy_shadow(&f));
        assert_report(&reference, &candidate_shadow(&f));
    }
    let mut actual_ns = Vec::with_capacity(ROUNDS);
    let mut legacy_ns = Vec::with_capacity(ROUNDS);
    let mut candidate_ns = Vec::with_capacity(ROUNDS);
    let mut positions = [[0usize; 3]; 3];
    let methods: [fn(&Fixture) -> DriveInventoryReport; 3] =
        [actual, legacy_shadow, candidate_shadow];
    const ORDERS: [[usize; 3]; 6] = [
        [0, 1, 2],
        [1, 2, 0],
        [2, 0, 1],
        [0, 2, 1],
        [2, 1, 0],
        [1, 0, 2],
    ];
    for round in 0..ROUNDS {
        let mut outcomes = [None, None, None];
        for (position, method) in ORDERS[round % ORDERS.len()].into_iter().enumerate() {
            positions[method][position] += 1;
            outcomes[method] = Some(timed(|| methods[method](black_box(&f))));
        }
        let [Some(actual), Some(legacy), Some(candidate)] = outcomes else {
            panic!("missing balanced timing observation")
        };
        assert_report(&reference, &actual.0);
        assert_report(&reference, &legacy.0);
        assert_report(&reference, &candidate.0);
        actual_ns.push(actual.1);
        legacy_ns.push(legacy.1);
        candidate_ns.push(candidate.1);
    }
    assert_eq!(positions, [[12; 3]; 3]);
    let (a50, a95) = percentile(&actual_ns);
    let (l50, l95) = percentile(&legacy_ns);
    let (c50, c95) = percentile(&candidate_ns);
    let attribution_close = if a50 < 200_000 {
        a50.abs_diff(l50) <= 200_000
    } else {
        l50 * 100 >= a50 * 80 && l50 * 100 <= a50 * 120
    };
    let gate = if expect_gain {
        c50 * 100 <= a50 * 65
            && c50 * 100 <= l50 * 65
            && c95 * 100 <= a95 * 75
            && c95 * 100 <= l95 * 75
    } else {
        no_tail_regression(a95, c95) && no_tail_regression(l95, c95)
    };
    let passed = attribution_close && gate;
    println!(
        "WIDE_SHELL_PAIRED case={label} actual_ns={actual_ns:?} \
         legacy_shadow_ns={legacy_ns:?} candidate_shadow_ns={candidate_ns:?}"
    );
    println!(
        "WIDE_SHELL_TIME case={label} actual_p50_ns={a50} actual_p95_ns={a95} \
         legacy_p50_ns={l50} legacy_p95_ns={l95} candidate_p50_ns={c50} candidate_p95_ns={c95} \
         expect_gain={expect_gain} attribution_close={attribution_close} passed={passed} \
         exact_report=true positions={positions:?}"
    );
    (passed, attribution_close)
}

#[test]
#[ignore = "release-only pure held report wide shell benchmark; explicit selector"]
fn pure_wide_shell_report_balanced_exact() {
    assert!(!black_box(cfg!(debug_assertions)), "release required");
    let mut gain_passed = 0usize;
    let mut controls_passed = 0usize;
    let mut attribution_passed = 0usize;
    let mut cases = 0usize;
    let mut failure = Vec::new();
    visit_fixtures(|label, f, expect_gain| {
        let (passed, attribution) = measure_case(label, f, expect_gain);
        cases += 1;
        attribution_passed += attribution as usize;
        if passed {
            if expect_gain {
                gain_passed += 1;
            } else {
                controls_passed += 1;
            }
        } else {
            failure.push(label);
        }
    });
    assert_eq!(cases, 14);
    println!(
        "WIDE_SHELL_BENCH_GATE cases={cases}/14 exact_triples=504/504 gain={gain_passed}/6 \
         controls={controls_passed}/8 attribution={attribution_passed}/14 balanced=true \
         default_allocator=true no_acquisition_worker_or_scan=true"
    );
    assert!(
        failure.is_empty(),
        "predeclared wide shell timing gate failed: {failure:?}"
    );
}
