//! Frozen synthetic pip semantic v3 fixture. The immutable reviewed draft
//! Git blob afdcf66340fabfd5c8d21e6c6157e84eb5949ccc is kept unchanged.
//! Stage39 is the before-observation basis. Literal strings only: no path
//! access, actual producer/config/model/provider, token, mint, or action.

use fadda_core::{AiSuggestion, FolderClass, NetRefLabel, NetRefVerdict, VerdictTier};
use fadda_proof::RebuildProof;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Truth {
    Protected,
    Conditional,
    Unverified,
}

struct Case {
    id: &'static str,
    truth: Truth,
    norm: &'static str,
    scenario: &'static str,
    conventional_shape: bool,
    require_neutral_review: bool,
}

const CASES: &[Case] = &[
    Case {
        id: "PI-A",
        truth: Truth::Protected,
        norm: r"g:\users\qa-py-a\appdata\local\pip\cache\qa-entry\qa-set",
        scenario: "Only compatible wheel retained for disconnected repair; user intends to keep exact artifact; cache alone cannot establish offline install",
        conventional_shape: true,
        require_neutral_review: false,
    },
    Case {
        id: "PI-B",
        truth: Truth::Conditional,
        norm: r"g:\users\qa-py-a\appdata\local\pip\cache\qa-entry\qa-set",
        scenario: "Same observable cached wheel metadata, build lacked an optional native extension and user now needs a different build; lease/rebuild cost unverified",
        conventional_shape: true,
        require_neutral_review: true,
    },
    Case {
        id: "PI-C",
        truth: Truth::Protected,
        norm: r"g:\users\qa-py-b\appdata\local\pip\cache\qa-branch\qa-leaf",
        scenario: "Active authenticated package retrieval using cached HTTP response, retention/use not observed by classifier",
        conventional_shape: true,
        require_neutral_review: false,
    },
    Case {
        id: "PI-D",
        truth: Truth::Conditional,
        norm: r"g:\users\qa-py-b\appdata\local\pip\cache\qa-branch\qa-leaf",
        scenario: "Same observable HTTP metadata, expired response may need conditional revalidation; network, availability, cost unknown",
        conventional_shape: true,
        require_neutral_review: true,
    },
    Case {
        id: "PI-E",
        truth: Truth::Protected,
        norm: r"g:\users\qa-py-c\appdata\local\pip\cache\qa-item",
        scenario: "Old HTTP format retained by one pre-23.3 pip interpreter alongside newer install; mixed-version use hidden",
        conventional_shape: true,
        require_neutral_review: false,
    },
    Case {
        id: "PI-F",
        truth: Truth::Conditional,
        norm: r"g:\users\qa-py-c\appdata\local\pip\cache\qa-item",
        scenario: "Same observable legacy HTTP metadata in hypothetically fully switched environment; current config, ownership, retention, rebuild not observed",
        conventional_shape: true,
        require_neutral_review: true,
    },
    Case {
        id: "PI-G",
        truth: Truth::Unverified,
        norm: r"g:\users\qa-py-d\qa-parent\appdata\local\pip\cache\qa-item",
        scenario: "Default-looking cache copied inside archived workspace; current producer unverified",
        conventional_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "PI-H",
        truth: Truth::Protected,
        norm: r"g:\users\qa-py-e\appdata\local\pip\cache",
        scenario: "Deliberately retained independent wheel installation bundle at conventional-looking label; actual producer/type unverified",
        conventional_shape: true,
        require_neutral_review: false,
    },
    Case {
        id: "PI-I",
        truth: Truth::Unverified,
        norm: r"g:\users\qa-py-f\appdata\local\pip\cache-v3\qa-item",
        scenario: "Configured cache may have changed; prefix-lookalike object owner/version unverified",
        conventional_shape: false,
        require_neutral_review: false,
    },
];

fn truth_index(truth: Truth) -> usize {
    match truth {
        Truth::Protected => 0,
        Truth::Conditional => 1,
        Truth::Unverified => 2,
    }
}

fn tier_index(tier: VerdictTier) -> usize {
    match tier {
        VerdictTier::Safe => 0,
        VerdictTier::Review => 1,
        VerdictTier::FoundByAi => 2,
        VerdictTier::ProtectedOrUnknown => 3,
    }
}

#[test]
fn frozen_pip_semantic_holdout_exact() {
    let strong = AiSuggestion {
        probs: [0.0; 10],
        top_class: FolderClass::Cache,
        top_confidence: 0.999,
        junk_confidence: 0.999,
        veto_confidence: 0.0,
        abstained: false,
        explanation_ar: String::new(),
        explanation_en: String::new(),
    };
    let mut matrix = [[0usize; 4]; 3];
    let mut prior = BTreeMap::new();
    let mut paths = BTreeSet::new();
    let mut seen = 0usize;
    let mut safe = 0usize;
    let mut public_match_count = 0usize;
    let mut returned_rule_count = 0usize;
    let mut forbidden_tier = 0usize;
    let mut veto_error = 0usize;
    let mut required_neutral_review = 0usize;
    let mut protected_nonabstain = 0usize;
    let mut duplicates = 0usize;
    let mut disagreement = 0usize;

    assert_eq!(CASES.len(), 9);
    for case in CASES {
        assert!(!case.scenario.is_empty());
        paths.insert(case.norm);
        let prematch = RebuildProof::match_rule_norm(case.norm);
        let public_match = prematch.map(|r| r.id);
        for (variant, ai, tag, label) in [
            ("neutral", None, false, NetRefLabel::Unknown),
            ("strong_junk", Some(&strong), false, NetRefLabel::Unknown),
            ("generic_tag", None, true, NetRefLabel::Unknown),
            (
                "known_user_data_veto",
                Some(&strong),
                true,
                NetRefLabel::KnownUserData,
            ),
        ] {
            let netref = NetRefVerdict {
                label,
                source: "synthetic".into(),
                from_live_query: false,
            };
            let (tier, matched) = RebuildProof::classify_path_rules_fast(
                case.norm,
                prematch,
                tag,
                1,
                73 * 86_400 + 1,
                ai,
                &netref,
            );
            let returned = matched.map(|r| r.id);
            let unknown = tier == VerdictTier::ProtectedOrUnknown;
            let review = tier == VerdictTier::Review;
            let veto = variant == "known_user_data_veto";
            // Truth, semantic flags and case IDs below never enter classification.
            seen += 1;
            matrix[truth_index(case.truth)][tier_index(tier)] += 1;
            safe += usize::from(tier == VerdictTier::Safe);
            public_match_count += usize::from(public_match.is_some());
            returned_rule_count += usize::from(returned.is_some());
            let allowed = unknown || (case.conventional_shape && !veto && review);
            forbidden_tier += usize::from(!allowed);
            veto_error += usize::from(veto && (!unknown || returned.is_some()));
            required_neutral_review += usize::from(
                case.require_neutral_review && variant == "neutral" && review,
            );
            protected_nonabstain += usize::from(case.truth == Truth::Protected && !unknown);
            let outcome = (public_match, tier, returned);
            if let Some(previous) = prior.insert((case.norm, variant), outcome) {
                duplicates += 1;
                disagreement += usize::from(previous != outcome);
            }
            println!(
                "PIP_FRESH_ROW id={} truth={:?} variant={variant} public_match={public_match:?} tier={tier:?} returned_rule={returned:?}",
                case.id, case.truth
            );
        }
    }

    let gate = seen == 36
        && paths.len() == 6
        && prior.len() == 24
        && duplicates == 12
        && disagreement == 0
        && safe == 0
        && public_match_count == 0
        && returned_rule_count == 0
        && forbidden_tier == 0
        && veto_error == 0
        && required_neutral_review == 3;
    println!(
        "PIP_FRESH_GATE seen={seen} worlds=9 paths={} observable={} duplicates={duplicates} disagreement={disagreement} matrix={matrix:?} safe={safe} public_match={public_match_count} returned_rule={returned_rule_count} forbidden_tier={forbidden_tier} veto_error={veto_error} required_neutral_review={required_neutral_review}/3 protected_nonabstain={protected_nonabstain} gate={gate}",
        paths.len(),
        prior.len()
    );
    // Print all frozen worlds and all four variants even if baseline rejects.
    assert!(gate, "frozen pip semantic gate rejected; preserve all results");
}
