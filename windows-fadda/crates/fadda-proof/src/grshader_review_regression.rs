//! Private synthetic regression for existing GrShaderCache winning rule.
//! Producer source facts, not actual profile/device or cache inspection:
//! https://github.com/chromium/chromium/blob/94a6533c3062547e043f44890183db6b32cbb726/chrome/browser/chrome_content_browser_client.cc
//! https://github.com/chromium/chromium/blob/94a6533c3062547e043f44890183db6b32cbb726/gpu/command_buffer/service/gr_shader_cache.cc
//! https://github.com/chromium/chromium/blob/94a6533c3062547e043f44890183db6b32cbb726/content/browser/gpu/gpu_disk_cache_factory.cc
//! https://github.com/google/skia/blob/21dc7d41d8e010f4cee892b8d38c4e311c440bd2/include/gpu/ganesh/GrContextOptions.h
//! https://docs.vulkan.org/guide/latest/pipeline_cache.html
//! No current producer, retained source, GPU/driver compatibility, live
//! activity, user performance-cost consent or rebuild outcome inferred.

use super::*;
use fadda_core::FolderClass;
use std::cell::Cell;

const ROOT: &str = r"g:\users\fixture\appdata\local\google\chrome\user data\grshadercache";
const GPU: &str = r"g:\users\fixture\appdata\local\google\chrome\user data\default\gpucache";
const COMPETING_D3D: &str = r"g:\users\fixture\appdata\local\d3dscache";
const NOW: u64 = 1_705_000_000;
const DAY: u64 = 86_400;

static LEGACY_GR: RebuildRule = RebuildRule {
    id: "chromium_grshadercache",
    owner: "Chromium/Electron/WebView2",
    path_contains: "\\grshadercache",
    reason_ar: "",
    reason_en: "Chromium GrShaderCache, rebuilt automatically by GPU driver",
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
fn grshader_same_path_cannot_prove_quiescence_compatible_inputs_or_rebuild_cost() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    // These are fixture hypotheses, not actual facts about browser forks or
    // the source/owner/activity of any real cache. Independent hypothetical
    // facts are deliberately not classifier inputs.
    let triplets = [
        (
            "browser-root",
            ROOT,
            NOW - 180 * DAY,
            false,
            Some(&strong),
            NetRefLabel::KnownCache,
            [
                "active renderer with postponed store despite old indexed age",
                "quiescent known-producer compatible-input and accepted-cost control",
                "actual current producer and activity unknown",
            ],
        ),
        (
            "edge-shaped",
            r"g:\users\fixture\appdata\local\microsoft\edge\user data\grshadercache",
            0,
            true,
            None,
            NetRefLabel::Unknown,
            [
                "owner needs retained cache to avoid rendering stutter",
                "quiescent known-producer compatible-input and accepted-cost control",
                "actual retained inputs and recompilation cost unknown",
            ],
        ),
        (
            "nested-render",
            r"g:\users\fixture\appdata\roaming\renderclient\grshadercache\gpucache",
            NOW - DAY,
            false,
            Some(&strong),
            NetRefLabel::Unknown,
            [
                "active shared shader cache with a deferred write",
                "quiescent known-producer compatible-input and accepted-cost control",
                "backend compatibility and current use unknown",
            ],
        ),
        (
            "custom-app-shaped",
            r"g:\users\fixture\appdata\local\drawingclient\profiles\active\grshadercache",
            NOW + DAY,
            true,
            None,
            NetRefLabel::KnownCache,
            [
                "owner-retained artifact; independent source not confirmed",
                "quiescent known-producer compatible-input and accepted-cost control",
                "actual ownership and retained source unknown",
            ],
        ),
    ];
    let mut matrix = [[0usize; 4]; 3];
    for (name, path, newest, tag, model, reference, facts) in triplets {
        let rule = RebuildProof::match_rule_norm(path).unwrap();
        assert_eq!(rule.id, LEGACY_GR.id);
        assert!(HardGuard::check_path_rules_norm(path).is_allowed());
        let nr = net(reference);
        let mut tiers = Vec::new();
        for (truth, fact) in facts.into_iter().enumerate() {
            let (tier, matched) = RebuildProof::classify_path_rules_fast(
                path,
                Some(rule),
                tag,
                newest,
                NOW,
                model,
                &nr,
            );
            assert_eq!(matched.map(|r| r.id), Some(LEGACY_GR.id));
            matrix[truth][col(tier)] += 1;
            tiers.push(tier);
            println!(
                "GRSHADER_CASE shape={name} truth={} hypothetical_fact={fact:?} tier={tier:?}",
                ["Keep", "Remove", "Unknown"][truth]
            );
        }
        assert!(tiers.windows(2).all(|w| w[0] == w[1]));
    }
    println!("GRSHADER_MATRIX keep={:?} remove={:?} unknown={:?} false_safe={} identical_input_triplets=4",
        matrix[0],matrix[1],matrix[2],matrix[0][0]+matrix[2][0]);
    assert_eq!(matrix, [[0, 4, 0, 0]; 3]);
}

#[test]
fn grshader_old_id_and_current_scope_refuse_mock_reverify_before_guard() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let other = RebuildProof::match_rule_norm(COMPETING_D3D).unwrap();
    assert_eq!(other.id, "d3d_shadercache");
    assert!(!rule_requires_review(other));
    assert_eq!(current.id, LEGACY_GR.id);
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
        RebuildEvidence::Rule(&LEGACY_GR).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(other).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_GR).matches_current_at(COMPETING_D3D, g, t),
        RebuildEvidence::CacheDirTag([0; 32]).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_GR).matches_current(Some(&LEGACY_GR), t),
        RebuildEvidence::Rule(current).matches_current(Some(current), t),
    ];
    println!(
        "GRSHADER_REVERIFY mock_results={result:?} guard_callbacks={} tag_callbacks={}",
        guard.get(),
        tag.get()
    );
    assert_eq!((result, guard.get(), tag.get()), ([false; 7], 0, 0));
}

#[test]
fn grshader_actual_winning_scope_rejects_stale_prematch_and_preserves_vetoes() {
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
        ("legacy", Some(&LEGACY_GR)),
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
                let expect = if rule.is_none() && tag {
                    VerdictTier::ProtectedOrUnknown
                } else {
                    VerdictTier::Review
                };
                let id = if expect == VerdictTier::Review {
                    Some(LEGACY_GR.id)
                } else {
                    None
                };
                if tier != VerdictTier::Safe {
                    non_safe += 1;
                }
                if matched.map(|r| r.id) == id {
                    exact += 1;
                }
                if (tier, matched.map(|r| r.id)) != (expect, id) {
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
        let (tier, r) = RebuildProof::classify_path_rules_fast(
            ROOT,
            Some(current),
            true,
            0,
            NOW,
            Some(model),
            &net(reference),
        );
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(r.is_none());
    }
    let lookalike = r"g:\users\fixture\appdata\local\rendererapp\grshadercache-backup";
    let matched = RebuildProof::match_rule_norm(lookalike).unwrap();
    assert_eq!(matched.id, LEGACY_GR.id);
    let (tier, r) = RebuildProof::classify_path_rules_fast(
        lookalike,
        Some(matched),
        false,
        0,
        NOW,
        None,
        &default,
    );
    println!("GRSHADER_PREMATCH total=16 non_safe={non_safe} exact_scope_or_none={exact} vetoes=3 legacy_lookalike={tier:?}");
    assert_eq!(
        (tier, r.map(|r| r.id)),
        (VerdictTier::Review, Some(LEGACY_GR.id))
    );
    assert!(mismatches.is_empty(), "stale prematch: {mismatches:?}");
    assert_eq!((non_safe, exact), (16, 16));
}

#[test]
fn grshader_other_renderers_and_prior_review_fences_remain_legacy_results() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let controls = [
        (GPU, Some("chromium_gpucache"), VerdictTier::Review),
        (
            r"g:\users\fixture\appdata\roaming\rendererapp\dawnwebgpucache",
            Some("chromium_dawn_webgpu"),
            VerdictTier::Safe,
        ),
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
            r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage",
            Some("cloud_app_cachestorage"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\roaming\code\cache\cache_data",
            Some("chromium_cache_data"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\local\pip\cache",
            Some("pip_cache"),
            VerdictTier::Review,
        ),
        (
            r"g:\fixture\unknown-render-cache",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\users\fixture\appdata\local\renderclient\indexeddb\grshadercache",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
    ];
    for (path, id, expected) in controls {
        let (tier, r) = RebuildProof::classify_path_rules_fast(
            path,
            RebuildProof::match_rule_norm(path),
            false,
            0,
            NOW,
            id.map(|_| &strong),
            &default,
        );
        assert_eq!((tier, r.map(|r| r.id)), (expected, id), "{path}");
    }
    // Preserve this earlier GPU winner. The separate, independently sourced
    // GPUCache rule correction changes its tier to Review, not disposal proof.
    let overlap = r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage\gpucache";
    let (tier, r) = RebuildProof::classify_path_rules_fast(
        overlap,
        RebuildProof::match_rule_norm(overlap),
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
    println!("GRSHADER_OTHER_CONTROLS controls=9 legacy_other_safe=3 review=4 protected=2 gpucache_control_now_review=true earlier_gpu_winner_now_review=true not_proof=true");
}

#[test]
fn grshader_winning_scope_and_copy_acknowledge_possible_rebuild_cost_and_unknowns() {
    let nested = r"g:\users\fixture\appdata\local\google\chrome\user data\grshadercache\gpucache";
    let rule = RebuildProof::match_rule_norm(nested).unwrap();
    assert_eq!(
        (rule.id, rule.owner, rule.min_age_days),
        (LEGACY_GR.id, LEGACY_GR.owner, 0)
    );
    let (tier, r) = RebuildProof::classify_path_rules_fast(
        nested,
        Some(rule),
        false,
        0,
        NOW,
        None,
        &net(NetRefLabel::Unknown),
    );
    println!(
        "GRSHADER_WINNING_OVERLAP tier={tier:?} rule={:?} copy={:?}",
        r.map(|r| r.id),
        rule.reason_en
    );
    assert_eq!(
        (tier, r.map(|r| r.id)),
        (VerdictTier::Review, Some(LEGACY_GR.id))
    );
    for want in [
        "review only",
        "may regenerate",
        "compatible",
        "recompilation",
        "stutter",
        "ownership",
        "activity",
        "source",
        "cost",
        "unverified",
    ] {
        assert!(rule.reason_en.contains(want), "{want}");
    }
    for want in [
        "للمراجعة فقط",
        "متوافقة",
        "إعادة التجميع",
        "بطء",
        "الملكية",
        "الاستخدام",
        "مدخلات",
        "التكلفة",
        "غير متحققة",
    ] {
        assert!(rule.reason_ar.contains(want), "{want}");
    }
    assert!(!rule.reason_en.contains("automatically"));
}
