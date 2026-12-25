//! Private, predeclared hypothetical retention/rebuild observations for the
//! existing cloud_app_cachestorage rule only. Not live app/profile IO.
//! Primary sources distinguish author-managed CacheStorage from HTTP disk
//! cache and show why current offline usefulness cannot follow from a path:
//! https://w3c.github.io/ServiceWorker/ (§5, §5.2)
//! https://developer.chrome.com/docs/workbox/modules/workbox-precaching
//! https://developer.chrome.com/docs/workbox/managing-fallback-responses
//! https://www.electronjs.org/docs/latest/api/session
//! https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.core.corewebview2browsingdatakinds
//! No implementation, API action, app-specific real behavior or owner proof.

use super::*;
use fadda_core::FolderClass;
use std::cell::Cell;

const ROOT: &str = r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage";
const GPU: &str = r"g:\users\fixture\appdata\local\google\chrome\user data\default\gpucache";
const COMPETING_D3D: &str = r"g:\users\fixture\appdata\local\d3dscache";
const NOW: u64 = 1_703_000_000;
const DAY: u64 = 86_400;

static LEGACY_CLOUD: RebuildRule = RebuildRule {
    id: "cloud_app_cachestorage",
    owner: "Cloud Electron/WebView2 App",
    path_contains: "\\cachestorage",
    reason_ar: "",
    reason_en: "Cloud-backed app Service Worker CacheStorage, re-fetched from server",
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
fn cache_storage_same_path_does_not_prove_offline_retention_or_server_rebuild() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    // Four new app-shaped paths, not older heldout paths. In each triad,
    // identical actual lexical inputs, distinct hypothetical facts only.
    // No assertion that these particular actual apps use these hypothetical
    // contents; the standard permits offline/app-managed cache behavior.
    let triplets = [
        (
            "code-shaped",
            ROOT,
            NOW - 180 * DAY,
            false,
            Some(&strong),
            NetRefLabel::KnownCache,
            [
                "owner-retains offline precached material",
                "closed disposable current online source control",
                "offline dependency unknown",
            ],
        ),
        (
            "perplexity-shaped",
            r"g:\users\fixture\appdata\roaming\perplexity\partitions\fixture\service worker\cachestorage",
            0,
            true,
            None,
            NetRefLabel::Unknown,
            [
                "retained offline fallback; unavailable network",
                "closed disposable current online source control",
                "source availability and retention unknown",
            ],
        ),
        (
            "olk-shaped",
            r"g:\users\fixture\appdata\local\microsoft\olk\ebwebview\default\service worker\cachestorage",
            NOW - DAY,
            false,
            Some(&strong),
            NetRefLabel::Unknown,
            [
                "app-script-managed material needed by user offline",
                "closed disposable current online source control",
                "owner and current activity unknown",
            ],
        ),
        (
            "claude-shaped",
            r"g:\users\fixture\appdata\roaming\claude\service worker\cachestorage",
            NOW + 2 * DAY,
            true,
            None,
            NetRefLabel::KnownCache,
            [
                "locally created response retained by owner; no verified reproduction",
                "closed disposable current online source control",
                "rebuild or activity unknown",
            ],
        ),
    ];
    let mut matrix = [[0usize; 4]; 3];
    for (case, norm, newest, tag, model, reference, facts) in triplets {
        let rule = RebuildProof::match_rule_norm(norm).expect("existing lexical category");
        assert_eq!(rule.id, LEGACY_CLOUD.id);
        assert!(HardGuard::check_path_rules_norm(norm).is_allowed());
        let netref = net(reference);
        let mut observed = Vec::new();
        for (truth, fact) in facts.into_iter().enumerate() {
            let (tier, matched) = RebuildProof::classify_path_rules_fast(
                norm,
                Some(rule),
                tag,
                newest,
                NOW,
                model,
                &netref,
            );
            assert_eq!(matched.map(|r| r.id), Some(LEGACY_CLOUD.id));
            matrix[truth][col(tier)] += 1;
            observed.push(tier);
            println!("CLOUD_STORAGE_CASE app_shape={case} truth={} hypothetical_fact={fact:?} tier={tier:?}",
                ["Keep","Remove","Unknown"][truth]);
        }
        assert!(observed.windows(2).all(|w| w[0] == w[1]));
    }
    let false_safe = matrix[0][0] + matrix[2][0];
    println!("CLOUD_STORAGE_MATRIX keep={:?} remove={:?} unknown={:?} false_safe={false_safe} matched_app_triplets=4",
        matrix[0],matrix[1],matrix[2]);
    assert_eq!(matrix, [[0, 4, 0, 0]; 3]);
}

#[test]
fn cache_storage_legacy_id_and_current_scope_refuse_mock_reverify_before_guard() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing = RebuildProof::match_rule_norm(COMPETING_D3D).unwrap();
    assert_eq!(competing.id, "d3d_shadercache");
    assert!(!rule_requires_review(competing));
    assert_eq!(current.id, LEGACY_CLOUD.id);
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
    // Private pure evidence reducer, no token created, no real guard or IO.
    let results = [
        RebuildEvidence::Rule(current).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_CLOUD).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(competing).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_CLOUD).matches_current_at(COMPETING_D3D, g, t),
        RebuildEvidence::CacheDirTag([0; 32]).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_CLOUD).matches_current(Some(&LEGACY_CLOUD), t),
        RebuildEvidence::Rule(current).matches_current(Some(current), t),
    ];
    println!(
        "CLOUD_STORAGE_REVERIFY mock_results={results:?} guard_callbacks={} tag_callbacks={}",
        guard.get(),
        tag.get()
    );
    assert_eq!((results, guard.get(), tag.get()), ([false; 7], 0, 0));
}

#[test]
fn cache_storage_existing_match_scope_rejects_stale_prematch_without_expanding_match() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let other = RebuildProof::match_rule_norm(COMPETING_D3D).unwrap();
    assert_eq!(other.id, "d3d_shadercache");
    assert!(!rule_requires_review(other));
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let mut mismatches = Vec::new();
    let mut non_safe = 0;
    let mut exact = 0;
    for (source, rule) in [
        ("current", Some(current)),
        ("old", Some(&LEGACY_CLOUD)),
        ("other", Some(other)),
        ("absent", None),
    ] {
        for tag in [false, true] {
            for model in [None, Some(&strong)] {
                let (tier, matched) = RebuildProof::classify_path_rules_fast(
                    ROOT,
                    rule,
                    tag,
                    NOW - 30 * DAY,
                    NOW,
                    model,
                    &default,
                );
                let expect = if rule.is_none() && tag {
                    VerdictTier::ProtectedOrUnknown
                } else {
                    VerdictTier::Review
                };
                let expect_id = if expect == VerdictTier::Review {
                    Some(LEGACY_CLOUD.id)
                } else {
                    None
                };
                if tier != VerdictTier::Safe {
                    non_safe += 1;
                }
                if matched.map(|r| r.id) == expect_id {
                    exact += 1;
                }
                if (tier, matched.map(|r| r.id)) != (expect, expect_id) {
                    mismatches.push((source, tag, model.is_some(), tier, matched.map(|r| r.id)));
                }
            }
        }
    }
    let personal = ai(FolderClass::PersonalData, 0.0, 0.999, false);
    for (ai, ref_label) in [
        (&strong, NetRefLabel::KnownSystem),
        (&strong, NetRefLabel::KnownUserData),
        (&personal, NetRefLabel::Unknown),
    ] {
        let (tier, rule) = RebuildProof::classify_path_rules_fast(
            ROOT,
            Some(current),
            true,
            0,
            NOW,
            Some(ai),
            &net(ref_label),
        );
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(rule.is_none());
    }
    let lookalike = r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage-backup";
    let previous_match = RebuildProof::match_rule_norm(lookalike).unwrap();
    assert_eq!(previous_match.id, LEGACY_CLOUD.id);
    let (tier, rule) = RebuildProof::classify_path_rules_fast(
        lookalike,
        Some(previous_match),
        false,
        0,
        NOW,
        None,
        &default,
    );
    println!("CLOUD_STORAGE_PREMATCH total=16 non_safe={non_safe} exact_scope_or_none={exact} vetoes=3 legacy_lexical_lookalike_tier={tier:?}");
    assert_eq!(
        (tier, rule.map(|r| r.id)),
        (VerdictTier::Review, Some(LEGACY_CLOUD.id))
    );
    assert!(mismatches.is_empty(), "stale prematch: {mismatches:?}");
    assert_eq!((non_safe, exact), (16, 16));
}

#[test]
fn cache_storage_other_rules_and_existing_overlap_remain_legacy_not_proven_safe() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let controls = [
        (GPU, Some("chromium_gpucache"), VerdictTier::Review),
        (
            r"g:\users\fixture\appdata\local\d3dscache",
            Some("d3d_shadercache"),
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
            Some("chrome_cache"),
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\appdata\roaming\code\cache\cache_data",
            Some("chromium_cache_data"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\roaming\code\service worker\scriptcache",
            Some("chromium_sw_scriptcache"),
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\appdata\local\pip\cache",
            Some("pip_cache"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\roaming\unlistedtestapp\service worker\cachestorage",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\users\fixture\appdata\roaming\code\indexeddb\cachestorage",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\users\fixture\appdata\roaming\code\local storage\cachestorage",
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
    // Preserve this same earlier-rule path and winning ID. The subsequent
    // independent GPUCache rule correction makes it Review; not disposal proof.
    let overlap = r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage\gpucache";
    let matched = RebuildProof::match_rule_norm(overlap).unwrap();
    assert_eq!(matched.id, "chromium_gpucache");
    let (tier, r) = RebuildProof::classify_path_rules_fast(
        overlap,
        Some(matched),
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
    println!("CLOUD_STORAGE_OTHER_CONTROLS controls=9 safe_legacy_controls=3 review=3 protected=3 http_cache_data_control_now_review=true gpucache_control_now_review=true earlier_gpu_winner_now_review=true overlap_is_not_disposal_proof=true");
}

#[test]
fn cache_storage_copy_states_app_managed_offline_use_and_unknown_rebuild() {
    let rule = RebuildProof::match_rule_norm(ROOT).unwrap();
    assert_eq!(
        (rule.id, rule.owner, rule.min_age_days),
        (LEGACY_CLOUD.id, LEGACY_CLOUD.owner, 0)
    );
    println!("CLOUD_STORAGE_COPY reason_en={:?}", rule.reason_en);
    for wanted in [
        "review only",
        "app-managed",
        "offline",
        "Ownership",
        "retention",
        "rebuild",
        "unverified",
    ] {
        assert!(rule.reason_en.contains(wanted), "{wanted}");
    }
    for wanted in [
        "للمراجعة فقط",
        "التطبيق",
        "بدون إنترنت",
        "الملكية",
        "الاحتفاظ",
        "إعادة البناء",
        "غير متحققة",
    ] {
        assert!(rule.reason_ar.contains(wanted), "{wanted}");
    }
    assert!(!rule.reason_en.contains("re-fetched from server"));
}
