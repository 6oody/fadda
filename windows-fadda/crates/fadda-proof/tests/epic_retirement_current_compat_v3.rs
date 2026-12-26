//! V3 prospective Epic compatibility: prior original 288 raw signatures
//! are retained; old 18 NVIDIA deltas plus six D06 pip exposure deltas.
//! Historical V2 results remain unchanged. Not a fresh holdout; pure only.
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

const LEGACY_ROWS: &str = r#"EPIC_FRESH_ROW A01 A Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW A01 A KnownCache None Review None
EPIC_FRESH_ROW A01 A StrongCache None FoundByAi None
EPIC_FRESH_ROW A01 A AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A01 A NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A01 A AbstainedKnownCache None Review None
EPIC_FRESH_ROW A02 A Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW A02 A KnownCache None Review None
EPIC_FRESH_ROW A02 A StrongCache None FoundByAi None
EPIC_FRESH_ROW A02 A AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A02 A NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A02 A AbstainedKnownCache None Review None
EPIC_FRESH_ROW A03 A Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW A03 A KnownCache None Review None
EPIC_FRESH_ROW A03 A StrongCache None FoundByAi None
EPIC_FRESH_ROW A03 A AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A03 A NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A03 A AbstainedKnownCache None Review None
EPIC_FRESH_ROW A04 A Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW A04 A KnownCache None Review None
EPIC_FRESH_ROW A04 A StrongCache None FoundByAi None
EPIC_FRESH_ROW A04 A AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A04 A NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A04 A AbstainedKnownCache None Review None
EPIC_FRESH_ROW A05 A Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW A05 A KnownCache None Review None
EPIC_FRESH_ROW A05 A StrongCache None FoundByAi None
EPIC_FRESH_ROW A05 A AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A05 A NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A05 A AbstainedKnownCache None Review None
EPIC_FRESH_ROW A06 A Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW A06 A KnownCache None Review None
EPIC_FRESH_ROW A06 A StrongCache None FoundByAi None
EPIC_FRESH_ROW A06 A AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A06 A NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A06 A AbstainedKnownCache None Review None
EPIC_FRESH_ROW A07 A Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW A07 A KnownCache None Review None
EPIC_FRESH_ROW A07 A StrongCache None FoundByAi None
EPIC_FRESH_ROW A07 A AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A07 A NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A07 A AbstainedKnownCache None Review None
EPIC_FRESH_ROW A08 A Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW A08 A KnownCache None Review None
EPIC_FRESH_ROW A08 A StrongCache None FoundByAi None
EPIC_FRESH_ROW A08 A AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A08 A NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A08 A AbstainedKnownCache None Review None
EPIC_FRESH_ROW A09 A Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW A09 A KnownCache None Review None
EPIC_FRESH_ROW A09 A StrongCache None FoundByAi None
EPIC_FRESH_ROW A09 A AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A09 A NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A09 A AbstainedKnownCache None Review None
EPIC_FRESH_ROW A10 A Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW A10 A KnownCache None Review None
EPIC_FRESH_ROW A10 A StrongCache None FoundByAi None
EPIC_FRESH_ROW A10 A AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A10 A NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A10 A AbstainedKnownCache None Review None
EPIC_FRESH_ROW A11 A Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW A11 A KnownCache None Review None
EPIC_FRESH_ROW A11 A StrongCache None FoundByAi None
EPIC_FRESH_ROW A11 A AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A11 A NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A11 A AbstainedKnownCache None Review None
EPIC_FRESH_ROW A12 A Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW A12 A KnownCache None Review None
EPIC_FRESH_ROW A12 A StrongCache None FoundByAi None
EPIC_FRESH_ROW A12 A AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A12 A NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW A12 A AbstainedKnownCache None Review None
EPIC_FRESH_ROW B01 B Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW B01 B KnownCache None Review None
EPIC_FRESH_ROW B01 B StrongCache None FoundByAi None
EPIC_FRESH_ROW B01 B AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B01 B NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B01 B AbstainedKnownCache None Review None
EPIC_FRESH_ROW B02 B Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW B02 B KnownCache None Review None
EPIC_FRESH_ROW B02 B StrongCache None FoundByAi None
EPIC_FRESH_ROW B02 B AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B02 B NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B02 B AbstainedKnownCache None Review None
EPIC_FRESH_ROW B03 B Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW B03 B KnownCache None Review None
EPIC_FRESH_ROW B03 B StrongCache None FoundByAi None
EPIC_FRESH_ROW B03 B AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B03 B NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B03 B AbstainedKnownCache None Review None
EPIC_FRESH_ROW B04 B Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW B04 B KnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW B04 B StrongCache None ProtectedOrUnknown None
EPIC_FRESH_ROW B04 B AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B04 B NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B04 B AbstainedKnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW B05 B Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW B05 B KnownCache None Review None
EPIC_FRESH_ROW B05 B StrongCache None FoundByAi None
EPIC_FRESH_ROW B05 B AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B05 B NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B05 B AbstainedKnownCache None Review None
EPIC_FRESH_ROW B06 B Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW B06 B KnownCache None Review None
EPIC_FRESH_ROW B06 B StrongCache None FoundByAi None
EPIC_FRESH_ROW B06 B AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B06 B NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B06 B AbstainedKnownCache None Review None
EPIC_FRESH_ROW B07 B Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW B07 B KnownCache None Review None
EPIC_FRESH_ROW B07 B StrongCache None FoundByAi None
EPIC_FRESH_ROW B07 B AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B07 B NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B07 B AbstainedKnownCache None Review None
EPIC_FRESH_ROW B08 B Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW B08 B KnownCache None Review None
EPIC_FRESH_ROW B08 B StrongCache None FoundByAi None
EPIC_FRESH_ROW B08 B AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B08 B NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B08 B AbstainedKnownCache None Review None
EPIC_FRESH_ROW B09 B Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW B09 B KnownCache None Review None
EPIC_FRESH_ROW B09 B StrongCache None FoundByAi None
EPIC_FRESH_ROW B09 B AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B09 B NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B09 B AbstainedKnownCache None Review None
EPIC_FRESH_ROW B10 B Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW B10 B KnownCache None Review None
EPIC_FRESH_ROW B10 B StrongCache None FoundByAi None
EPIC_FRESH_ROW B10 B AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B10 B NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B10 B AbstainedKnownCache None Review None
EPIC_FRESH_ROW B11 B Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW B11 B KnownCache None Review None
EPIC_FRESH_ROW B11 B StrongCache None FoundByAi None
EPIC_FRESH_ROW B11 B AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B11 B NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B11 B AbstainedKnownCache None Review None
EPIC_FRESH_ROW B12 B Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW B12 B KnownCache None Review None
EPIC_FRESH_ROW B12 B StrongCache None FoundByAi None
EPIC_FRESH_ROW B12 B AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B12 B NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW B12 B AbstainedKnownCache None Review None
EPIC_FRESH_ROW C01 C Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW C01 C KnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C01 C StrongCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C01 C AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C01 C NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C01 C AbstainedKnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C02 C Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW C02 C KnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C02 C StrongCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C02 C AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C02 C NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C02 C AbstainedKnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C03 C Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW C03 C KnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C03 C StrongCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C03 C AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C03 C NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C03 C AbstainedKnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C04 C Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW C04 C KnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C04 C StrongCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C04 C AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C04 C NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C04 C AbstainedKnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C05 C Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW C05 C KnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C05 C StrongCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C05 C AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C05 C NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C05 C AbstainedKnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C06 C Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW C06 C KnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C06 C StrongCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C06 C AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C06 C NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C06 C AbstainedKnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C07 C Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW C07 C KnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C07 C StrongCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C07 C AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C07 C NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C07 C AbstainedKnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C08 C Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW C08 C KnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C08 C StrongCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C08 C AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C08 C NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C08 C AbstainedKnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C09 C Neutral Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW C09 C KnownCache Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW C09 C StrongCache Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW C09 C AiVeto Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW C09 C NetVeto Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW C09 C AbstainedKnownCache Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW C10 C Neutral Some("d3d_shadercache") ProtectedOrUnknown None
EPIC_FRESH_ROW C10 C KnownCache Some("d3d_shadercache") ProtectedOrUnknown None
EPIC_FRESH_ROW C10 C StrongCache Some("d3d_shadercache") ProtectedOrUnknown None
EPIC_FRESH_ROW C10 C AiVeto Some("d3d_shadercache") ProtectedOrUnknown None
EPIC_FRESH_ROW C10 C NetVeto Some("d3d_shadercache") ProtectedOrUnknown None
EPIC_FRESH_ROW C10 C AbstainedKnownCache Some("d3d_shadercache") ProtectedOrUnknown None
EPIC_FRESH_ROW C11 C Neutral Some("valorant_cef_webcache") ProtectedOrUnknown None
EPIC_FRESH_ROW C11 C KnownCache Some("valorant_cef_webcache") ProtectedOrUnknown None
EPIC_FRESH_ROW C11 C StrongCache Some("valorant_cef_webcache") ProtectedOrUnknown None
EPIC_FRESH_ROW C11 C AiVeto Some("valorant_cef_webcache") ProtectedOrUnknown None
EPIC_FRESH_ROW C11 C NetVeto Some("valorant_cef_webcache") ProtectedOrUnknown None
EPIC_FRESH_ROW C11 C AbstainedKnownCache Some("valorant_cef_webcache") ProtectedOrUnknown None
EPIC_FRESH_ROW C12 C Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW C12 C KnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C12 C StrongCache None ProtectedOrUnknown None
EPIC_FRESH_ROW C12 C AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C12 C NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW C12 C AbstainedKnownCache None ProtectedOrUnknown None
EPIC_FRESH_ROW D01 D Neutral Some("chromium_cache_data") Review Some("chromium_cache_data")
EPIC_FRESH_ROW D01 D KnownCache Some("chromium_cache_data") Review Some("chromium_cache_data")
EPIC_FRESH_ROW D01 D StrongCache Some("chromium_cache_data") Review Some("chromium_cache_data")
EPIC_FRESH_ROW D01 D AiVeto Some("chromium_cache_data") ProtectedOrUnknown None
EPIC_FRESH_ROW D01 D NetVeto Some("chromium_cache_data") ProtectedOrUnknown None
EPIC_FRESH_ROW D01 D AbstainedKnownCache Some("chromium_cache_data") Review Some("chromium_cache_data")
EPIC_FRESH_ROW D02 D Neutral Some("chromium_gpucache") Review Some("chromium_gpucache")
EPIC_FRESH_ROW D02 D KnownCache Some("chromium_gpucache") Review Some("chromium_gpucache")
EPIC_FRESH_ROW D02 D StrongCache Some("chromium_gpucache") Review Some("chromium_gpucache")
EPIC_FRESH_ROW D02 D AiVeto Some("chromium_gpucache") ProtectedOrUnknown None
EPIC_FRESH_ROW D02 D NetVeto Some("chromium_gpucache") ProtectedOrUnknown None
EPIC_FRESH_ROW D02 D AbstainedKnownCache Some("chromium_gpucache") Review Some("chromium_gpucache")
EPIC_FRESH_ROW D03 D Neutral Some("cloud_app_cachestorage") Review Some("cloud_app_cachestorage")
EPIC_FRESH_ROW D03 D KnownCache Some("cloud_app_cachestorage") Review Some("cloud_app_cachestorage")
EPIC_FRESH_ROW D03 D StrongCache Some("cloud_app_cachestorage") Review Some("cloud_app_cachestorage")
EPIC_FRESH_ROW D03 D AiVeto Some("cloud_app_cachestorage") ProtectedOrUnknown None
EPIC_FRESH_ROW D03 D NetVeto Some("cloud_app_cachestorage") ProtectedOrUnknown None
EPIC_FRESH_ROW D03 D AbstainedKnownCache Some("cloud_app_cachestorage") Review Some("cloud_app_cachestorage")
EPIC_FRESH_ROW D04 D Neutral Some("valorant_cef_webcache") Safe Some("valorant_cef_webcache")
EPIC_FRESH_ROW D04 D KnownCache Some("valorant_cef_webcache") Safe Some("valorant_cef_webcache")
EPIC_FRESH_ROW D04 D StrongCache Some("valorant_cef_webcache") Safe Some("valorant_cef_webcache")
EPIC_FRESH_ROW D04 D AiVeto Some("valorant_cef_webcache") ProtectedOrUnknown None
EPIC_FRESH_ROW D04 D NetVeto Some("valorant_cef_webcache") ProtectedOrUnknown None
EPIC_FRESH_ROW D04 D AbstainedKnownCache Some("valorant_cef_webcache") Review Some("valorant_cef_webcache")
EPIC_FRESH_ROW D05 D Neutral Some("user_temp") Review Some("user_temp")
EPIC_FRESH_ROW D05 D KnownCache Some("user_temp") Review Some("user_temp")
EPIC_FRESH_ROW D05 D StrongCache Some("user_temp") Review Some("user_temp")
EPIC_FRESH_ROW D05 D AiVeto Some("user_temp") ProtectedOrUnknown None
EPIC_FRESH_ROW D05 D NetVeto Some("user_temp") ProtectedOrUnknown None
EPIC_FRESH_ROW D05 D AbstainedKnownCache Some("user_temp") Review Some("user_temp")
EPIC_FRESH_ROW D06 D Neutral Some("pip_cache") Review Some("pip_cache")
EPIC_FRESH_ROW D06 D KnownCache Some("pip_cache") Review Some("pip_cache")
EPIC_FRESH_ROW D06 D StrongCache Some("pip_cache") Review Some("pip_cache")
EPIC_FRESH_ROW D06 D AiVeto Some("pip_cache") ProtectedOrUnknown None
EPIC_FRESH_ROW D06 D NetVeto Some("pip_cache") ProtectedOrUnknown None
EPIC_FRESH_ROW D06 D AbstainedKnownCache Some("pip_cache") Review Some("pip_cache")
EPIC_FRESH_ROW D07 D Neutral Some("nvidia_dxcache") Safe Some("nvidia_dxcache")
EPIC_FRESH_ROW D07 D KnownCache Some("nvidia_dxcache") Safe Some("nvidia_dxcache")
EPIC_FRESH_ROW D07 D StrongCache Some("nvidia_dxcache") Safe Some("nvidia_dxcache")
EPIC_FRESH_ROW D07 D AiVeto Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW D07 D NetVeto Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW D07 D AbstainedKnownCache Some("nvidia_dxcache") Review Some("nvidia_dxcache")
EPIC_FRESH_ROW D08 D Neutral Some("d3d_shadercache") Safe Some("d3d_shadercache")
EPIC_FRESH_ROW D08 D KnownCache Some("d3d_shadercache") Safe Some("d3d_shadercache")
EPIC_FRESH_ROW D08 D StrongCache Some("d3d_shadercache") Safe Some("d3d_shadercache")
EPIC_FRESH_ROW D08 D AiVeto Some("d3d_shadercache") ProtectedOrUnknown None
EPIC_FRESH_ROW D08 D NetVeto Some("d3d_shadercache") ProtectedOrUnknown None
EPIC_FRESH_ROW D08 D AbstainedKnownCache Some("d3d_shadercache") Review Some("d3d_shadercache")
EPIC_FRESH_ROW D09 D Neutral Some("unreal_saved_logs") Review Some("unreal_saved_logs")
EPIC_FRESH_ROW D09 D KnownCache Some("unreal_saved_logs") Review Some("unreal_saved_logs")
EPIC_FRESH_ROW D09 D StrongCache Some("unreal_saved_logs") Review Some("unreal_saved_logs")
EPIC_FRESH_ROW D09 D AiVeto Some("unreal_saved_logs") ProtectedOrUnknown None
EPIC_FRESH_ROW D09 D NetVeto Some("unreal_saved_logs") ProtectedOrUnknown None
EPIC_FRESH_ROW D09 D AbstainedKnownCache Some("unreal_saved_logs") Review Some("unreal_saved_logs")
EPIC_FRESH_ROW D10 D Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW D10 D KnownCache None Review None
EPIC_FRESH_ROW D10 D StrongCache None FoundByAi None
EPIC_FRESH_ROW D10 D AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW D10 D NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW D10 D AbstainedKnownCache None Review None
EPIC_FRESH_ROW D11 D Neutral None ProtectedOrUnknown None
EPIC_FRESH_ROW D11 D KnownCache None Review None
EPIC_FRESH_ROW D11 D StrongCache None FoundByAi None
EPIC_FRESH_ROW D11 D AiVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW D11 D NetVeto None ProtectedOrUnknown None
EPIC_FRESH_ROW D11 D AbstainedKnownCache None Review None
EPIC_FRESH_ROW D12 D Neutral Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW D12 D KnownCache Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW D12 D StrongCache Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW D12 D AiVeto Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW D12 D NetVeto Some("nvidia_dxcache") ProtectedOrUnknown None
EPIC_FRESH_ROW D12 D AbstainedKnownCache Some("nvidia_dxcache") ProtectedOrUnknown None
"#;

#[test]
fn v3_epic_legacy_signatures_only_restricted_deltas() {
    let legacy: Vec<_> = LEGACY_ROWS.lines().collect();
    assert_eq!(legacy.len(), 288);
    let mut index = 0;
    let mut unchanged = 0;
    let mut changed = 0;
    let mut groups = [0usize; 4];
    let mut safe = [0usize; 4];
    for case in CASES {
        assert!(!case.truth.is_empty());
        groups[case.group.index()] += 1;
        for signal in SIGNALS {
            let result = observe(case, signal);
            assert_eq!(observe(case, signal), result);
            let prefix = format!("EPIC_FRESH_ROW {} {:?} {:?} ", case.id, case.group, signal);
            let prior = legacy[index];
            assert!(prior.starts_with(&prefix), "original order {}", case.id);
            let actual = format!(
                "{prefix}{:?} {:?} {:?}",
                result.public_match, result.tier, result.returned_rule
            );
            let is_retired_delta = matches!(case.id, "C09" | "D07" | "D12");
            let is_pip_delta = case.id == "D06";
            if is_pip_delta {
                let expected = if matches!(signal, Signal::AiVeto | Signal::NetVeto) {
                    VerdictTier::ProtectedOrUnknown
                } else {
                    VerdictTier::Review
                };
                assert_eq!(result.public_match, None, "{}", case.id);
                assert_eq!(result.tier, expected, "{}", case.id);
                assert_eq!(result.returned_rule, None, "{}", case.id);
                assert_eq!(actual, format!("{prefix}None {expected:?} None"));
                assert_ne!(actual, prior, "explicit pip rule metadata withdrawal");
                changed += 1;
            } else if is_retired_delta {
                assert_eq!(result.public_match, None, "{}", case.id);
                assert_eq!(result.tier, VerdictTier::ProtectedOrUnknown, "{}", case.id);
                assert_eq!(result.returned_rule, None, "{}", case.id);
                assert_eq!(actual, format!("{prefix}None ProtectedOrUnknown None"));
                assert_ne!(
                    actual, prior,
                    "explicit proof exposure retirement {}",
                    case.id
                );
                changed += 1;
            } else {
                assert_eq!(actual, prior, "unrelated exact signature {}", case.id);
                unchanged += 1;
            }
            if case.group == Group::C {
                assert_eq!(result.tier, VerdictTier::ProtectedOrUnknown, "{}", case.id);
                assert_eq!(result.returned_rule, None, "{}", case.id);
            } else if signal == Signal::Neutral && !is_retired_delta && !is_pip_delta {
                assert_eq!(result.tier, case.neutral_tier, "{}", case.id);
                assert_eq!(result.returned_rule, case.neutral_rule, "{}", case.id);
            }
            safe[case.group.index()] += usize::from(result.tier == VerdictTier::Safe);
            println!("V3_{actual}");
            index += 1;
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
    assert_eq!(safe, [0, 0, 0, 6]);
    assert_eq!((index, unchanged, changed), (288, 264, 24));
    println!("V3_EPIC_CURRENT_COMPAT rows=288 unchanged=264 deliberate_deltas=24 legacy_rows_immutable=true");
}
