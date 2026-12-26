//! Inert private evidence and shared negative predicate checks. No token,
//! runtime mint, filesystem guard, device, provider or executor is invoked.
use super::*;
use std::cell::Cell;

static STALE_EPIC: RebuildRule = RebuildRule {
    id: "epic_cef_webcache",
    owner: "Epic Games Launcher",
    path_contains: "\\epicgameslauncher\\saved\\webcache",
    reason_ar: "",
    reason_en: "stale fixture",
    min_age_days: 0,
};

#[test]
fn epic_retired_evidence_refuses_stale_id_and_no_fallback() {
    let evidence = RebuildEvidence::Rule(&STALE_EPIC);
    let unrelated =
        RebuildProof::match_rule_norm(r"m:\users\qa-inert\appdata\local\d3dscache").unwrap();
    let guard_calls = Cell::new(0);
    let tag_calls = Cell::new(0);
    let norms = [
        r"m:\users\qa-inert\appdata\local\epicgameslauncher\saved\webcache",
        r"n:\users\qa-inert\appdata\local\epicgameslauncher\saved\webcache_9933\qa-leaf\cache",
        r"p:\users\qa-inert\appdata\local\d3dscache",
    ];
    for norm in norms {
        assert!(!evidence.matches_current_at(
            norm,
            || {
                guard_calls.set(guard_calls.get() + 1);
                true
            },
            || {
                tag_calls.set(tag_calls.get() + 1);
                Some([0; 32])
            }
        ));
    }
    for rule in [Some(&STALE_EPIC), Some(unrelated), None] {
        assert!(!evidence.matches_current(rule, || {
            tag_calls.set(tag_calls.get() + 1);
            Some([0; 32])
        }));
    }
    assert_eq!(guard_calls.get(), 0);
    assert_eq!(tag_calls.get(), 0);
    assert!(rule_requires_review(&STALE_EPIC));
    assert!(!rule_requires_review(unrelated));
}

#[test]
fn epic_retired_first_match_preserves_prior_and_refuses_wrong_prematch() {
    let retired =
        r"m:\users\qa-inert\appdata\local\epicgameslauncher\saved\webcache_9998\qa-child\cache";
    let earlier = r"n:\users\qa-inert\appdata\local\qa-browser\gpucache\epicgameslauncher\saved\webcache\cache";
    let later = r"p:\users\qa-inert\appdata\local\epicgameslauncher\saved\webcache_4147\qa\saved\logs\cache";
    let unrelated =
        RebuildProof::match_rule_norm(r"m:\users\qa-inert\appdata\local\d3dscache").unwrap();
    let known_cache = NetRefVerdict {
        label: NetRefLabel::KnownCache,
        source: "synthetic".into(),
        from_live_query: false,
    };
    for norm in [retired, later] {
        assert_eq!(
            RebuildProof::match_rule_norm_with_retired(norm).map(|r| r.id),
            Some("epic_cef_webcache")
        );
        assert!(RebuildProof::match_rule_norm(norm).is_none());
        for supplied in [None, Some(&STALE_EPIC), Some(unrelated)] {
            assert!(RebuildProof::retired_epic_candidate(norm, supplied));
            for tag in [false, true] {
                let (tier, rule) = RebuildProof::classify_path_rules_fast(
                    norm,
                    supplied,
                    tag,
                    0,
                    0,
                    None,
                    &known_cache,
                );
                assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
                assert!(rule.is_none());
            }
        }
    }
    let matched = RebuildProof::match_rule_norm(earlier).unwrap();
    assert_eq!(matched.id, "chromium_gpucache");
    assert!(!RebuildProof::retired_epic_candidate(
        earlier,
        Some(matched)
    ));
    let (tier, rule) = RebuildProof::classify_path_rules_fast(
        earlier,
        Some(matched),
        false,
        0,
        0,
        None,
        &known_cache,
    );
    assert_eq!(tier, VerdictTier::Review);
    assert_eq!(rule.map(|r| r.id), Some("chromium_gpucache"));
    // An explicitly stale Epic prematch must still refuse, not substitute the
    // current earlier Review rule.
    let (tier, rule) = RebuildProof::classify_path_rules_fast(
        earlier,
        Some(&STALE_EPIC),
        false,
        0,
        0,
        None,
        &known_cache,
    );
    assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
    assert!(rule.is_none());
}
