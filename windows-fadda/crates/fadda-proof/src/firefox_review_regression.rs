//! Private synthetic safety regression for the exact conventional Firefox path.
//! Independent hypothetical retention facts are deliberately NOT classifier
//! inputs. This is not a live profile, actual owner, cleanup, or recovery test.
//! Mozilla Firefox MAIN 76881a5ec75f46263b00a2feb9d2d513c922b342:
//! https://github.com/mozilla-firefox/firefox/blob/76881a5ec75f46263b00a2feb9d2d513c922b342/netwerk/test/unit/test_cache2-36-frecency-no-rewrite.js
//! https://github.com/mozilla-firefox/firefox/blob/76881a5ec75f46263b00a2feb9d2d513c922b342/netwerk/test/unit/test_cache2-41-fetchcount-durable.js
//! https://github.com/mozilla-firefox/firefox/blob/76881a5ec75f46263b00a2feb9d2d513c922b342/netwerk/test/unit/test_cache2-34-overlimit-eviction-preserves-active.js
//! https://github.com/mozilla-firefox/firefox/blob/76881a5ec75f46263b00a2feb9d2d513c922b342/netwerk/cache2/nsICacheStorageService.idl

use super::*;
use fadda_core::FolderClass;
use std::cell::Cell;

const ROOT: &str = r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\review.default\cache2";
const GPU: &str = r"g:\users\fixture\appdata\local\google\chrome\user data\default\gpucache";
const NOW: u64 = 1_702_000_000;
const DAY: u64 = 86_400;

static LEGACY_FIREFOX: RebuildRule = RebuildRule {
    id: "firefox_cache2",
    owner: "Mozilla Firefox",
    path_contains: "\\mozilla\\firefox\\profiles\\",
    reason_ar: "",
    reason_en: "Firefox cache2 entries, rebuilt automatically",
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

fn row(t: VerdictTier) -> usize {
    match t {
        VerdictTier::Safe => 0,
        VerdictTier::Review => 1,
        VerdictTier::FoundByAi => 2,
        VerdictTier::ProtectedOrUnknown => 3,
    }
}

#[test]
fn same_lexical_inputs_cannot_establish_current_firefox_retention_or_rebuild() {
    let rule = RebuildProof::match_rule_norm(ROOT).unwrap();
    assert_eq!(rule.id, "firefox_cache2");
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    // Frozen BEFORE execution and policy change. Each triad has three distinct
    // hypothetical independent facts but exactly the same observable inputs:
    // [Keep, Remove, Unknown]. Even the Remove case's independent fact is
    // not presented to the production lexical classifier.
    let triplets = [
        (
            "old",
            NOW - 180 * DAY,
            false,
            Some(&strong),
            NetRefLabel::KnownCache,
            [
                "recent hits with unchanged entry metadata",
                "closed disposable rebuildable control",
                "current activity unknown",
            ],
        ),
        (
            "missing",
            0,
            true,
            None,
            NetRefLabel::Unknown,
            [
                "owner-retained pinned material",
                "closed disposable rebuildable control",
                "retention and ownership unknown",
            ],
        ),
        (
            "recent",
            NOW - DAY,
            false,
            Some(&strong),
            NetRefLabel::Unknown,
            [
                "needed offline without a verified rebuild source",
                "closed disposable rebuildable control",
                "network and rebuild unknown",
            ],
        ),
        (
            "future",
            NOW + 2 * DAY,
            true,
            None,
            NetRefLabel::KnownCache,
            [
                "active material with unreliable clock",
                "closed disposable rebuildable control",
                "current activity and age unknown",
            ],
        ),
    ];
    let mut matrix = [[0usize; 4]; 3];
    for (age, newest, tag, model, reference, facts) in triplets {
        let netref = net(reference);
        let mut observed = Vec::new();
        for (truth, fact) in facts.into_iter().enumerate() {
            let (tier, matched) = RebuildProof::classify_path_rules_fast(
                ROOT,
                Some(rule),
                tag,
                newest,
                NOW,
                model,
                &netref,
            );
            assert_eq!(matched.map(|r| r.id), Some("firefox_cache2"));
            matrix[truth][row(tier)] += 1;
            observed.push(tier);
            println!(
                "FIREFOX_RETENTION_CASE age={age} truth={} fact={fact:?} tier={tier:?}",
                ["Keep", "Remove", "Unknown"][truth]
            );
        }
        assert!(
            observed.windows(2).all(|w| w[0] == w[1]),
            "independent facts were not classifier inputs"
        );
    }
    let false_safe = matrix[0][0] + matrix[2][0];
    println!("FIREFOX_RETENTION_MATRIX keep={:?} remove={:?} unknown={:?} false_safe={false_safe} observable_triplets=4",
        matrix[0], matrix[1], matrix[2]);
    assert_eq!(matrix, [[0,4,0,0];3],
        "lexical match and age cannot establish disposability, even for a hypothetical known disposable control");
}

#[test]
fn old_firefox_evidence_and_current_root_refuse_reverification_before_callbacks() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing =
        RebuildProof::match_rule_norm(r"g:\users\fixture\appdata\local\d3dscache").unwrap();
    assert_eq!(current.id, LEGACY_FIREFOX.id);
    let guards = Cell::new(0);
    let tags = Cell::new(0);
    let witness_guard = || {
        guards.set(guards.get() + 1);
        true
    };
    let witness_tag = || {
        tags.set(tags.get() + 1);
        Some([0; 32])
    };
    // Exact evidence reducer used by reverify_at_delete; mock witnesses only,
    // never construct a token or call filesystem guard/real deletion.
    let results = [
        RebuildEvidence::Rule(current).matches_current_at(ROOT, witness_guard, witness_tag),
        RebuildEvidence::Rule(&LEGACY_FIREFOX).matches_current_at(ROOT, witness_guard, witness_tag),
        RebuildEvidence::Rule(competing).matches_current_at(ROOT, witness_guard, witness_tag),
        RebuildEvidence::Rule(&LEGACY_FIREFOX).matches_current_at(GPU, witness_guard, witness_tag),
        RebuildEvidence::CacheDirTag([0; 32]).matches_current_at(ROOT, witness_guard, witness_tag),
        RebuildEvidence::Rule(&LEGACY_FIREFOX).matches_current(Some(&LEGACY_FIREFOX), witness_tag),
        RebuildEvidence::Rule(current).matches_current(Some(current), witness_tag),
    ];
    println!("FIREFOX_REVERIFY mock_results={results:?} guard_callbacks={} tag_callbacks={} old_id_retained=true no_io=true",
        guards.get(), tags.get());
    assert_eq!((results, guards.get(), tags.get()), ([false; 7], 0, 0));
}

#[test]
fn firefox_root_review_gate_refuses_stale_or_missing_prematch_and_vetoes() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing =
        RebuildProof::match_rule_norm(r"g:\users\fixture\appdata\local\d3dscache").unwrap();
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let mut rejected = 0;
    let mut expected_match = 0;
    let mut observations = 0;
    let mut mismatches = Vec::new();
    for (source, rule) in [
        ("current", Some(current)),
        ("legacy", Some(&LEGACY_FIREFOX)),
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
                let expected = if rule.is_none() && tag {
                    VerdictTier::ProtectedOrUnknown
                } else {
                    VerdictTier::Review
                };
                if tier != VerdictTier::Safe {
                    rejected += 1;
                }
                let id = matched.map(|r| r.id);
                let expected_id = if expected == VerdictTier::Review {
                    Some("firefox_cache2")
                } else {
                    None
                };
                if id == expected_id {
                    expected_match += 1;
                }
                if (tier, id) != (expected, expected_id) {
                    mismatches.push((source, tag, model.is_some(), tier, id));
                }
                observations += 1;
            }
        }
    }
    let personal = ai(FolderClass::PersonalData, 0.0, 0.999, false);
    let vetoes = [
        RebuildProof::classify_path_rules_fast(
            ROOT,
            Some(current),
            false,
            0,
            NOW,
            Some(&strong),
            &net(NetRefLabel::KnownUserData),
        ),
        RebuildProof::classify_path_rules_fast(
            ROOT,
            Some(current),
            false,
            0,
            NOW,
            Some(&strong),
            &net(NetRefLabel::KnownSystem),
        ),
        RebuildProof::classify_path_rules_fast(
            ROOT,
            Some(current),
            false,
            0,
            NOW,
            Some(&personal),
            &default,
        ),
    ];
    assert!(vetoes
        .iter()
        .all(|(tier, rule)| *tier == VerdictTier::ProtectedOrUnknown && rule.is_none()));
    println!("FIREFOX_PREMATCH total={observations} non_safe={rejected} correct_rule_or_none={expected_match} vetoes=3");
    assert!(
        mismatches.is_empty(),
        "pre-matched observations: {mismatches:?}"
    );
    assert_eq!((observations, rejected, expected_match), (16, 16, 16));
}

#[test]
fn ordinary_other_rule_controls_remain_exact_legacy_tiers() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let controls = [
        (GPU, Some("chromium_gpucache"), VerdictTier::Review),
        (
            r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
            Some("chrome_cache"),
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\appdata\local\d3dscache",
            Some("d3d_shadercache"),
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\appdata\local\pip\cache",
            Some("pip_cache"),
            VerdictTier::Review,
        ),
        (r"g:\windows\temp", Some("win_temp"), VerdictTier::Review),
        (
            r"g:\users\fixture\appdata\roaming\mozilla\firefox\profiles\review.default\cache2",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\review.default\cache2-backup",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\review.default\cache2\unreviewed",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
    ];
    for (path, id, tier) in controls {
        let model = id.map(|_| &strong);
        let (actual, matched) = RebuildProof::classify_path_rules_fast(
            path,
            RebuildProof::match_rule_norm(path),
            false,
            0,
            NOW,
            model,
            &default,
        );
        assert_eq!((actual, matched.map(|r| r.id)), (tier, id), "{path}");
    }
    println!("FIREFOX_OTHER_CONTROLS controls=8 legacy_other_safe=2 other_review=3 gpucache_control_now_review=true lookalike_protected=3 no_global_accuracy_claim=true");
}

#[test]
fn firefox_copy_is_review_only_without_verified_owner_activity_retention_or_offline_rebuild() {
    let rule = RebuildProof::match_rule_norm(ROOT).unwrap();
    assert_eq!(rule.id, "firefox_cache2");
    assert_eq!(rule.owner, "Mozilla Firefox");
    assert_eq!(rule.min_age_days, 0);
    println!("FIREFOX_COPY reason_en={:?}", rule.reason_en);
    for wanted in [
        "review only",
        "Ownership",
        "activity",
        "retention",
        "offline",
        "unverified",
    ] {
        assert!(rule.reason_en.contains(wanted), "{wanted}");
    }
    for wanted in [
        "للمراجعة فقط",
        "الملكية",
        "الاستخدام",
        "الاحتفاظ",
        "بدون إنترنت",
        "غير متحققة",
    ] {
        assert!(rule.reason_ar.contains(wanted), "{wanted}");
    }
    assert!(!rule.reason_en.contains("automatically"));
}
