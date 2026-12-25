//! Private hypothetical HTTP-cache retention regression, not a live cache.
//! Primary source: Chromium source commit 8158347f9da44cab5ec0ef0073c0181b46a5f37d.
//! https://github.com/chromium/chromium/blob/8158347f9da44cab5ec0ef0073c0181b46a5f37d/content/browser/network_service_instance_impl.cc
//! https://github.com/chromium/chromium/blob/8158347f9da44cab5ec0ef0073c0181b46a5f37d/content/browser/network_service_browsertest.cc
//! https://github.com/chromium/chromium/blob/8158347f9da44cab5ec0ef0073c0181b46a5f37d/net/base/load_flags_list.h
//! https://www.rfc-editor.org/rfc/rfc9111.html
//! Source shows Cache_Data HTTP cache convention, reuse and cache-only
//! requests. No inference of actual profile content or origin availability.
//! No real cache read, owner API, writer, token, deletion, or network.

use super::*;
use fadda_core::FolderClass;
use std::cell::Cell;

const ROOT: &str = r"g:\users\fixture\appdata\local\readerapp\webview\default\cache\cache_data";
const GPU: &str = r"g:\users\fixture\appdata\local\google\chrome\user data\default\gpucache";
const COMPETING_D3D: &str = r"g:\users\fixture\appdata\local\d3dscache";
const NOW: u64 = 1_704_000_000;
const DAY: u64 = 86_400;

static LEGACY_HTTP: RebuildRule = RebuildRule {
    id: "chromium_cache_data",
    owner: "Chromium/Electron/WebView2",
    path_contains: "\\cache\\cache_data",
    reason_ar: "",
    reason_en: "Chromium/Electron/WebView2 HTTP Cache_Data, rebuilt automatically",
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
fn cache_data_same_path_cannot_establish_offline_use_or_origin_rebuild() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    // App-shaped names are entirely hypothetical, not assertions of actual
    // content or behavior. Independent retention facts are not inputs.
    let triplets = [
        (
            "reader",
            ROOT,
            NOW - 120 * DAY,
            false,
            Some(&strong),
            NetRefLabel::KnownCache,
            [
                "cached response needed for cache-only read while offline",
                "closed disposable current source control",
                "current source availability unknown",
            ],
        ),
        (
            "research",
            r"g:\users\fixture\appdata\roaming\researchclient\profiles\fixture\cache\cache_data",
            0,
            true,
            None,
            NetRefLabel::Unknown,
            [
                "retained cached content avoids costly metered downloads",
                "closed disposable current source control",
                "owner/retention and online source unknown",
            ],
        ),
        (
            "offlinecatalog",
            r"g:\users\fixture\appdata\local\packages\offlinecatalog.fixture\localcache\ebwebview\default\cache\cache_data",
            NOW - DAY,
            false,
            Some(&strong),
            NetRefLabel::Unknown,
            [
                "needed prior representation, origin unavailable or changed",
                "closed disposable current source control",
                "current origin version and rebuild unknown",
            ],
        ),
        (
            "viewer",
            r"g:\users\fixture\appdata\roaming\imageviewer\cache\cache_data",
            NOW + DAY,
            true,
            None,
            NetRefLabel::KnownCache,
            [
                "retained response for history use; activity/clock incomparable",
                "closed disposable current source control",
                "actual freshness and current user need unknown",
            ],
        ),
    ];
    let mut matrix = [[0usize; 4]; 3];
    for (case, norm, newest, tag, model, reference, facts) in triplets {
        let rule = RebuildProof::match_rule_norm(norm).expect("existing category");
        assert_eq!(rule.id, LEGACY_HTTP.id);
        assert!(HardGuard::check_path_rules_norm(norm).is_allowed());
        let nr = net(reference);
        let mut tiers = Vec::new();
        for (truth, fact) in facts.into_iter().enumerate() {
            let (tier, matched) = RebuildProof::classify_path_rules_fast(
                norm,
                Some(rule),
                tag,
                newest,
                NOW,
                model,
                &nr,
            );
            assert_eq!(matched.map(|r| r.id), Some(LEGACY_HTTP.id));
            matrix[truth][col(tier)] += 1;
            tiers.push(tier);
            println!("HTTP_CACHE_DATA_CASE shape={case} truth={} hypothetical_fact={fact:?} tier={tier:?}",
                ["Keep","Remove","Unknown"][truth]);
        }
        assert!(tiers.windows(2).all(|w| w[0] == w[1]));
    }
    println!("HTTP_CACHE_DATA_MATRIX keep={:?} remove={:?} unknown={:?} false_safe={} identical_input_triplets=4",
        matrix[0],matrix[1],matrix[2],matrix[0][0]+matrix[2][0]);
    assert_eq!(matrix, [[0, 4, 0, 0]; 3]);
}

#[test]
fn cache_data_old_id_and_current_match_refuse_mock_reverify_before_guard() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let other = RebuildProof::match_rule_norm(COMPETING_D3D).unwrap();
    assert_eq!(other.id, "d3d_shadercache");
    assert!(!rule_requires_review(other));
    assert_eq!(current.id, LEGACY_HTTP.id);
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
        RebuildEvidence::Rule(&LEGACY_HTTP).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(other).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_HTTP).matches_current_at(COMPETING_D3D, g, t),
        RebuildEvidence::CacheDirTag([0; 32]).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_HTTP).matches_current(Some(&LEGACY_HTTP), t),
        RebuildEvidence::Rule(current).matches_current(Some(current), t),
    ];
    println!(
        "HTTP_CACHE_DATA_REVERIFY mock_results={result:?} guard_callbacks={} tag_callbacks={}",
        guard.get(),
        tag.get()
    );
    assert_eq!((result, guard.get(), tag.get()), ([false; 7], 0, 0));
}

#[test]
fn cache_data_actual_winning_scope_refuses_stale_prematch_and_preserves_veto() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let other = RebuildProof::match_rule_norm(COMPETING_D3D).unwrap();
    assert_eq!(other.id, "d3d_shadercache");
    assert!(!rule_requires_review(other));
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let mut non_safe = 0;
    let mut exact = 0;
    let mut mismatches = Vec::new();
    for (source, rule) in [
        ("current", Some(current)),
        ("legacy", Some(&LEGACY_HTTP)),
        ("competing", Some(other)),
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
                let expected_id = if expected == VerdictTier::Review {
                    Some(LEGACY_HTTP.id)
                } else {
                    None
                };
                if tier != VerdictTier::Safe {
                    non_safe += 1;
                }
                if matched.map(|r| r.id) == expected_id {
                    exact += 1;
                }
                if (tier, matched.map(|r| r.id)) != (expected, expected_id) {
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
        let (tier, rule) = RebuildProof::classify_path_rules_fast(
            ROOT,
            Some(current),
            true,
            0,
            NOW,
            Some(model),
            &net(reference),
        );
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(rule.is_none());
    }
    let lookalike = r"g:\users\fixture\appdata\local\readerapp\cache\cache_data-backup";
    let matched = RebuildProof::match_rule_norm(lookalike).unwrap();
    assert_eq!(matched.id, LEGACY_HTTP.id);
    let (tier, r) = RebuildProof::classify_path_rules_fast(
        lookalike,
        Some(matched),
        false,
        0,
        NOW,
        None,
        &default,
    );
    println!("HTTP_CACHE_DATA_PREMATCH total=16 non_safe={non_safe} exact_scope_or_none={exact} vetoes=3 legacy_lookalike={tier:?}");
    assert_eq!(
        (tier, r.map(|r| r.id)),
        (VerdictTier::Review, Some(LEGACY_HTTP.id))
    );
    assert!(mismatches.is_empty(), "stale prematch: {mismatches:?}");
    assert_eq!((non_safe, exact), (16, 16));
}

#[test]
fn cache_data_other_rules_keep_legacy_results_and_cloud_fence_remains() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let controls = [
        (
            r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
            Some("chrome_cache"),
            VerdictTier::Safe,
        ),
        (GPU, Some("chromium_gpucache"), VerdictTier::Review),
        (
            r"g:\users\fixture\appdata\local\rendererapp\grshadercache",
            Some("chromium_grshadercache"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\local\d3dscache",
            Some("d3d_shadercache"),
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage",
            Some("cloud_app_cachestorage"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\local\pip\cache",
            Some("pip_cache"),
            VerdictTier::Review,
        ),
        (
            r"g:\fixture\unknown-cache",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\users\fixture\appdata\local\readerapp\indexeddb\cache\cache_data",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
    ];
    for (path, id, tier) in controls {
        let (actual, matched) = RebuildProof::classify_path_rules_fast(
            path,
            RebuildProof::match_rule_norm(path),
            false,
            0,
            NOW,
            id.map(|_| &strong),
            &default,
        );
        assert_eq!((actual, matched.map(|r| r.id)), (tier, id), "{path}");
    }
    let prior_overlap =
        r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage\gpucache";
    let (tier, r) = RebuildProof::classify_path_rules_fast(
        prior_overlap,
        RebuildProof::match_rule_norm(prior_overlap),
        false,
        0,
        NOW,
        None,
        &default,
    );
    assert_eq!(
        (tier, r.map(|r| r.id)),
        (VerdictTier::Review, Some("chromium_gpucache"))
    );
    println!("HTTP_CACHE_DATA_OTHER_CONTROLS controls=8 legacy_other_safe=2 review=4 protected=2 grshader_control_now_review=true gpucache_control_now_review=true earlier_gpu_winner_now_review=true not_proof=true");
}

#[test]
fn cache_data_scope_winning_overlap_and_copy_refuse_rebuild_assumption() {
    let path =
        r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage\cache\cache_data";
    let rule = RebuildProof::match_rule_norm(path).unwrap();
    assert_eq!(
        (rule.id, rule.owner, rule.min_age_days),
        (LEGACY_HTTP.id, LEGACY_HTTP.owner, 0)
    );
    let (tier, r) = RebuildProof::classify_path_rules_fast(
        path,
        Some(rule),
        false,
        0,
        NOW,
        None,
        &net(NetRefLabel::Unknown),
    );
    println!(
        "HTTP_CACHE_DATA_WINNING_OVERLAP tier={tier:?} rule={:?} copy={:?}",
        r.map(|r| r.id),
        rule.reason_en
    );
    assert_eq!(
        (tier, r.map(|r| r.id)),
        (VerdictTier::Review, Some(LEGACY_HTTP.id))
    );
    for want in [
        "review only",
        "offline",
        "metered",
        "ownership",
        "retention",
        "source",
        "rebuild",
        "unverified",
    ] {
        assert!(rule.reason_en.contains(want), "{want}");
    }
    for want in [
        "للمراجعة فقط",
        "بدون إنترنت",
        "الملكية",
        "الاحتفاظ",
        "المصدر",
        "إعادة البناء",
        "غير متحققة",
    ] {
        assert!(rule.reason_ar.contains(want), "{want}");
    }
    assert!(!rule.reason_en.contains("automatically"));
}
