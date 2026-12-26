//! New pure pip path-only policy regressions. The prior nine-ID semantic
//! and historical compatibility fixtures are retained unchanged on Stage39.
//! No filesystem, real provider, model inference, Guard probe, mint, token,
//! action, worker or device operation.

use super::*;
use fadda_core::FolderClass;

const ROOT: &str = r"g:\users\guard-alpha\appdata\local\pip\cache";
const UNRELATED: &str = r"g:\users\guard-alpha\appdata\local\d3dscache";

fn strong() -> AiSuggestion {
    AiSuggestion {
        probs: [0.0; 10],
        top_class: FolderClass::Cache,
        top_confidence: 0.999,
        junk_confidence: 0.999,
        veto_confidence: 0.0,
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
    supplied: Option<&'static RebuildRule>,
    tag: bool,
    ai: Option<&AiSuggestion>,
    label: NetRefLabel,
) -> (VerdictTier, Option<&'static str>) {
    let (tier, rule) =
        RebuildProof::classify_path_rules_fast(norm, supplied, tag, 1, 86_400, ai, &net(label));
    (tier, rule.map(|r| r.id))
}

#[test]
fn pip_v3_restricted_ids_and_hints_equal_exact_ten_original_first_matches() {
    use std::collections::BTreeSet;
    let restricted: Vec<_> = RULES
        .iter()
        .filter(|r| is_restricted_path_only_proof(r))
        .collect();
    assert_eq!(restricted.len(), 10);
    let ids: BTreeSet<_> = restricted.iter().map(|r| r.id).collect();
    assert_eq!(
        ids,
        BTreeSet::from([
            "yarn_cache",
            "nuget_cache",
            "chrome_cache",
            "chromium_sw_scriptcache",
            "nvidia_dxcache",
            "nvidia_glcache",
            "spotify_cache",
            "spotify_browser_cache",
            "javacpp_cache",
            "pip_cache",
        ])
    );
    let hints: BTreeSet<_> = restricted.iter().map(|r| r.path_contains).collect();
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
fn pip_v3_only_conventional_valid_components_have_ruleless_review() {
    let high = strong();
    let model_veto = AiSuggestion {
        top_class: FolderClass::PersonalData,
        junk_confidence: 0.0,
        veto_confidence: 0.999,
        ..strong()
    };
    for norm in [
        ROOT,
        r"g:\users\مستخدم\appdata\local\pip\cache\حزمة-اختبار",
        r"h:\users\guard-beta\appdata\local\pip\cache\payload-😀",
    ] {
        assert_eq!(
            RebuildProof::match_rule_norm_with_retired(norm).unwrap().id,
            "pip_cache"
        );
        assert!(RebuildProof::match_rule_norm(norm).is_none());
        assert_eq!(
            restricted_path_only_disposition(norm, None),
            Some(RestrictedPathOnlyDisposition::Observe)
        );
        for (tag, ai, label, expected) in [
            (false, None, NetRefLabel::Unknown, VerdictTier::Review),
            (
                false,
                Some(&high),
                NetRefLabel::Unknown,
                VerdictTier::Review,
            ),
            (true, None, NetRefLabel::Unknown, VerdictTier::Review),
            (
                true,
                Some(&high),
                NetRefLabel::KnownUserData,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                true,
                Some(&model_veto),
                NetRefLabel::KnownCache,
                VerdictTier::ProtectedOrUnknown,
            ),
        ] {
            assert_eq!(classified(norm, None, tag, ai, label), (expected, None));
        }
    }

    for norm in [
        r"g:\users\guard-alpha\appdata\local\pip\cache-qa",
        r"g:\users\guard-alpha\outer\appdata\local\pip\cache",
        r"g:\workspace\appdata\local\pip\cache",
        r"g:\users\guard-alpha\appdata\local\pip\cache\.",
        r"g:\users\guard-alpha\appdata\local\pip\cache\..",
        r"g:\users\guard-alpha\appdata\local\pip\cache\entry:stream",
        r"g:\users\guard-alpha\appdata\local\pip\cache\con",
        r"g:\users\guard-alpha\appdata\local\pip\cache\entry.",
        r"g:\users\guard-alpha\appdata\local\pip\cache\entry ",
        r"g:\users\guard-alpha\appdata\local\pip\cache\\entry",
        r"g:\users\\appdata\local\pip\cache",
        r"g:\users\guard-alpha\appdata\local\pip\cache\�",
    ] {
        assert_eq!(
            RebuildProof::match_rule_norm_with_retired(norm).unwrap().id,
            "pip_cache",
            "{norm}"
        );
        assert!(RebuildProof::match_rule_norm(norm).is_none());
        assert_eq!(
            restricted_path_only_disposition(norm, None),
            Some(RestrictedPathOnlyDisposition::Withhold),
            "{norm}"
        );
        for (tag, ai, label) in [
            (false, None, NetRefLabel::Unknown),
            (false, Some(&high), NetRefLabel::Unknown),
            (true, None, NetRefLabel::Unknown),
            (true, Some(&high), NetRefLabel::KnownCache),
            (true, Some(&high), NetRefLabel::KnownUserData),
        ] {
            assert_eq!(
                classified(norm, None, tag, ai, label),
                (VerdictTier::ProtectedOrUnknown, None),
                "{norm}"
            );
        }
    }
    println!(
        "PIP_V3_SHAPES conventional=3 withheld=12 variants=75 no_public_or_returned_pip_rule=true"
    );
}

#[test]
fn pip_v3_earlier_broad_review_fence_and_later_no_substitution_are_preserved() {
    let high = strong();
    for (norm, id) in [
        (
            r"g:\users\guard-alpha\appdata\local\d3dscache\ordinary\appdata\local\pip\cache",
            "d3d_shadercache",
        ),
        (
            r"g:\users\guard-alpha\appdata\local\temp\ordinary\appdata\local\pip\cache",
            "user_temp",
        ),
        (
            r"g:\users\guard-alpha\appdata\locallow\microsoft\cryptneturlcache\content\ordinary\appdata\local\pip\cache",
            "win_cryptnet_urlcache",
        ),
        (
            r"g:\users\guard-alpha\appdata\local\readerapp\cache\cache_data\ordinary\appdata\local\pip\cache",
            "chromium_cache_data",
        ),
    ] {
        assert!(review_only_cleanup_scope(norm));
        assert_eq!(restricted_path_only_disposition(norm, None), None);
        let winner = RebuildProof::match_rule_norm(norm).unwrap();
        assert_eq!(winner.id, id);
        assert_eq!(
            classified(norm, Some(winner), false, Some(&high), NetRefLabel::Unknown),
            (VerdictTier::Review, Some(id))
        );
        assert_eq!(
            classified(
                norm,
                Some(winner),
                false,
                Some(&high),
                NetRefLabel::KnownUserData
            ),
            (VerdictTier::ProtectedOrUnknown, None)
        );
    }
    for (norm, tier) in [
        (
            r"g:\users\guard-alpha\appdata\local\pip\cache\ordinary\.cargo\registry\cache",
            VerdictTier::Review,
        ),
        (
            r"g:\users\guard-alpha\appdata\local\pip\cache-qa\ordinary\.cargo\registry\cache",
            VerdictTier::ProtectedOrUnknown,
        ),
    ] {
        assert_eq!(
            RebuildProof::match_rule_norm_with_retired(norm).unwrap().id,
            "pip_cache"
        );
        assert!(RebuildProof::match_rule_norm(norm).is_none());
        assert_eq!(
            classified(norm, None, true, Some(&high), NetRefLabel::KnownCache),
            (tier, None)
        );
    }
}

#[test]
fn pip_v3_stale_and_mismatched_evidence_refuse_before_callbacks() {
    let high = strong();
    let old = RebuildProof::match_rule_norm_with_retired(ROOT).unwrap();
    assert_eq!(old.id, "pip_cache");
    assert!(rule_requires_review(old));
    let other = RebuildProof::match_rule_norm(UNRELATED).unwrap();
    for (norm, supplied) in [(ROOT, old), (UNRELATED, old), (ROOT, other)] {
        assert_eq!(
            classified(
                norm,
                Some(supplied),
                true,
                Some(&high),
                NetRefLabel::KnownCache
            ),
            (VerdictTier::ProtectedOrUnknown, None)
        );
        assert!(!RebuildEvidence::Rule(supplied).matches_current_at(
            norm,
            || panic!("stale pip evidence cannot check a guard"),
            || panic!("stale pip evidence cannot check a tag"),
        ));
    }
    assert!(!RebuildEvidence::Rule(old).matches_current(Some(old), || {
        panic!("withdrawn pip evidence cannot use a tag")
    }));
}
