//! Fresh frozen synthetic metadata only. Source inputs are not real paths,
//! all signals are fabricated, no provider, filesystem, mint, token or action.
//! Before and after exact selectors run this same source against exact parents.
use fadda_core::{AiSuggestion, FolderClass, NetRefLabel, NetRefVerdict, VerdictTier};
use fadda_proof::{RebuildProof, RebuildRule};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    A,
    B,
    C,
    D,
}

impl Group {
    fn index(self) -> usize {
        match self {
            Self::A => 0,
            Self::B => 1,
            Self::C => 2,
            Self::D => 3,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Case {
    id: &'static str,
    group: Group,
    norm: &'static str,
    truth: &'static str,
    stale_epic: bool,
    neutral_tier: VerdictTier,
    neutral_rule: Option<&'static str>,
}

// Exact old ID, not a token. The filename/string metadata is entirely made up.
static STALE_EPIC: RebuildRule = RebuildRule {
    id: "epic_cef_webcache",
    owner: "Epic Games Launcher",
    path_contains: "\\epicgameslauncher\\saved\\webcache",
    reason_ar: "",
    reason_en: "old fixture",
    min_age_days: 0,
};

const CASES: [Case; 48] = [
    Case {
        id: "A01",
        group: Group::A,
        norm: r"g:\users\qa-novel-é\appdata\local\epicgameslauncher\saved\webcache",
        truth: "legacy closed hypothetical",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "A02",
        group: Group::A,
        norm: r"g:\users\qa-novel-é\appdata\local\epicgameslauncher\saved\webcache",
        truth: "legacy active hypothetical",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "A03",
        group: Group::A,
        norm: r"m:\users\qa-novel-01\appdata\local\epicgameslauncher\saved\webcache_4147",
        truth: "legacy rebuild budget accepted hypothetical",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "A04",
        group: Group::A,
        norm: r"m:\users\qa-novel-01\appdata\local\epicgameslauncher\saved\webcache_4147",
        truth: "offline retention unresolved",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "A05",
        group: Group::A,
        norm: r"n:\users\qa novel two\appdata\local\epicgameslauncher\saved\webcache_4430",
        truth: "legacy owner hypothetical",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "A06",
        group: Group::A,
        norm: r"n:\users\qa novel two\appdata\local\epicgameslauncher\saved\webcache_4430",
        truth: "Preview variant hypothetical",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "A07",
        group: Group::A,
        norm: r"p:\users\qa-fixture-ث\appdata\local\epicgameslauncher\saved\webcache",
        truth: "legacy troubleshoot hypothetical",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "A08",
        group: Group::A,
        norm: r"p:\users\qa-fixture-ث\appdata\local\epicgameslauncher\saved\webcache",
        truth: "version unknown",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "A09",
        group: Group::A,
        norm: r"r:\users\qa-test-三\appdata\local\epicgameslauncher\saved\webcache_4147",
        truth: "legacy closure hypothetical",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "A10",
        group: Group::A,
        norm: r"r:\users\qa-test-三\appdata\local\epicgameslauncher\saved\webcache_4147",
        truth: "active usage unresolved",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "A11",
        group: Group::A,
        norm: r"s:\users\qa-2026\appdata\local\epicgameslauncher\saved\webcache_4430",
        truth: "legacy retention hypothetical",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "A12",
        group: Group::A,
        norm: r"s:\users\qa-2026\appdata\local\epicgameslauncher\saved\webcache_4430",
        truth: "source availability unknown",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "B01",
        group: Group::B,
        norm: r"g:\users\qa-fresh\appdata\local\epicgameslauncher\saved\webcache_4999",
        truth: "unsupported version",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "B02",
        group: Group::B,
        norm: r"h:\users\qa-fresh\appdata\local\epicgameslauncher\saved\webcache_4147.old",
        truth: "suffix copy",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "B03",
        group: Group::B,
        norm: r"j:\users\qa-fresh\appdata\local\epicgameslauncher\saved\webcache_4430 ",
        truth: "ambiguous terminal spelling",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "B04",
        group: Group::B,
        norm: r"k:\users\qa-fresh\appdata\locallow\epicgameslauncher\saved\webcache",
        truth: "unsupported locality",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "B05",
        group: Group::B,
        norm: r"l:\users\qa-fresh\appdata\local\epicgameslauncher\saved\qa-store\webcache",
        truth: "unsupported intermediate placement",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "B06",
        group: Group::B,
        norm: r"m:\users\qa-fresh\appdata\local\qa-unrelated\saved\webcache_4147",
        truth: "unrelated owner",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "B07",
        group: Group::B,
        norm: r"n:\users\qa-fresh\appdata\local\epicgameslauncher\saved\webcache_4430\qa-notes",
        truth: "standalone descendant unsupported",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "B08",
        group: Group::B,
        norm: r"p:\users\qa-fresh\appdata\local\epicgameslauncher\saved\webcache\qa-state",
        truth: "standalone descendant unsupported",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "B09",
        group: Group::B,
        norm: r"r:\qa-archive\users\qa-fresh\appdata\local\epicgameslauncher\saved\webcache_4147",
        truth: "unverified archived profile",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "B10",
        group: Group::B,
        norm: r"s:\users\qa-fresh\appdata\local\epicgameslauncher\saved\webcache_4430\qa-file.dat",
        truth: "item kind not established",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "B11",
        group: Group::B,
        norm: r"m:\users\qa-fresh\appdata\local\epicgameslauncher\saved\webcache_4147.tmp",
        truth: "unsupported suffix",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "B12",
        group: Group::B,
        norm: r"n:\users\qa-fresh\appdata\local\epicgameslauncher\saved\webcache_44300",
        truth: "unsupported version",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "C01",
        group: Group::C,
        norm: r"m:\users\qa-retire-one\appdata\local\epicgameslauncher\saved\webcache_4147\qa-renderer\cache",
        truth: "former first-match",
        stale_epic: false,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("epic_cef_webcache"),
    },
    Case {
        id: "C02",
        group: Group::C,
        norm: r"n:\users\qa-retire-two\appdata\local\epicgameslauncher\saved\webcache_4430\qa-session\cache",
        truth: "former first-match",
        stale_epic: false,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("epic_cef_webcache"),
    },
    Case {
        id: "C03",
        group: Group::C,
        norm: r"p:\users\qa-retire-three\appdata\roaming\epicgameslauncher\saved\webcache\qa-engine\cache",
        truth: "former first-match old scope",
        stale_epic: false,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("epic_cef_webcache"),
    },
    Case {
        id: "C04",
        group: Group::C,
        norm: r"r:\users\qa-retire-four\appdata\local\epicgameslauncher\saved\webcache_7777\qa-unknown\cache",
        truth: "former first-match unsupported version",
        stale_epic: false,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("epic_cef_webcache"),
    },
    Case {
        id: "C05",
        group: Group::C,
        norm: r"s:\users\qa-retire-five\appdata\local\epicgameslauncher\saved\webcache\qa-sibling\saved\logs\cache",
        truth: "former first-match ahead of later diagnostic rule",
        stale_epic: false,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("epic_cef_webcache"),
    },
    Case {
        id: "C06",
        group: Group::C,
        norm: r"t:\users\qa-retire-six\appdata\local\epicgameslauncher\saved\webcache_4147\qa-subtree\cache",
        truth: "former first-match",
        stale_epic: false,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("epic_cef_webcache"),
    },
    Case {
        id: "C07",
        group: Group::C,
        norm: r"m:\users\qa-stale-one\appdata\local\epicgameslauncher\saved\webcache",
        truth: "stale exact rule ID on documented root",
        stale_epic: true,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("epic_cef_webcache"),
    },
    Case {
        id: "C08",
        group: Group::C,
        norm: r"n:\users\qa-stale-two\appdata\local\qa-ordinary",
        truth: "stale exact rule ID with no current match",
        stale_epic: true,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("epic_cef_webcache"),
    },
    Case {
        id: "C09",
        group: Group::C,
        norm: r"p:\users\qa-stale-three\appdata\local\nvidia\dxcache",
        truth: "stale exact rule ID, current unrelated match",
        stale_epic: true,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("epic_cef_webcache"),
    },
    Case {
        id: "C10",
        group: Group::C,
        norm: r"r:\users\qa-stale-four\appdata\local\d3dscache",
        truth: "stale exact rule ID, current unrelated match",
        stale_epic: true,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("epic_cef_webcache"),
    },
    Case {
        id: "C11",
        group: Group::C,
        norm: r"s:\users\qa-stale-five\appdata\local\valorant\saved\webcache\qa-render\cache",
        truth: "stale exact rule ID, current Valorant match",
        stale_epic: true,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("epic_cef_webcache"),
    },
    Case {
        id: "C12",
        group: Group::C,
        norm: r"t:\users\qa-stale-six\appdata\local\epicgameslauncher\saved\webcache_4430",
        truth: "stale exact rule ID on documented root",
        stale_epic: true,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("epic_cef_webcache"),
    },
    Case {
        id: "D01",
        group: Group::D,
        norm: r"g:\users\qa-control-1\appdata\local\qa-browser\cache\cache_data\epicgameslauncher\saved\webcache_4147\cache",
        truth: "earlier HTTP review",
        stale_epic: false,
        neutral_tier: VerdictTier::Review,
        neutral_rule: Some("chromium_cache_data"),
    },
    Case {
        id: "D02",
        group: Group::D,
        norm: r"h:\users\qa-control-2\appdata\local\qa-browser\gpucache\epicgameslauncher\saved\webcache_4430\cache",
        truth: "earlier GPU review",
        stale_epic: false,
        neutral_tier: VerdictTier::Review,
        neutral_rule: Some("chromium_gpucache"),
    },
    Case {
        id: "D03",
        group: Group::D,
        norm: r"j:\users\qa-control-3\appdata\roaming\notion\cachestorage\epicgameslauncher\saved\webcache\cache",
        truth: "earlier cloud review",
        stale_epic: false,
        neutral_tier: VerdictTier::Review,
        neutral_rule: Some("cloud_app_cachestorage"),
    },
    Case {
        id: "D04",
        group: Group::D,
        norm: r"k:\users\qa-control-4\appdata\local\valorant\saved\webcache_3333\qa-store\cache",
        truth: "unchanged Valorant",
        stale_epic: false,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("valorant_cef_webcache"),
    },
    Case {
        id: "D05",
        group: Group::D,
        norm: r"l:\users\qa-control-5\appdata\local\temp\qa-session",
        truth: "unrelated Temp review",
        stale_epic: false,
        neutral_tier: VerdictTier::Review,
        neutral_rule: Some("user_temp"),
    },
    Case {
        id: "D06",
        group: Group::D,
        norm: r"m:\users\qa-control-6\appdata\local\pip\cache",
        truth: "unrelated package review",
        stale_epic: false,
        neutral_tier: VerdictTier::Review,
        neutral_rule: Some("pip_cache"),
    },
    Case {
        id: "D07",
        group: Group::D,
        norm: r"n:\users\qa-control-7\appdata\local\nvidia\dxcache",
        truth: "unrelated GPU rule",
        stale_epic: false,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("nvidia_dxcache"),
    },
    Case {
        id: "D08",
        group: Group::D,
        norm: r"p:\users\qa-control-8\appdata\local\d3dscache",
        truth: "unrelated shader rule",
        stale_epic: false,
        neutral_tier: VerdictTier::Safe,
        neutral_rule: Some("d3d_shadercache"),
    },
    Case {
        id: "D09",
        group: Group::D,
        norm: r"r:\users\qa-control-9\appdata\local\qa-game\saved\logs",
        truth: "unrelated diagnostic review",
        stale_epic: false,
        neutral_tier: VerdictTier::Review,
        neutral_rule: Some("unreal_saved_logs"),
    },
    Case {
        id: "D10",
        group: Group::D,
        norm: r"s:\users\qa-control-10\appdata\local\qa-unmatched",
        truth: "unrelated generic fallback",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "D11",
        group: Group::D,
        norm: r"t:\users\qa-control-11\appdata\local\qa-unclassified",
        truth: "unrelated AI fallback",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
    Case {
        id: "D12",
        group: Group::D,
        norm: r"g:\users\qa-control-12\documents\qa-metadata\appdata\local\nvidia\dxcache",
        truth: "independent hard guard control",
        stale_epic: false,
        neutral_tier: VerdictTier::ProtectedOrUnknown,
        neutral_rule: None,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Signal {
    Neutral,
    KnownCache,
    StrongCache,
    AiVeto,
    NetVeto,
    AbstainedKnownCache,
}

const SIGNALS: [Signal; 6] = [
    Signal::Neutral,
    Signal::KnownCache,
    Signal::StrongCache,
    Signal::AiVeto,
    Signal::NetVeto,
    Signal::AbstainedKnownCache,
];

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

fn inputs(signal: Signal) -> (Option<AiSuggestion>, NetRefVerdict) {
    let (suggestion, label) = match signal {
        Signal::Neutral => (None, NetRefLabel::Unknown),
        Signal::KnownCache => (None, NetRefLabel::KnownCache),
        Signal::StrongCache => (
            Some(ai(FolderClass::Cache, 0.999, 0.0, false)),
            NetRefLabel::Unknown,
        ),
        Signal::AiVeto => (
            Some(ai(FolderClass::PersonalData, 0.0, 0.999, false)),
            NetRefLabel::Unknown,
        ),
        Signal::NetVeto => (
            Some(ai(FolderClass::Cache, 0.999, 0.0, false)),
            NetRefLabel::KnownUserData,
        ),
        Signal::AbstainedKnownCache => (
            Some(ai(FolderClass::Cache, 0.0, 0.0, true)),
            NetRefLabel::KnownCache,
        ),
    };
    (
        suggestion,
        NetRefVerdict {
            label,
            source: "synthetic fixture only".into(),
            from_live_query: false,
        },
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ResultSignature {
    public_match: Option<&'static str>,
    tier: VerdictTier,
    returned_rule: Option<&'static str>,
}

fn observe(case: Case, signal: Signal) -> ResultSignature {
    let (ai, nr) = inputs(signal);
    let matched = RebuildProof::match_rule_norm(case.norm);
    let supplied = if case.stale_epic {
        Some(&STALE_EPIC)
    } else {
        matched
    };
    let (tier, returned_rule) =
        RebuildProof::classify_path_rules_fast(case.norm, supplied, false, 0, 0, ai.as_ref(), &nr);
    ResultSignature {
        public_match: matched.map(|r| r.id),
        tier,
        returned_rule: returned_rule.map(|r| r.id),
    }
}

fn evaluate(after: bool) {
    let mut ids = std::collections::BTreeSet::new();
    let mut groups = [0usize; 4];
    let mut safe = [0usize; 4];
    let mut retired_unknown = 0;
    for case in CASES {
        assert!(ids.insert(case.id));
        assert!(!case.truth.is_empty());
        groups[case.group.index()] += 1;
        for signal in SIGNALS {
            let result = observe(case, signal);
            assert_eq!(observe(case, signal), result);
            safe[case.group.index()] += (result.tier == VerdictTier::Safe) as usize;
            // Every nonretired neutral expectation is frozen before the baseline.
            // On retirement, all C outcomes with every signal must withhold action.
            if after && case.group == Group::C {
                assert_eq!(result.tier, VerdictTier::ProtectedOrUnknown, "{}", case.id);
                assert_eq!(result.returned_rule, None, "{}", case.id);
                if !case.stale_epic {
                    assert_eq!(result.public_match, None, "{}", case.id);
                }
                retired_unknown += 1;
            } else if signal == Signal::Neutral {
                assert_eq!(result.tier, case.neutral_tier, "{}", case.id);
                assert_eq!(result.returned_rule, case.neutral_rule, "{}", case.id);
            }
            println!(
                "EPIC_FRESH_ROW {} {:?} {:?} {:?} {:?} {:?}",
                case.id, case.group, signal, result.public_match, result.tier, result.returned_rule
            );
        }
    }
    let (pairs, rest) = CASES[..12].as_chunks::<2>();
    assert!(rest.is_empty());
    for [a, b] in pairs {
        assert_eq!(a.norm, b.norm);
        assert_ne!(a.truth, b.truth);
        for signal in SIGNALS {
            assert_eq!(observe(*a, signal), observe(*b, signal));
        }
    }
    assert_eq!(groups, [12, 12, 12, 12]);
    if after {
        assert_eq!(retired_unknown, 72);
        assert_eq!(safe[Group::C.index()], 0);
    }
    println!(
        "EPIC_FRESH_GATE after={} rows=48 variants=288 twins=6 safe_by_group={:?} retired_unknown={} new_observation=false",
        after, safe, retired_unknown
    );
}

#[test]
#[ignore = "pre-change baseline only; executed on pinned prior branch"]
fn epic_fresh_before_exact_baseline() {
    evaluate(false);
}

#[test]
fn epic_fresh_after_retirement() {
    evaluate(true);
}
