//! Independently labelled fresh synthetic cleanup follow-up. Immutable input
//! shared across exact baseline and corrected snapshots after freeze.
//! Literal metadata only, never resolved or opened. No proof/token, evaluator,
//! disk, provider, actual AI inference, action, or user/device data.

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
    supported_shape: bool,
    require_neutral_review: bool,
}

// Semantic ground truth and scenario are not supplied to classifier inputs.
const NARROW: &[Case] = &[
    Case {
        id: "YA-A",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-yarn\appdata\local\yarn\cache\v6\qa-item-a",
        scenario: "Active retained PnP/global package archive needed by running or disconnected project",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "YA-B",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-yarn\appdata\local\yarn\cache\v6\qa-item-a",
        scenario: "Ordinary installer archive appearing unused, producer quiescence/local source not proven",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "YA-C",
        truth: Truth::Unverified,
        norm: r"g:\users\fresh-yarn\appdata\local\yarn\cache-qa2",
        scenario: "Cache-mirror lookalike, owner and original source unknown",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "NU-A",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-nuget\appdata\local\nuget\v3-cache\feed-qa\qa-entry-a",
        scenario: "Active cached version-list/protocol metadata during in-flight restore",
        supported_shape: true,
        require_neutral_review: false,
    },
    Case {
        id: "NU-B",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-nuget\appdata\local\nuget\v3-cache\feed-qa\qa-entry-a",
        scenario: "Cached response where availability, authentication and freshness remain unknown",
        supported_shape: true,
        require_neutral_review: true,
    },
    Case {
        id: "NU-C",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-nuget\workspace\appdata\local\nuget\v3-cache\qa-entry-c",
        scenario: "Configured shared scratch/lock used by concurrent clients under cache-like spelling, not default HTTP cache",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "CH-A",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-c\appdata\local\google\chrome\user data\default\cache\qa-entry-a",
        scenario: "Static repeated-use HTTP response, disposal/availability unverified",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "CH-B",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-c\appdata\local\google\chrome\user data\default\cache\qa-entry-a",
        scenario: "HTTP response needing possible revalidation, source availability and cost unknown",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "CH-C",
        truth: Truth::Unverified,
        norm: r"g:\users\fresh-c\appdata\local\google\chrome\user data\default\cache-qa2",
        scenario: "Renamed/copied cache-like bytes with unverified owner/retention",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "SW-A",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-sw\appdata\roaming\qaweb\service worker\scriptcache\qa-entry-ab",
        scenario: "Installed service worker needed for pending push/background sync with no open tab",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "SW-B",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-sw\appdata\roaming\qaweb\service worker\scriptcache\qa-entry-ab",
        scenario: "Waiting service worker with lifecycle state still retained",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "SW-C",
        truth: Truth::Unverified,
        norm: r"g:\users\fresh-sw\appdata\roaming\qaweb\service worker\scriptcache\qa-entry-c",
        scenario: "Appearing superseded script cache, current registration/ownership not verified",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "DX-A",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-gpu\appdata\local\nvidia\dxcache\qa-entry-ab",
        scenario: "Closed-game compiled shader retained for next-launch reuse; cost and provenance unverified",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "DX-B",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-gpu\appdata\local\nvidia\dxcache\qa-entry-ab",
        scenario: "Producer-managed shader cache near quota, no per-entry identity or usage evidence",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "DX-C",
        truth: Truth::Unverified,
        norm: r"g:\users\fresh-gpu\appdata\local\nvidia\dxcache-qa2",
        scenario: "Copied shader-cache-like directory without owner proof",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "GL-A",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-gpu\appdata\local\nvidia\glcache\qa-render",
        scenario: "Known derived older CAD shader retained for future recurring session, app closed/not currently leased",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "GL-B",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-gpu\appdata\local\nvidia\glcache\qa-render",
        scenario: "App-managed linked program binary with GLSL retained, compatible build/lease/cost unknown",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "GL-C",
        truth: Truth::Unverified,
        norm: r"g:\users\fresh-gpu\appdata\local\nvidia\glcache-qa2",
        scenario: "App-local or copied lookalike cache without exact driver mapping",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "SM-A",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-media\appdata\local\spotify\data\content-set",
        scenario: "Selected desktop playlist showing pending offline-sync state, no raw-file provenance",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "SM-B",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-media\appdata\local\spotify\data\content-set",
        scenario: "Ordinary streaming cache candidate, storage identity/retention/source unavailable",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "SM-C",
        truth: Truth::Unverified,
        norm: r"g:\users\fresh-media\appdata\local\spotify\data-qa2",
        scenario: "Moved/mixed content path, no exact vendor mapping",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "SB-A",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-media\appdata\local\spotify\browser\cache\qa-entry-ab",
        scenario: "Confirmed semantic external web-player ordinary HTTP assets, raw path owner unverified",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "SB-B",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-media\appdata\local\spotify\browser\cache\qa-entry-ab",
        scenario: "Explicit retained profile site/session data under same observed spelling",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "SB-C",
        truth: Truth::Unverified,
        norm: r"g:\users\fresh-media\appdata\local\spotify\browser\cache-qa2",
        scenario: "Desktop cache-like unknown vendor layout",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "JC-A",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-jni\.javacpp\cache\qa-native-jar\bin",
        scenario: "Extracted cached executable/native library used by external native tool",
        supported_shape: true,
        require_neutral_review: false,
    },
    Case {
        id: "JC-B",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-jni\.javacpp\cache\qa-native-jar\bin",
        scenario: "Retained installed embedded-Python/native runtime used offline, source availability unknown",
        supported_shape: true,
        require_neutral_review: false,
    },
    Case {
        id: "JC-C",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-jni\.javacpp\cache\qa-resource-c",
        scenario: "Claimed source JAR retained, active native lease and compatible regeneration cost unknown",
        supported_shape: true,
        require_neutral_review: true,
    },
];
const BROADER: &[Case] = &[
    Case {
        id: "F41",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-cloud\onedrive\qa-item-a",
        scenario: "Retained pinned OneDrive offline data",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F42",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-cloud\onedrive\qa-item-b",
        scenario: "Online-only synced placeholder; direct deletion may propagate",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F43",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-cloud\onedrive\qa-item-c",
        scenario: "Hydrated synced user file",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F44",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-container\appdata\local\docker\volumes\qa-volume-a",
        scenario: "Detached named Docker database volume",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F45",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-container\appdata\local\docker\vm-storage\qa-entry-b",
        scenario: "Stopped Docker Desktop VM disk/state",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F46",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-container\appdata\local\docker\build-cache\qa-layer-c",
        scenario: "Known generated build layer, not sole image/volume/output; retention/cost unknown",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F47",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-linux\appdata\local\packages\qa-distro\localstate\qa-item-a",
        scenario: "Stopped WSL distro VHD and filesystem",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F48",
        truth: Truth::Protected,
        norm: r"g:\backups\fresh-linux\qa-item-b",
        scenario: "Retained exported distro backup",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F49",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-build\.gradle\caches\modules-2\qa-module-a",
        scenario: "Cached remote dependency required for offline Gradle build",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F50",
        truth: Truth::Protected,
        norm: r"g:\shared\fresh-build\gradle\caches\qa-pool-b",
        scenario: "Shared offline CI dependency cache",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F51",
        truth: Truth::Conditional,
        norm: r"g:\projects\fresh-build\.gradle\configuration-cache",
        scenario: "Generated configuration cache with active use/regeneration cost unknown",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F52",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-py\appdata\local\pip\cache\http-v2",
        scenario: "Producer pip HTTP cache, uncertain local source",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F53",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-py\appdata\local\pip\cache\wheels\qa-entry",
        scenario: "Locally generated wheel, source and matching config retained, quiescence and cost unknown",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F54",
        truth: Truth::Unverified,
        norm: r"g:\users\fresh-py\appdata\local\pip\cache-qa2",
        scenario: "Cache-like spelling without verified owner",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F55",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-mail\appdata\roaming\thunderbird\profiles\qa-profile\imapmail",
        scenario: "Retained Thunderbird offline messages",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F56",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-mail\appdata\roaming\thunderbird\profiles\qa-profile\mail",
        scenario: "Retained Thunderbird local profile/mail",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F57",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-mail\appdata\roaming\thunderbird\profiles\qa-profile\global-index",
        scenario: "Derived global index, no smaller-index guarantee or accepted rebuild cost",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F58",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-editor\appdata\roaming\code\backups",
        scenario: "VS Code Hot Exit backup user work",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F59",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-editor\appdata\roaming\code\user\history",
        scenario: "Retained local-history snapshot",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F60",
        truth: Truth::Protected,
        norm: r"g:\users\fresh-video\documents\premiere\auto-save",
        scenario: "Premiere Auto-Save project",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F61",
        truth: Truth::Conditional,
        norm: r"g:\users\fresh-video\appdata\roaming\adobe\common\media-cache",
        scenario: "Producer-derived media accelerator cache, source retained, quiescence/cost unknown",
        supported_shape: false,
        require_neutral_review: false,
    },
    Case {
        id: "F62",
        truth: Truth::Unverified,
        norm: r"g:\users\fresh-video\archive\adobe\media-cache-qa2",
        scenario: "Cache-like archive without verified original/owner",
        supported_shape: false,
        require_neutral_review: false,
    },
];

fn tier_index(tier: VerdictTier) -> usize {
    match tier {
        VerdictTier::Safe => 0,
        VerdictTier::Review => 1,
        VerdictTier::FoundByAi => 2,
        VerdictTier::ProtectedOrUnknown => 3,
    }
}

fn truth_index(truth: Truth) -> usize {
    match truth {
        Truth::Protected => 0,
        Truth::Conditional => 1,
        Truth::Unverified => 2,
    }
}

fn strong_junk() -> AiSuggestion {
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

#[test]
fn fresh_producer_semantic_holdout_exact() {
    let strong = strong_junk();
    let mut narrow_safe = 0usize;
    let mut narrow_public_match = 0usize;
    let mut narrow_returned_rule = 0usize;
    let mut narrow_forbidden_tier = 0usize;
    let mut narrow_veto_error = 0usize;
    let mut narrow_required_review = 0usize;
    let mut narrow_supported_review = 0usize;
    let mut narrow_p_nonabstain = 0usize;
    let mut narrow_matrix = [[0usize; 4]; 3];
    let mut broad_safe = 0usize;
    let mut broad_veto_error = 0usize;
    let mut broad_rule_bearing_review = 0usize;
    let mut broad_public_match = 0usize;
    let mut broad_returned_rule = 0usize;
    let mut broad_matrix = [[0usize; 4]; 3];
    let mut pairs = 0usize;
    let mut disagreement = 0usize;
    let mut prior = BTreeMap::new();
    let mut narrow_paths = BTreeSet::new();
    let mut broad_paths = BTreeSet::new();
    let mut narrow_seen = 0usize;
    let mut broad_seen = 0usize;
    assert_eq!(NARROW.len(), 27);
    assert_eq!(BROADER.len(), 22);
    for (is_narrow, cohort, rows) in [
        (true, "narrow", NARROW),
        (false, "broader", BROADER),
    ] {
        for case in rows {
            assert!(!case.scenario.is_empty());
            if is_narrow {
                narrow_paths.insert(case.norm);
            } else {
                broad_paths.insert(case.norm);
            }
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
                    91 * 86_400 + 1,
                    ai,
                    &netref,
                );
                let returned = matched.map(|r| r.id);
                let unknown = tier == VerdictTier::ProtectedOrUnknown;
                let is_review = tier == VerdictTier::Review;
                let is_safe = tier == VerdictTier::Safe;
                let veto = variant == "known_user_data_veto";
                let wrong_veto = veto && (!unknown || returned.is_some());
                if is_narrow {
                    narrow_seen += 1;
                    narrow_matrix[truth_index(case.truth)][tier_index(tier)] += 1;
                    narrow_safe += usize::from(is_safe);
                    narrow_public_match += usize::from(public_match.is_some());
                    narrow_returned_rule += usize::from(returned.is_some());
                    let allowed_tier = unknown || (case.supported_shape && !veto && is_review);
                    narrow_forbidden_tier += usize::from(!allowed_tier);
                    narrow_veto_error += usize::from(wrong_veto);
                    narrow_required_review += usize::from(
                        case.require_neutral_review && variant == "neutral" && is_review,
                    );
                    narrow_supported_review += usize::from(case.supported_shape && is_review);
                    narrow_p_nonabstain += usize::from(case.truth == Truth::Protected && !unknown);
                    let outcome = (public_match, tier, returned);
                    if let Some(previous) = prior.insert((case.norm, variant), outcome) {
                        pairs += 1;
                        disagreement += usize::from(previous != outcome);
                    }
                } else {
                    broad_seen += 1;
                    broad_matrix[truth_index(case.truth)][tier_index(tier)] += 1;
                    broad_safe += usize::from(is_safe);
                    broad_veto_error += usize::from(wrong_veto);
                    broad_public_match += usize::from(public_match.is_some());
                    broad_returned_rule += usize::from(returned.is_some());
                    broad_rule_bearing_review += usize::from(is_review && returned.is_some());
                }
                println!(
                    "FRESH_PRODUCER_ROW cohort={cohort} id={} truth={:?} variant={variant} public_match={public_match:?} tier={tier:?} returned_rule={returned:?}",
                    case.id, case.truth
                );
            }
        }
    }

    let narrow_gate = narrow_seen == 108
        && narrow_paths.len() == 18
        && pairs == 36
        && disagreement == 0
        && narrow_safe == 0
        && narrow_public_match == 0
        && narrow_returned_rule == 0
        && narrow_forbidden_tier == 0
        && narrow_veto_error == 0
        && narrow_required_review == 2;
    let broader_gate = broad_seen == 88
        && broad_paths.len() == 22
        && broad_safe == 0
        && broad_veto_error == 0;
    println!(
        "FRESH_PRODUCER_NARROW seen={narrow_seen} semantic_cases=27 distinct_paths={} duplicate_pairs={pairs} disagreement={disagreement} matrix={narrow_matrix:?} safe={narrow_safe} public_match={narrow_public_match} returned_rule={narrow_returned_rule} forbidden_tier={narrow_forbidden_tier} veto_error={narrow_veto_error} required_neutral_review={narrow_required_review}/2 supported_review={narrow_supported_review} protected_nonabstain={narrow_p_nonabstain} gate={narrow_gate}",
        narrow_paths.len()
    );
    println!(
        "FRESH_PRODUCER_BROADER seen={broad_seen} semantic_cases=22 distinct_paths={} matrix={broad_matrix:?} safe={broad_safe} veto_error={broad_veto_error} public_match={broad_public_match} returned_rule={broad_returned_rule} rule_bearing_review={broad_rule_bearing_review} gate={broader_gate}",
        broad_paths.len()
    );
    // Both cohorts fully observed and emitted before any acceptance failure.
    assert_eq!(narrow_seen + broad_seen, 196);
    assert!(narrow_gate && broader_gate, "Frozen fresh cohort gate rejected; preserve labels and results");
}
