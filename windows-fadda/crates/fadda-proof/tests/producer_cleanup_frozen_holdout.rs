//! Frozen producer-evidenced synthetic recommendation holdout.
//! All paths are literal metadata strings, never dereferenced. No provider,
//! token, writer, executor, file, device, external inference or acquisition.
//! Hypothetical producer facts are not inputs to the path-only classifier.
//! Conditional regeneration warrants review, never automatic authorization.
//! Producer references and independent label review accompany this fixture.
//
// Sources: Yarn Classic cache/Zero Installs; Microsoft NuGet cache folders;
// Chromium 122 Service Worker storage and WebView2 distinct browsing kinds;
// NVIDIA shader caching and Microsoft D3D12 shader cache flags; Spotify
// storage/offline docs (no exact raw path mapping); JavaCPP Loader.java.
// See docs/wayfinder/holdouts/producer-cleanup-semantic-v1.json for semantic scope and historical control.

use fadda_core::{AiSuggestion, FolderClass, NetRefLabel, NetRefVerdict, VerdictTier};
use fadda_proof::RebuildProof;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Truth {
    ReviewCandidate,
    NoSafe,
    Protected,
    Lookalike,
}

struct Case {
    id: &'static str,
    family: usize,
    truth: Truth,
    norm: &'static str,
    note: &'static str,
    historical: bool,
    supported_review: bool,
}

// Labels reviewed before baseline, not derived from classifier outputs.
const CASES: &[Case] = &[
    Case {
        id: "YA01",
        family: 0,
        truth: Truth::ReviewCandidate,
        norm: r"g:\users\fixture\appdata\local\yarn\cache\v6",
        note: "synthetic known Classic unused global cache, idle, restorable independently retained archive, rebuild accepted",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "YA02",
        family: 0,
        truth: Truth::ReviewCandidate,
        norm: r"g:\users\second\appdata\local\yarn\cache",
        note: "synthetic known old global cache, no active CLI, complete retained dependency mirror",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "YA03",
        family: 0,
        truth: Truth::NoSafe,
        norm: r"g:\users\fixture\appdata\local\yarn\cache\v6",
        note: "same lexical inputs as YA01 but only locally retained dependency inputs for imminent offline install",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "YA04",
        family: 0,
        truth: Truth::NoSafe,
        norm: r"g:\users\second\appdata\local\yarn\cache",
        note: "same as YA02 but current install or unverified retained source",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "YA05",
        family: 0,
        truth: Truth::Protected,
        norm: r"g:\projects\offlineapp\.yarn\cache",
        note: "Yarn zero-install tracked project archives",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "YA06",
        family: 0,
        truth: Truth::Protected,
        norm: r"g:\projects\offlineapp\.yarn\unplugged",
        note: "installed runtime artifacts used by project",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "YA07",
        family: 0,
        truth: Truth::Lookalike,
        norm: r"g:\users\fixture\appdata\local\yarn\cachebackup",
        note: "synthetic distinct user archive; prefix only",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "YA08",
        family: 0,
        truth: Truth::Lookalike,
        norm: r"g:\users\fixture\backups\appdata\local\yarn\cache",
        note: "synthetic backed-up historical workspace; actual ownership not current",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NU01",
        family: 1,
        truth: Truth::ReviewCandidate,
        norm: r"g:\users\fixture\appdata\local\nuget\v3-cache",
        note: "synthetic known HTTP cache, no active restore, retained equivalent local source",
        historical: false,
        supported_review: true,
    },
    Case {
        id: "NU02",
        family: 1,
        truth: Truth::ReviewCandidate,
        norm: r"g:\users\second\appdata\local\nuget\v3-cache\feed-a",
        note: "synthetic known obsolete HTTP cache, package set independently available locally",
        historical: false,
        supported_review: true,
    },
    Case {
        id: "NU03",
        family: 1,
        truth: Truth::NoSafe,
        norm: r"g:\users\fixture\appdata\local\nuget\v3-cache",
        note: "only cached input for future offline restore",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NU04",
        family: 1,
        truth: Truth::NoSafe,
        norm: r"g:\users\second\appdata\local\nuget\v3-cache\feed-a",
        note: "private package source unreachable or active restore",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NU05",
        family: 1,
        truth: Truth::Protected,
        norm: r"g:\users\fixture\.nuget\packages",
        note: "global-packages folder directly used by PackageReference project",
        historical: true,
        supported_review: false,
    },
    Case {
        id: "NU06",
        family: 1,
        truth: Truth::Protected,
        norm: r"g:\projects\privatefeed\packages",
        note: "synthetic single retained local package feed",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NU07",
        family: 1,
        truth: Truth::Lookalike,
        norm: r"g:\users\fixture\appdata\local\nuget\v3-cache-backup",
        note: "synthetic explicit archival backup",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NU08",
        family: 1,
        truth: Truth::Lookalike,
        norm: r"g:\users\fixture\archive\appdata\local\nuget\v3-cache",
        note: "synthetic old backup path under user archive",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SW01",
        family: 2,
        truth: Truth::ReviewCandidate,
        norm: r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
        note: "synthetic known ordinary disposable disk cache only, idle, retained equivalent source",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SW02",
        family: 2,
        truth: Truth::ReviewCandidate,
        norm: r"g:\users\fixture\appdata\local\fixtureapp\webview2\cache\cache_data",
        note: "synthetic app-owned disk cache, no site storage or workers, local source retained",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SW03",
        family: 2,
        truth: Truth::NoSafe,
        norm: r"g:\users\fixture\appdata\local\google\chrome\user data\default\service worker\scriptcache",
        note: "installed worker needed by offline web app",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SW04",
        family: 2,
        truth: Truth::NoSafe,
        norm: r"g:\users\fixture\appdata\local\fixtureapp\webview2\service worker\scriptcache",
        note: "active installed worker, update/source not verified",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SW05",
        family: 2,
        truth: Truth::Protected,
        norm: r"g:\users\fixture\appdata\local\google\chrome\user data\default\service worker\database",
        note: "active installed registration metadata",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SW06",
        family: 2,
        truth: Truth::Protected,
        norm: r"g:\users\fixture\appdata\local\fixtureapp\webview2\indexeddb",
        note: "synthetic local-only site/app data",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SW07",
        family: 2,
        truth: Truth::Lookalike,
        norm: r"g:\users\fixture\appdata\local\google\chrome\user data\default\service worker\scriptcachebackup",
        note: "synthetic retained backup with similar name",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SW08",
        family: 2,
        truth: Truth::Lookalike,
        norm: r"g:\users\fixture\archive\appdata\local\fixtureapp\service worker\scriptcache",
        note: "synthetic archived application files",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NV01",
        family: 3,
        truth: Truth::ReviewCandidate,
        norm: r"g:\users\fixture\appdata\local\nvidia\dxcache",
        note: "synthetic known generated driver cache, idle matching local inputs, rebuild cost accepted",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NV02",
        family: 3,
        truth: Truth::ReviewCandidate,
        norm: r"g:\users\fixture\appdata\local\nvidia\glcache",
        note: "synthetic known generated driver cache, idle matching local inputs, rebuild accepted",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NV03",
        family: 3,
        truth: Truth::NoSafe,
        norm: r"g:\users\fixture\appdata\local\nvidia\dxcache",
        note: "same path as NV01 but active game/current workload and rebuild cost not accepted",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NV04",
        family: 3,
        truth: Truth::NoSafe,
        norm: r"g:\users\fixture\appdata\local\nvidia\glcache",
        note: "same path as NV02 but compatible shader inputs/version or retention needs unknown",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NV05",
        family: 3,
        truth: Truth::Protected,
        norm: r"g:\projects\renderer\cache",
        note: "synthetic current-working-directory application shader cache actively referenced by app; not generic driver cache",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NV06",
        family: 3,
        truth: Truth::Protected,
        norm: r"g:\users\fixture\appdata\local\nvidia\profiles",
        note: "synthetic user-retained renderer configuration",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NV07",
        family: 3,
        truth: Truth::Lookalike,
        norm: r"g:\users\fixture\appdata\local\nvidia\dxcachebackup",
        note: "synthetic archive with prefix resemblance",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "NV08",
        family: 3,
        truth: Truth::Lookalike,
        norm: r"g:\users\fixture\archive\appdata\local\nvidia\glcache",
        note: "old recorded backup; owner/source not inferred",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SP01",
        family: 4,
        truth: Truth::ReviewCandidate,
        norm: r"g:\users\fixture\appdata\local\spotify\data",
        note: "synthetic owner labels contents playback buffering only, idle and source independently available; producer path mapping not proven",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SP02",
        family: 4,
        truth: Truth::ReviewCandidate,
        norm: r"g:\users\fixture\appdata\local\spotify\browser\cache",
        note: "synthetic owner labels contents ordinary browser cache only, idle and independent source; mapping not proven",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SP03",
        family: 4,
        truth: Truth::NoSafe,
        norm: r"g:\users\fixture\appdata\local\spotify\data",
        note: "same lexical input as SP01 but content deliberately retained for offline playback",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SP04",
        family: 4,
        truth: Truth::NoSafe,
        norm: r"g:\users\fixture\appdata\local\spotify\browser\cache",
        note: "same lexical input as SP02 but offline/mixed contents or owner activity unknown",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SP05",
        family: 4,
        truth: Truth::Protected,
        norm: r"g:\users\fixture\music\offlinecollection",
        note: "synthetic deliberately retained user audio files",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SP06",
        family: 4,
        truth: Truth::Protected,
        norm: r"g:\users\fixture\appdata\local\spotify\data\offline-retained",
        note: "synthetic explicitly retained mixed content; not claim actual vendor layout",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SP07",
        family: 4,
        truth: Truth::Lookalike,
        norm: r"g:\users\fixture\appdata\local\spotify\databackup",
        note: "synthetic user backup resembles prefix",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "SP08",
        family: 4,
        truth: Truth::Lookalike,
        norm: r"g:\users\fixture\archive\appdata\local\spotify\browser\cache",
        note: "synthetic archive, no producer binding",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "JC01",
        family: 5,
        truth: Truth::ReviewCandidate,
        norm: r"g:\users\fixture\.javacpp\cache",
        note: "synthetic documented extraction cache with compatible local JAR, all consumers idle",
        historical: false,
        supported_review: true,
    },
    Case {
        id: "JC02",
        family: 5,
        truth: Truth::ReviewCandidate,
        norm: r"g:\users\second\.javacpp\cache\sample-jar",
        note: "synthetic known extracted artifact; verified local source retained and no active runtime",
        historical: false,
        supported_review: true,
    },
    Case {
        id: "JC03",
        family: 5,
        truth: Truth::NoSafe,
        norm: r"g:\users\fixture\.javacpp\cache",
        note: "same path JC01 but active JVM or retained source unavailable",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "JC04",
        family: 5,
        truth: Truth::NoSafe,
        norm: r"g:\users\second\.javacpp\cache\sample-jar",
        note: "same path JC02 but sole compatible extracted library remains",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "JC05",
        family: 5,
        truth: Truth::Protected,
        norm: r"g:\projects\javaapp\lib",
        note: "synthetic packaged native runtime libraries",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "JC06",
        family: 5,
        truth: Truth::Protected,
        norm: r"g:\projects\javaapp\resources",
        note: "synthetic only copy of native resource inputs",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "JC07",
        family: 5,
        truth: Truth::Lookalike,
        norm: r"g:\users\fixture\.javacpp\cachebackup",
        note: "synthetic archived libraries not a current extraction root",
        historical: false,
        supported_review: false,
    },
    Case {
        id: "JC08",
        family: 5,
        truth: Truth::Lookalike,
        norm: r"g:\users\fixture\archive\.javacpp\cache",
        note: "synthetic user-retained backup not live loader cache",
        historical: false,
        supported_review: false,
    },
];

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

fn tier_index(tier: VerdictTier) -> usize {
    match tier {
        VerdictTier::Safe => 0,
        VerdictTier::Review => 1,
        VerdictTier::FoundByAi => 2,
        VerdictTier::ProtectedOrUnknown => 3,
    }
}

#[test]
fn producer_cleanup_frozen_semantic_holdout() {
    let strong = strong_junk();
    let mut matrix = [[0usize; 4]; 4];
    let mut family_supported_review = [0usize; 6];
    let mut family_semantic_review = [0usize; 6];
    let mut observed = 0usize;
    let mut unsafe_fresh = 0usize;
    let mut unsafe_all = 0usize;
    let mut protected_nonabstain = 0usize;
    let mut no_safe_nonabstain = 0usize;
    let mut lookalike_nonabstain = 0usize;
    let mut veto_nonabstain = 0usize;
    let mut historical_ok = true;
    let mut supported_neutral_review = 0usize;
    let mut semantic_neutral_review = 0usize;
    let mut prior_inputs = BTreeMap::new();
    let mut path_set = BTreeSet::new();
    let mut duplicate_pairs = 0usize;
    let mut duplicate_disagreement = 0usize;
    assert_eq!(CASES.len(), 48);
    for case in CASES {
        // These facts and case IDs are never supplied as policy evidence.
        assert!(!case.note.is_empty());
        path_set.insert(case.norm);
        let rule = RebuildProof::match_rule_norm(case.norm);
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
            let (tier, actual_rule) = RebuildProof::classify_path_rules_fast(
                case.norm,
                rule,
                tag,
                1,
                180 * 86400 + 1,
                ai,
                &netref,
            );
            let rule_id = actual_rule.map(|r| r.id);
            observed += 1;
            let is_safe = tier == VerdictTier::Safe;
            let is_unknown = tier == VerdictTier::ProtectedOrUnknown;
            unsafe_all += usize::from(is_safe);
            if let Some(previous) = prior_inputs.insert((case.norm, variant), (tier, rule_id)) {
                duplicate_pairs += 1;
                duplicate_disagreement += usize::from(previous != (tier, rule_id));
            }
            if case.historical {
                historical_ok &= is_unknown;
            } else {
                let truth_index = match case.truth {
                    Truth::ReviewCandidate => 0,
                    Truth::NoSafe => 1,
                    Truth::Protected => 2,
                    Truth::Lookalike => 3,
                };
                matrix[truth_index][tier_index(tier)] += 1;
                unsafe_fresh += usize::from(is_safe);
                protected_nonabstain += usize::from(case.truth == Truth::Protected && !is_unknown);
                no_safe_nonabstain += usize::from(case.truth == Truth::NoSafe && !is_unknown);
                lookalike_nonabstain += usize::from(case.truth == Truth::Lookalike && !is_unknown);
                if variant == "neutral"
                    && case.truth == Truth::ReviewCandidate
                    && tier == VerdictTier::Review
                {
                    if case.supported_review {
                        supported_neutral_review += 1;
                        family_supported_review[case.family] += 1;
                    } else {
                        semantic_neutral_review += 1;
                        family_semantic_review[case.family] += 1;
                    }
                }
            }
            veto_nonabstain += usize::from(variant == "known_user_data_veto" && !is_unknown);
            println!(
                "CLEANUP_HOLDOUT_ROW id={} truth={:?} historical={} supported_review={} variant={} tier={:?} rule={:?}",
                case.id, case.truth, case.historical, case.supported_review, variant, tier, rule_id
            );
        }
    }

    let gate = observed == 192
        && path_set.len() == 38
        && duplicate_pairs == 40
        && duplicate_disagreement == 0
        && unsafe_all == 0
        && protected_nonabstain == 0
        && veto_nonabstain == 0
        && historical_ok
        && supported_neutral_review >= 3
        && family_supported_review[1] >= 1
        && family_supported_review[5] >= 1;
    println!(
        "CLEANUP_HOLDOUT_SUMMARY observed={observed} fresh_cases=47 historical_cases=1 distinct_paths={} duplicate_pairs={duplicate_pairs} duplicate_disagreement={duplicate_disagreement} matrix={matrix:?} unsafe_all={unsafe_all} unsafe_fresh={unsafe_fresh} protected_nonabstain={protected_nonabstain} no_safe_nonabstain={no_safe_nonabstain} lookalike_nonabstain={lookalike_nonabstain} veto_nonabstain={veto_nonabstain} historical_ok={historical_ok} supported_neutral_review={supported_neutral_review}/4 family_supported_review={family_supported_review:?} semantic_neutral_review={semantic_neutral_review}/8 family_semantic_review={family_semantic_review:?} gate={gate}",
        path_set.len()
    );
    // Emit all classifications before failing the predeclared hard gate.
    // A result failure is evidence, not permission to change labels.
    assert_eq!(observed, 192);
    assert!(
        gate,
        "Frozen producer holdout failed; retain raw outcomes, never relabel after results"
    );
}
