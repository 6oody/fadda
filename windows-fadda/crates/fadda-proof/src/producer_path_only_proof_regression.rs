//! Pure corrective regressions for the nine withdrawn path-only proofs.
//! All data are literal normalized fixture strings. No actual path, Guard
//! probe, provider, evaluator, proof mint, token, executor or file access.
//! This is a policy regression, not the independent semantic holdout.

use super::*;
use fadda_core::FolderClass;

const CASES: &[(&str, &str, RestrictedPathOnlyDisposition)] = &[
    (
        r"g:\users\fixture\appdata\local\yarn\cache",
        "yarn_cache",
        RestrictedPathOnlyDisposition::Withhold,
    ),
    (
        r"g:\users\fixture\appdata\local\nuget\v3-cache",
        "nuget_cache",
        RestrictedPathOnlyDisposition::Observe,
    ),
    (
        r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
        "chrome_cache",
        RestrictedPathOnlyDisposition::Withhold,
    ),
    (
        r"g:\users\fixture\appdata\local\qaapp\service worker\scriptcache",
        "chromium_sw_scriptcache",
        RestrictedPathOnlyDisposition::Withhold,
    ),
    (
        r"g:\users\fixture\appdata\local\nvidia\dxcache",
        "nvidia_dxcache",
        RestrictedPathOnlyDisposition::Withhold,
    ),
    (
        r"g:\users\fixture\appdata\local\nvidia\glcache",
        "nvidia_glcache",
        RestrictedPathOnlyDisposition::Withhold,
    ),
    (
        r"g:\users\fixture\appdata\local\spotify\data",
        "spotify_cache",
        RestrictedPathOnlyDisposition::Withhold,
    ),
    (
        r"g:\users\fixture\appdata\local\spotify\browser\cache",
        "spotify_browser_cache",
        RestrictedPathOnlyDisposition::Withhold,
    ),
    (
        r"g:\users\fixture\.javacpp\cache",
        "javacpp_cache",
        RestrictedPathOnlyDisposition::Observe,
    ),
];

fn synthetic_ai(class: FolderClass, junk: f32, veto: f32) -> AiSuggestion {
    AiSuggestion {
        probs: [0.0; 10],
        top_class: class,
        top_confidence: junk.max(veto),
        junk_confidence: junk,
        veto_confidence: veto,
        abstained: false,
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

fn classified(
    norm: &str,
    prematched: Option<&'static RebuildRule>,
    tag: bool,
    ai: Option<&AiSuggestion>,
    label: NetRefLabel,
) -> (VerdictTier, Option<&'static str>) {
    let (tier, rule) =
        RebuildProof::classify_path_rules_fast(norm, prematched, tag, 1, 86_400, ai, &net(label));
    (tier, rule.map(|rule| rule.id))
}

#[test]
fn restricted_path_only_hints_match_exact_historical_rule_set() {
    use std::collections::BTreeSet;

    let retired: Vec<_> = RULES
        .iter()
        .filter(|rule| is_restricted_path_only_proof(rule))
        .collect();
    assert_eq!(retired.len(), 9);
    let ids: BTreeSet<_> = retired.iter().map(|rule| rule.id).collect();
    let hints: BTreeSet<_> = retired.iter().map(|rule| rule.path_contains).collect();
    assert_eq!(
        ids,
        CASES.iter().map(|(_, id, _)| *id).collect::<BTreeSet<_>>()
    );
    assert_eq!(
        hints,
        RESTRICTED_PATH_ONLY_HINTS
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
    );
    assert_eq!(hints.len(), RESTRICTED_PATH_ONLY_HINTS.len());
}

#[test]
fn restricted_path_only_first_matches_remove_public_proof_and_never_substitute() {
    let strong = synthetic_ai(FolderClass::Cache, 0.999, 0.0);
    let veto = synthetic_ai(FolderClass::PersonalData, 0.0, 0.999);
    let mut checks = 0;
    for &(norm, id, disposition) in CASES {
        let historical = RebuildProof::match_rule_norm_with_retired(norm).unwrap();
        assert_eq!(historical.id, id);
        assert!(RebuildProof::match_rule_norm(norm).is_none());
        assert_eq!(
            restricted_path_only_disposition(norm, None),
            Some(disposition)
        );
        let expected = match disposition {
            RestrictedPathOnlyDisposition::Observe => VerdictTier::Review,
            RestrictedPathOnlyDisposition::Withhold => VerdictTier::ProtectedOrUnknown,
        };
        for (tag, ai, label, tier) in [
            (false, None, NetRefLabel::Unknown, expected),
            (false, Some(&strong), NetRefLabel::Unknown, expected),
            (true, Some(&strong), NetRefLabel::KnownCache, expected),
            (
                true,
                Some(&strong),
                NetRefLabel::KnownUserData,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                true,
                Some(&veto),
                NetRefLabel::KnownCache,
                VerdictTier::ProtectedOrUnknown,
            ),
        ] {
            assert_eq!(
                classified(norm, RebuildProof::match_rule_norm(norm), tag, ai, label),
                (tier, None),
                "{norm} {id}"
            );
            checks += 1;
        }
    }
    assert_eq!(checks, 45);
    println!("PATH_ONLY_POLICY first_matches=9 canonical_observations=2 withheld=7 cases={checks} no_public_rule=true no_rule_metadata=true");
}

#[test]
fn restricted_path_only_observation_requires_and_bounds_conventional_components() {
    let high = synthetic_ai(FolderClass::Cache, 0.999, 0.0);
    for norm in [
        r"h:\users\مستخدم\.javacpp\cache\retained-jar",
        r"g:\users\second\appdata\local\nuget\v3-cache\feed-a",
    ] {
        assert!(RebuildProof::match_rule_norm(norm).is_none());
        assert_eq!(
            restricted_path_only_disposition(norm, None),
            Some(RestrictedPathOnlyDisposition::Observe)
        );
        assert_eq!(
            classified(norm, None, true, Some(&high), NetRefLabel::KnownCache),
            (VerdictTier::Review, None)
        );
    }
    for norm in [
        r"g:\users\fixture\appdata\local\nuget\v3-cache-backup",
        r"g:\users\fixture\archive\appdata\local\nuget\v3-cache",
        r"g:\users\fixture\.javacpp\cachebackup",
        r"g:\users\fixture\archive\.javacpp\cache",
        r"g:\custom\.javacpp\cache",
        r"g:\users\fixture\.javacpp\cache\.",
        r"g:\users\fixture\.javacpp\cache\..",
        r"g:\users\fixture\.javacpp\cache\file:stream",
        r"g:\users\fixture\.javacpp\cache\con",
        r"g:\users\fixture\.javacpp\cache\file.",
        r"g:\users\fixture\.javacpp\cache\file ",
        r"g:\users\fixture\.javacpp\cache\\child",
        r"g:\users\\appdata\local\nuget\v3-cache",
        r"g:\users\fixture\.javacpp\cache\�",
    ] {
        assert!(
            RebuildProof::match_rule_norm_with_retired(norm)
                .is_some_and(is_restricted_path_only_proof),
            "{norm}"
        );
        assert!(RebuildProof::match_rule_norm(norm).is_none());
        assert_eq!(
            restricted_path_only_disposition(norm, None),
            Some(RestrictedPathOnlyDisposition::Withhold),
            "{norm}"
        );
        assert_eq!(
            classified(norm, None, true, Some(&high), NetRefLabel::KnownCache),
            (VerdictTier::ProtectedOrUnknown, None),
            "{norm}"
        );
    }
}

#[test]
fn restricted_path_only_stale_and_mismatched_evidence_refuse_before_callbacks() {
    let high = synthetic_ai(FolderClass::Cache, 0.999, 0.0);
    let unrelated = r"g:\users\fixture\appdata\local\d3dscache";
    let other = RebuildProof::match_rule_norm(unrelated).unwrap();
    for &(norm, id, _) in CASES {
        let old = RebuildProof::match_rule_norm_with_retired(norm).unwrap();
        assert_eq!(old.id, id);
        assert!(rule_requires_review(old));
        for (current, supplied) in [(norm, old), (unrelated, old), (norm, other)] {
            assert_eq!(
                classified(
                    current,
                    Some(supplied),
                    true,
                    Some(&high),
                    NetRefLabel::KnownCache
                ),
                (VerdictTier::ProtectedOrUnknown, None),
                "{current} {}",
                supplied.id
            );
            // Pure evidence predicate only: neither actual Guard nor tag IO
            // nor any ProvenSafeToken is constructed or exercised.
            assert!(!RebuildEvidence::Rule(supplied).matches_current_at(
                current,
                || panic!("stale restricted proof cannot check a guard"),
                || panic!("stale restricted proof cannot check a tag"),
            ));
        }
        assert!(!RebuildEvidence::Rule(old).matches_current(Some(old), || {
            panic!("stale restricted rule cannot use tag fallback")
        }));
    }
}

#[test]
fn restricted_path_only_preserves_original_earlier_unrelated_winners() {
    let strong = synthetic_ai(FolderClass::Cache, 0.999, 0.0);
    for (norm, expected_rule, expected_tier) in [
        (
            r"g:\users\fixture\appdata\local\temp\ordinary\appdata\local\nuget\v3-cache",
            "user_temp",
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\locallow\microsoft\cryptneturlcache\content\ordinary\appdata\local\spotify\data",
            "win_cryptnet_urlcache",
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache\cache_data",
            "chromium_cache_data",
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\local\d3dscache",
            "d3d_shadercache",
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\.cargo\registry\cache",
            "cargo_cache",
            VerdictTier::Review,
        ),
    ] {
        assert_eq!(restricted_path_only_disposition(norm, None), None);
        let rule = RebuildProof::match_rule_norm(norm).unwrap();
        assert_eq!(rule.id, expected_rule);
        assert_eq!(
            classified(norm, Some(rule), false, Some(&strong), NetRefLabel::Unknown),
            (expected_tier, Some(expected_rule)),
            "{norm}"
        );
    }
    let earlier_restricted =
        r"g:\users\fixture\appdata\local\yarn\cache\ordinary\.cargo\registry\cache";
    assert_eq!(
        RebuildProof::match_rule_norm_with_retired(earlier_restricted)
            .unwrap()
            .id,
        "yarn_cache"
    );
    assert!(RebuildProof::match_rule_norm(earlier_restricted).is_none());
    assert_eq!(
        classified(
            earlier_restricted,
            None,
            true,
            Some(&strong),
            NetRefLabel::KnownCache
        ),
        (VerdictTier::ProtectedOrUnknown, None)
    );
}

// Versioned current counterpart of the old pure same-rule evidence regression;
// prior exact source and outcomes remain on Stage38. The Chrome proof ID is
// now withdrawn, not substituted. No token or actual Guard is constructed.
#[test]
fn versioned_legacy_same_rule_reverification_refuses_retired_competitor() {
    let original =
        RebuildProof::match_rule_norm(r"g:\users\alice\appdata\local\d3dscache").unwrap();
    let changed_path = r"g:\users\alice\appdata\local\google\chrome\user data\default\cache";
    let changed = RebuildProof::match_rule_norm_with_retired(changed_path).unwrap();
    let aged =
        RebuildProof::match_rule_norm(r"g:\users\alice\appdata\local\crashdumps").unwrap();

    assert_ne!(original.id, changed.id);
    assert_eq!(changed.id, "chrome_cache");
    assert!(RebuildProof::match_rule_norm(changed_path).is_none());
    assert!(rule_requires_review(changed));
    assert!(aged.min_age_days > 0);

    let evidence = RebuildEvidence::Rule(original);
    assert!(evidence.matches_current(Some(original), || panic!("must not consult a tag")));
    assert!(!evidence.matches_current(Some(changed), || panic!("must not substitute a tag")));
    assert!(!evidence.matches_current(None, || panic!("must not fall back to a tag")));
    assert!(!RebuildEvidence::Rule(aged).matches_current(Some(aged), || None));
}
