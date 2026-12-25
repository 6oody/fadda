//! Pure hypothetical Cargo downloaded archive retention regression.
//! Sources: Cargo Home, global cache config, source replacement, registry index,
//! and the official current stable Cargo registry download/index source.
//! The fixture's independent retention facts are not classifier inputs.
//! A producer-generated target artifact is NOT a downloaded .crate archive.
//! No real profile, project, cache, registry access, filesystem, or action.

use super::*;
use fadda_core::FolderClass;
use std::cell::Cell;

const ROOT: &str = r"g:\users\fixture\.cargo\registry\cache";
const NESTED: &str = r"g:\users\fixture\.cargo\registry\cache\index.fixture";
const LOOKALIKE: &str = r"g:\users\fixture\.cargo\registry\cache-backup";
const COMPETING: &str = r"g:\users\fixture\appdata\local\d3dscache";
const EARLIER: &str =
    r"g:\users\fixture\appdata\local\yarn\cache\ordinary\.cargo\registry\cache";
const NOW: u64 = 1_706_000_000;
const DAY: u64 = 86_400;

static LEGACY_CARGO: RebuildRule = RebuildRule {
    id: "cargo_cache",
    owner: "Rust Cargo",
    path_contains: "\\.cargo\\registry\\cache",
    reason_ar: "",
    reason_en: "Cargo crates cache, re-downloaded on build",
    min_age_days: 0,
};

fn ai(class: FolderClass, junk: f32, veto: f32, abstained: bool) -> AiSuggestion {
    AiSuggestion {
        probs: [0.0; 10],
        top_class: class,
        top_confidence: junk.max(veto),
        junk_confidence: junk,
        veto_confidence: veto,
        abstained,
        explanation_ar: String::new(),
        explanation_en: String::new(),
    }
}

fn net(label: NetRefLabel) -> NetRefVerdict {
    NetRefVerdict {
        label,
        source: "synthetic".into(),
        from_live_query: false,
    }
}

fn col(t: VerdictTier) -> usize {
    match t {
        VerdictTier::Safe => 0,
        VerdictTier::Review => 1,
        VerdictTier::FoundByAi => 2,
        VerdictTier::ProtectedOrUnknown => 3,
    }
}

#[test]
fn cargo_download_same_path_cannot_prove_retention_or_offline_availability() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    // Three identical-input hypothetical triads. Remove means an independently
    // retained archive/index+checksum and all relevant consumers were verified,
    // quiescent and owner retention policy permits; those facts are deliberately
    // unavailable to this lexical classifier, not measured in the test.
    let triplets = [
        (
            "conventional-root",
            ROOT,
            NOW - 90 * DAY,
            false,
            Some(&strong),
            NetRefLabel::KnownCache,
            [
                "required exact locked dependency, no independently retained archive, offline",
                "complete independent local archives and covered consumers hypothetically verified",
                "current owners, retention and offline dependency closure unknown",
            ],
        ),
        (
            "registry-child",
            NESTED,
            0,
            true,
            None,
            NetRefLabel::Unknown,
            [
                "retained downloaded archive still needed although unpacked source exists",
                "independent exact archive/index availability hypothetically verified",
                "current alternate source configuration and other projects unknown",
            ],
        ),
        (
            "old-lexical-lookalike",
            LOOKALIKE,
            NOW - 365 * DAY,
            false,
            Some(&strong),
            NetRefLabel::Unknown,
            [
                "owner keeps the only offline archive copy despite old age",
                "duplicate exact archive and covered consumers hypothetically verified",
                "ordinary directory contents and ownership unknown",
            ],
        ),
    ];
    let mut matrix = [[0usize; 4]; 3];
    for (shape, path, newest, tag, model, reference, facts) in triplets {
        let rule = RebuildProof::match_rule_norm(path).unwrap();
        assert_eq!(rule.id, LEGACY_CARGO.id);
        assert!(HardGuard::check_path_rules_norm(path).is_allowed());
        let nr = net(reference);
        let mut tiers = Vec::new();
        for (truth, fact) in facts.into_iter().enumerate() {
            let (tier, matched) = RebuildProof::classify_path_rules_fast(
                path,
                Some(rule),
                tag,
                newest,
                NOW,
                model,
                &nr,
            );
            assert_eq!(matched.map(|r| r.id), Some(LEGACY_CARGO.id));
            matrix[truth][col(tier)] += 1;
            tiers.push(tier);
            println!(
                "CARGO_DOWNLOAD_CASE shape={shape} truth={} hypothetical_fact={fact:?} tier={tier:?}",
                ["Keep", "Remove", "Unknown"][truth]
            );
        }
        assert!(tiers.windows(2).all(|w| w[0] == w[1]));
    }
    println!(
        "CARGO_DOWNLOAD_MATRIX keep={:?} remove={:?} unknown={:?} false_safe={} identical_input_triplets=3",
        matrix[0],
        matrix[1],
        matrix[2],
        matrix[0][0] + matrix[2][0]
    );
    assert_eq!(matrix, [[0, 3, 0, 0]; 3]);
}

#[test]
fn cargo_download_old_id_and_current_scope_refuse_mock_reverify_before_guard() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing = RebuildProof::match_rule_norm(COMPETING).unwrap();
    assert_eq!(current.id, LEGACY_CARGO.id);
    assert_eq!(competing.id, "d3d_shadercache");
    assert!(!rule_requires_review(competing));
    let guard = Cell::new(0);
    let tag = Cell::new(0);
    let g = || {
        guard.set(guard.get() + 1);
        true
    };
    let t = || {
        tag.set(tag.get() + 1);
        Some([0; 32])
    };
    let result = [
        RebuildEvidence::Rule(current).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_CARGO).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(competing).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_CARGO).matches_current_at(COMPETING, g, t),
        RebuildEvidence::CacheDirTag([0; 32]).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_CARGO).matches_current(Some(&LEGACY_CARGO), t),
        RebuildEvidence::Rule(current).matches_current(Some(current), t),
    ];
    println!(
        "CARGO_DOWNLOAD_REVERIFY mock_results={result:?} guard_callbacks={} tag_callbacks={}",
        guard.get(),
        tag.get()
    );
    assert_eq!((result, guard.get(), tag.get()), ([false; 7], 0, 0));
}

#[test]
fn cargo_download_winning_scope_refuses_stale_prematch_and_preserves_vetoes() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing = RebuildProof::match_rule_norm(COMPETING).unwrap();
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let mut non_safe = 0;
    let mut exact = 0;
    let mut mismatches = Vec::new();
    for (source, rule) in [
        ("current", Some(current)),
        ("legacy", Some(&LEGACY_CARGO)),
        ("competing", Some(competing)),
        ("absent", None),
    ] {
        for tag in [false, true] {
            for model in [None, Some(&strong)] {
                let (tier, matched) = RebuildProof::classify_path_rules_fast(
                    ROOT,
                    rule,
                    tag,
                    NOW - DAY,
                    NOW,
                    model,
                    &default,
                );
                let expect = if rule.is_none() && tag {
                    VerdictTier::ProtectedOrUnknown
                } else {
                    VerdictTier::Review
                };
                let id = if expect == VerdictTier::Review {
                    Some(LEGACY_CARGO.id)
                } else {
                    None
                };
                if tier != VerdictTier::Safe {
                    non_safe += 1;
                }
                if matched.map(|r| r.id) == id {
                    exact += 1;
                }
                if (tier, matched.map(|r| r.id)) != (expect, id) {
                    mismatches.push((source, tag, model.is_some(), tier, matched.map(|r| r.id)));
                }
            }
        }
    }
    let personal = ai(FolderClass::PersonalData, 0.0, 0.999, false);
    for (model, reference) in [
        (&strong, NetRefLabel::KnownUserData),
        (&strong, NetRefLabel::KnownSystem),
        (&personal, NetRefLabel::Unknown),
    ] {
        let (tier, matched) = RebuildProof::classify_path_rules_fast(
            ROOT,
            Some(current),
            true,
            0,
            NOW,
            Some(model),
            &net(reference),
        );
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(matched.is_none());
    }
    println!(
        "CARGO_DOWNLOAD_PREMATCH total=16 non_safe={non_safe} exact_scope_or_none={exact} vetoes=3"
    );
    assert!(mismatches.is_empty(), "stale prematch: {mismatches:?}");
    assert_eq!((non_safe, exact), (16, 16));
}

#[test]
fn cargo_download_unrelated_controls_and_earlier_rule_win_unchanged() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let controls = [
        (COMPETING, Some("d3d_shadercache"), VerdictTier::Safe),
        (
            r"g:\users\fixture\appdata\local\yarn\cache",
            Some("yarn_cache"),
            VerdictTier::Safe,
        ),
        // First-match ordering is intentionally preserved, not a claim that
        // the unrelated winning policy is independently disposable.
        (EARLIER, Some("yarn_cache"), VerdictTier::Safe),
        (
            r"g:\users\fixture\appdata\local\nuget\v3-cache",
            Some("nuget_cache"),
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\.javacpp\cache",
            Some("javacpp_cache"),
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\appdata\local\pip\cache",
            Some("pip_cache"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\local\rendererapp\gpucache",
            Some("chromium_gpucache"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\.cargo\registry\src",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\users\fixture\.cargo\registry\index",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\users\fixture\.cargo\bin",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\work\cargo-home\registry\cache",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\work\local-registry\cache",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
    ];
    for (path, id, expect) in controls {
        let (tier, matched) = RebuildProof::classify_path_rules_fast(
            path,
            RebuildProof::match_rule_norm(path),
            false,
            0,
            NOW,
            id.map(|_| &strong),
            &default,
        );
        assert_eq!((tier, matched.map(|r| r.id)), (expect, id), "{path}");
    }
    println!("CARGO_DOWNLOAD_OTHER_CONTROLS unchanged=12 other_legacy_safe=5 review=2 protected=5 earlier_yarn_winner_unchanged=true not_proof=true");
}

#[test]
fn cargo_download_exact_legacy_winning_scope_copy_acknowledges_offline_retention() {
    let rule = RebuildProof::match_rule_norm(ROOT).unwrap();
    assert_eq!(
        (rule.id, rule.owner, rule.path_contains, rule.min_age_days),
        (
            LEGACY_CARGO.id,
            LEGACY_CARGO.owner,
            LEGACY_CARGO.path_contains,
            0
        )
    );
    let default = net(NetRefLabel::Unknown);
    let results: Vec<_> = [ROOT, NESTED, LOOKALIKE]
        .into_iter()
        .map(|path| {
            let (tier, matched) = RebuildProof::classify_path_rules_fast(
                path,
                RebuildProof::match_rule_norm(path),
                false,
                0,
                NOW,
                None,
                &default,
            );
            (tier, matched.map(|r| r.id))
        })
        .collect();
    println!(
        "CARGO_DOWNLOAD_SCOPE results={results:?} copy_en={:?}",
        rule.reason_en
    );
    assert_eq!(
        results,
        vec![(VerdictTier::Review, Some(LEGACY_CARGO.id)); 3]
    );
    assert!(rule_requires_review(rule));
    assert!(rule.reason_en.contains("downloaded package"));
    assert!(rule.reason_en.contains("review only"));
    assert!(rule.reason_en.contains("offline package availability"));
    assert!(rule.reason_en.contains("unverified"));
    assert!(rule.reason_ar.contains("للمراجعة فقط"));
    assert!(rule.reason_ar.contains("بدون إنترنت"));
    assert!(!rule.reason_en.contains("re-downloaded on build"));
    assert!(!review_only_cleanup_scope(EARLIER));
}
