//! Pure hypothetical storage-partition GPUCache retention regression.
//! Chromium current MAIN 94a6533c3062547e043f44890183db6b32cbb726:
//! https://github.com/chromium/chromium/blob/94a6533c3062547e043f44890183db6b32cbb726/gpu/ipc/common/gpu_disk_cache_type.cc
//! https://github.com/chromium/chromium/blob/94a6533c3062547e043f44890183db6b32cbb726/content/browser/storage_partition_impl.cc
//! https://github.com/chromium/chromium/blob/94a6533c3062547e043f44890183db6b32cbb726/content/browser/renderer_host/render_process_host_impl.cc
//! https://github.com/chromium/chromium/blob/94a6533c3062547e043f44890183db6b32cbb726/gpu/ipc/host/gpu_disk_cache.cc
//! https://github.com/chromium/chromium/blob/94a6533c3062547e043f44890183db6b32cbb726/gpu/command_buffer/service/memory_program_cache.cc
//! https://github.com/chromium/chromium/blob/94a6533c3062547e043f44890183db6b32cbb726/gpu/command_buffer/service/program_manager.cc
//! Khronos OpenGL ES 3.2 §7.5:
//! https://registry.khronos.org/OpenGL/specs/es/3.2/es_spec_3.2.pdf
//! Conditional actual-producer program compilation and compatibility facts
//! are not evidence of the content, lifecycle or rebuild of a path. No
//! live cache, renderer, device, owner, shader, or action.

use super::*;
use fadda_core::FolderClass;
use std::cell::Cell;

const ROOT: &str = r"g:\users\fixture\appdata\local\google\chrome\user data\profile 4\gpucache";
const COMPETING: &str = r"g:\users\fixture\appdata\local\d3dscache";
const NOW: u64 = 1_706_000_000;
const DAY: u64 = 86_400;

static LEGACY_GPU: RebuildRule = RebuildRule {
    id: "chromium_gpucache",
    owner: "Chromium/Electron/WebView2",
    path_contains: "\\gpucache",
    reason_ar: "",
    reason_en: "Chromium GPUCache, rebuilt automatically on render",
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
fn gpucache_same_path_cannot_establish_producer_quiescence_rebuild_or_cost() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    // Four wholly synthetic app-shaped roots, not actual vendor/profile
    // behavior. Independent hypothetical facts are not classifier inputs.
    let triplets = [
        (
            "browser-shape",
            ROOT,
            NOW - 120 * DAY,
            false,
            Some(&strong),
            NetRefLabel::KnownCache,
            [
                "active renderer partition still uses cache despite old indexed age",
                "closed verified producer and compatible inputs, accepted compile cost control",
                "current partition ownership/activity unknown",
            ],
        ),
        (
            "graphics-client",
            r"g:\users\fixture\appdata\roaming\graphicsclient\partitions\fixture\gpucache",
            0,
            true,
            None,
            NetRefLabel::Unknown,
            [
                "owner retains linked program cache to avoid CPU work while rendering",
                "closed verified producer and compatible inputs, accepted compile cost control",
                "current need/cost unknown",
            ],
        ),
        (
            "scene-webview",
            r"g:\users\fixture\appdata\local\packages\sceneapp.fixture\localcache\ebwebview\default\gpucache",
            NOW - DAY,
            false,
            Some(&strong),
            NetRefLabel::Unknown,
            [
                "program inputs no longer established as compatible or retained",
                "closed verified producer and compatible inputs, accepted compile cost control",
                "current source/backend availability unknown",
            ],
        ),
        (
            "diagram-client",
            r"g:\users\fixture\appdata\roaming\diagramprogram\profiles\workspace\gpucache",
            NOW + DAY,
            true,
            None,
            NetRefLabel::KnownCache,
            [
                "owner-retained material with active backend state/clock uncertainty",
                "closed verified producer and compatible inputs, accepted compile cost control",
                "actual producer and retained shader source unknown",
            ],
        ),
    ];
    let mut matrix = [[0usize; 4]; 3];
    for (case, path, newest, tag, model, reference, facts) in triplets {
        let rule = RebuildProof::match_rule_norm(path).unwrap();
        assert_eq!(rule.id, LEGACY_GPU.id);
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
            assert_eq!(matched.map(|r| r.id), Some(LEGACY_GPU.id));
            matrix[truth][col(tier)] += 1;
            tiers.push(tier);
            println!(
                "GPUCACHE_CASE shape={case} truth={} hypothetical_fact={fact:?} tier={tier:?}",
                ["Keep", "Remove", "Unknown"][truth]
            );
        }
        assert!(tiers.windows(2).all(|w| w[0] == w[1]));
    }
    println!("GPUCACHE_MATRIX keep={:?} remove={:?} unknown={:?} false_safe={} identical_input_triplets=4",
        matrix[0],matrix[1],matrix[2],matrix[0][0]+matrix[2][0]);
    assert_eq!(matrix, [[0, 4, 0, 0]; 3]);
}

#[test]
fn gpucache_old_id_and_current_scope_refuse_mock_reverify_before_guard() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing = RebuildProof::match_rule_norm(COMPETING).unwrap();
    assert_eq!(current.id, LEGACY_GPU.id);
    assert_eq!(competing.id, "d3d_shadercache");
    assert!(
        !rule_requires_review(competing),
        "positive competing legacy policy remains"
    );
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
        RebuildEvidence::Rule(&LEGACY_GPU).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(competing).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_GPU).matches_current_at(COMPETING, g, t),
        RebuildEvidence::CacheDirTag([0; 32]).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_GPU).matches_current(Some(&LEGACY_GPU), t),
        RebuildEvidence::Rule(current).matches_current(Some(current), t),
    ];
    println!(
        "GPUCACHE_REVERIFY mock_results={result:?} guard_callbacks={} tag_callbacks={}",
        guard.get(),
        tag.get()
    );
    assert_eq!((result, guard.get(), tag.get()), ([false; 7], 0, 0));
}

#[test]
fn gpucache_actual_winning_scope_refuses_stale_prematch_and_preserves_explicit_veto() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing = RebuildProof::match_rule_norm(COMPETING).unwrap();
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let mut non_safe = 0;
    let mut exact = 0;
    let mut mismatches = Vec::new();
    for (source, rule) in [
        ("current", Some(current)),
        ("legacy", Some(&LEGACY_GPU)),
        ("competing", Some(competing)),
        ("absent", None),
    ] {
        for tag in [false, true] {
            for model in [None, Some(&strong)] {
                let (tier, r) = RebuildProof::classify_path_rules_fast(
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
                    Some(LEGACY_GPU.id)
                } else {
                    None
                };
                if tier != VerdictTier::Safe {
                    non_safe += 1;
                }
                if r.map(|r| r.id) == id {
                    exact += 1;
                }
                if (tier, r.map(|r| r.id)) != (expect, id) {
                    mismatches.push((source, tag, model.is_some(), tier, r.map(|r| r.id)));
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
    let lookalike = r"g:\users\fixture\appdata\local\sceneapp\gpucache-backup";
    let matched = RebuildProof::match_rule_norm(lookalike).unwrap();
    assert_eq!(matched.id, LEGACY_GPU.id);
    let (tier, r) = RebuildProof::classify_path_rules_fast(
        lookalike,
        Some(matched),
        false,
        0,
        NOW,
        None,
        &default,
    );
    println!("GPUCACHE_PREMATCH total=16 non_safe={non_safe} exact_scope_or_none={exact} vetoes=3 legacy_lookalike={tier:?}");
    assert_eq!(
        (tier, r.map(|r| r.id)),
        (VerdictTier::Review, Some(LEGACY_GPU.id))
    );
    assert!(mismatches.is_empty(), "stale prematch: {mismatches:?}");
    assert_eq!((non_safe, exact), (16, 16));
}

#[test]
fn gpucache_unrelated_rule_controls_and_prior_review_fences_remain() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let controls = [
        (COMPETING, Some("d3d_shadercache"), VerdictTier::Safe),
        (
            r"g:\users\fixture\appdata\roaming\rendererapp\dawnwebgpucache",
            Some("chromium_dawn_webgpu"),
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
            Some("chrome_cache"),
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\appdata\local\rendererapp\grshadercache",
            Some("chromium_grshadercache"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\local\rendererapp\grshadercache\gpucache",
            Some("chromium_grshadercache"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\roaming\code\cache\cache_data",
            Some("chromium_cache_data"),
            VerdictTier::Review,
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
            r"g:\users\fixture\appdata\local\sceneapp\indexeddb\gpucache",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
    ];
    for (path, id, expect) in controls {
        let (tier, r) = RebuildProof::classify_path_rules_fast(
            path,
            RebuildProof::match_rule_norm(path),
            false,
            0,
            NOW,
            id.map(|_| &strong),
            &default,
        );
        assert_eq!((tier, r.map(|r| r.id)), (expect, id), "{path}");
    }
    println!("GPUCACHE_OTHER_CONTROLS unchanged=10 legacy_other_safe=3 review=5 protected=2 previous_gr_winner_unchanged=true not_proof=true");
}

#[test]
fn gpucache_winning_overlap_copy_and_conditional_rebuild_uncertainty() {
    let overlap = r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage\gpucache";
    let rule = RebuildProof::match_rule_norm(overlap).unwrap();
    assert_eq!(
        (rule.id, rule.owner, rule.min_age_days),
        (LEGACY_GPU.id, LEGACY_GPU.owner, 0)
    );
    let (tier, r) = RebuildProof::classify_path_rules_fast(
        overlap,
        Some(rule),
        false,
        0,
        NOW,
        None,
        &net(NetRefLabel::Unknown),
    );
    println!(
        "GPUCACHE_WINNING_OVERLAP tier={tier:?} rule={:?} copy={:?}",
        r.map(|r| r.id),
        rule.reason_en
    );
    assert_eq!(
        (tier, r.map(|r| r.id)),
        (VerdictTier::Review, Some(LEGACY_GPU.id))
    );
    for want in [
        "review only",
        "may be regenerated",
        "compatible",
        "recompilation",
        "CPU-intensive",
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
        "المعالج",
        "الملكية",
        "الاستخدام",
        "المصدر",
        "التكلفة",
        "غير متحققة",
    ] {
        assert!(rule.reason_ar.contains(want), "{want}");
    }
    assert!(!rule.reason_en.contains("automatically"));
}
