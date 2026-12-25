//! Pure hypothetical Chromium component CRX archive retention regression.
//! Chromium MAIN 94a6533c3062547e043f44890183db6b32cbb726: owner CrxCache,
//! differential/retained payload pipeline, per-component policy and updater lifecycle.
//! Independent synthetic facts are deliberately not classifier inputs.
//! No real browser, component package, profile, cache, network, device, or action.

use super::*;
use fadda_core::FolderClass;
use std::cell::Cell;

const ROOT: &str = r"g:\users\fixture\appdata\local\microsoft\edge\user data\component_crx_cache";
const SPOTIFY: &str = r"g:\users\fixture\appdata\local\spotify\component_crx_cache";
const NESTED: &str =
    r"g:\users\fixture\appdata\local\microsoft\edge\user data\component_crx_cache\archive";
const LOOKALIKE: &str = r"g:\users\fixture\appdata\local\sceneapp\component_crx_cache-backup";
const COMPETING: &str = r"g:\users\fixture\appdata\local\d3dscache";
const EARLIER: &str = r"g:\users\fixture\appdata\locallow\microsoft\cryptneturlcache\content\ordinary\appdata\local\sceneapp\component_crx_cache";
const EARLIER_RDP: &str =
    r"g:\users\fixture\appdata\local\microsoft\terminal server client\cache\component_crx_cache";
const EARLIER_HTTP: &str =
    r"g:\users\fixture\appdata\roaming\code\cache\cache_data\component_crx_cache";
const EARLIER_TEMP: &str = r"g:\users\fixture\appdata\local\temp\ordinary\component_crx_cache";
const LATER_CARGO: &str =
    r"g:\users\fixture\appdata\local\sceneapp\component_crx_cache\ordinary\.cargo\registry\cache";
const LATER_GPU: &str = r"g:\users\fixture\appdata\local\sceneapp\component_crx_cache\gpucache";
const NOW: u64 = 1_706_000_000;
const DAY: u64 = 86_400;

static LEGACY_COMPONENT: RebuildRule = RebuildRule {
    id: "chromium_component_crx_cache",
    owner: "Chromium/WebView2",
    path_contains: "\\component_crx_cache",
    reason_ar: "",
    reason_en: "Chromium component updater CRX archive cache, re-downloaded on demand",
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
fn component_crx_same_path_cannot_prove_update_retention_or_offline_availability() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    // Three identical-input hypothetical triads. Remove means the exact
    // owner's current inactive lifecycle, independent source and retention/
    // download budget were hypothetically verified. These are predeclared
    // facts outside this lexical classifier, never actual package observations.
    let triplets = [
        (
            "edge-shaped-root",
            ROOT,
            NOW - 40 * DAY,
            false,
            Some(&strong),
            NetRefLabel::KnownCache,
            [
                "retained component archive may be the current differential base during metered use",
                "owner confirmed no current update/retention need and independent source availability",
                "current owner, update queue and source availability unknown",
            ],
        ),
        (
            "spotify-shaped-root",
            SPOTIFY,
            0,
            true,
            None,
            NetRefLabel::Unknown,
            [
                "currently advertised retained archive still useful for a deferred update",
                "owner eviction eligibility and acceptable source/bandwidth hypothetically verified",
                "actual app cache owner/version and policy unknown",
            ],
        ),
        (
            "old-lexical-lookalike",
            LOOKALIKE,
            NOW - 365 * DAY,
            false,
            Some(&strong),
            NetRefLabel::Unknown,
            [
                "owner retained only available package despite old indexed age",
                "exact independent retained package and all current consumers hypothetically verified",
                "ordinary directory contents and retention unknown",
            ],
        ),
    ];
    let mut matrix = [[0usize; 4]; 3];
    for (shape, path, newest, tag, model, reference, facts) in triplets {
        let rule = RebuildProof::match_rule_norm(path).unwrap();
        assert_eq!(rule.id, LEGACY_COMPONENT.id);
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
            assert_eq!(matched.map(|r| r.id), Some(LEGACY_COMPONENT.id));
            matrix[truth][col(tier)] += 1;
            tiers.push(tier);
            println!(
                "COMPONENT_CRX_CASE shape={shape} truth={} hypothetical_fact={fact:?} tier={tier:?}",
                ["Keep", "Remove", "Unknown"][truth]
            );
        }
        assert!(tiers.windows(2).all(|w| w[0] == w[1]));
    }
    println!(
        "COMPONENT_CRX_MATRIX keep={:?} remove={:?} unknown={:?} false_safe={} identical_input_triplets=3",
        matrix[0],
        matrix[1],
        matrix[2],
        matrix[0][0] + matrix[2][0]
    );
    assert_eq!(matrix, [[0, 3, 0, 0]; 3]);
}

#[test]
fn component_crx_old_id_and_current_scope_refuse_mock_reverify_before_guard() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing = RebuildProof::match_rule_norm(COMPETING).unwrap();
    assert_eq!(current.id, LEGACY_COMPONENT.id);
    assert_eq!(competing.id, "d3d_shadercache");
    assert!(!rule_requires_review(competing));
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
        RebuildEvidence::Rule(&LEGACY_COMPONENT).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(competing).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_COMPONENT).matches_current_at(COMPETING, g, t),
        RebuildEvidence::CacheDirTag([0; 32]).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_COMPONENT).matches_current(Some(&LEGACY_COMPONENT), t),
        RebuildEvidence::Rule(current).matches_current(Some(current), t),
    ];
    println!(
        "COMPONENT_CRX_REVERIFY mock_results={result:?} guard_callbacks={} tag_callbacks={}",
        guard.get(),
        tag.get()
    );
    assert_eq!((result, guard.get(), tag.get()), ([false; 7], 0, 0));
}

#[test]
fn component_crx_winning_scope_refuses_stale_prematch_and_preserves_vetoes() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing = RebuildProof::match_rule_norm(COMPETING).unwrap();
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let mut non_safe = 0;
    let mut exact = 0;
    let mut mismatches = Vec::new();
    for (source, rule) in [
        ("current", Some(current)),
        ("legacy", Some(&LEGACY_COMPONENT)),
        ("competing", Some(competing)),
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
                    Some(LEGACY_COMPONENT.id)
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
        let (tier, matched) = RebuildProof::classify_path_rules_fast(
            ROOT,
            Some(current),
            true,
            0,
            NOW,
            Some(model),
            &net(reference),
        );
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(matched.is_none());
    }
    println!(
        "COMPONENT_CRX_PREMATCH total=16 non_safe={non_safe} exact_scope_or_none={exact} vetoes=3"
    );
    assert!(mismatches.is_empty(), "stale prematch: {mismatches:?}");
    assert_eq!((non_safe, exact), (16, 16));
}

#[test]
fn component_crx_unrelated_controls_and_earlier_rule_win_unchanged() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let controls = [
        (COMPETING, Some("d3d_shadercache"), VerdictTier::Safe),
        (
            r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
            Some("chrome_cache"),
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\appdata\roaming\opera software\opera gx stable\default\service worker\scriptcache",
            Some("chromium_sw_scriptcache"),
            VerdictTier::Safe,
        ),
        (
            r"g:\users\fixture\appdata\local\chromium\user data\default\shared dictionary\cache",
            Some("chromium_shared_dict_cache"),
            VerdictTier::Safe,
        ),
        // Existing earlier first-match scopes remain, not proof that their
        // underlying cache is independently rebuildable.
        (EARLIER, Some("win_cryptnet_urlcache"), VerdictTier::Safe),
        (
            EARLIER_RDP,
            Some("win_rdp_bitmap_cache"),
            VerdictTier::Review,
        ),
        (
            EARLIER_HTTP,
            Some("chromium_cache_data"),
            VerdictTier::Review,
        ),
        (EARLIER_TEMP, Some("user_temp"), VerdictTier::Review),
        (
            r"g:\users\fixture\.cargo\registry\cache",
            Some("cargo_cache"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\local\sceneapp\gpucache",
            Some("chromium_gpucache"),
            VerdictTier::Review,
        ),
        (
            r"g:\work\component_crx_cache",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\users\fixture\appdata\local\sceneapp\component_cache",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
    ];
    for (path, id, expect) in controls {
        let (tier, matched) = RebuildProof::classify_path_rules_fast(
            path,
            RebuildProof::match_rule_norm(path),
            false,
            0,
            NOW,
            id.map(|_| &strong),
            &default,
        );
        assert_eq!((tier, matched.map(|r| r.id)), (expect, id), "{path}");
    }
    println!("COMPONENT_CRX_OTHER_CONTROLS unchanged=12 other_legacy_safe=5 review=5 protected=2 earlier_cryptnet_rdp_http_temp_winners_unchanged=true not_proof=true");
}

#[test]
fn component_crx_exact_winning_scope_copy_acknowledges_differential_retention_and_cost() {
    let rule = RebuildProof::match_rule_norm(ROOT).unwrap();
    assert_eq!(
        (rule.id, rule.owner, rule.path_contains, rule.min_age_days),
        (
            LEGACY_COMPONENT.id,
            LEGACY_COMPONENT.owner,
            LEGACY_COMPONENT.path_contains,
            0
        )
    );
    let default = net(NetRefLabel::Unknown);
    let results: Vec<_> = [ROOT, SPOTIFY, NESTED, LOOKALIKE, LATER_CARGO, LATER_GPU]
        .into_iter()
        .map(|path| {
            let (tier, matched) = RebuildProof::classify_path_rules_fast(
                path,
                RebuildProof::match_rule_norm(path),
                false,
                0,
                NOW,
                None,
                &default,
            );
            (tier, matched.map(|r| r.id))
        })
        .collect();
    println!(
        "COMPONENT_CRX_SCOPE results={results:?} copy_en={:?}",
        rule.reason_en
    );
    assert_eq!(
        results,
        vec![(VerdictTier::Review, Some(LEGACY_COMPONENT.id)); 6]
    );
    assert!(rule_requires_review(rule));
    assert!(rule.reason_en.contains("component updater CRX archive"));
    assert!(rule.reason_en.contains("review only"));
    assert!(rule.reason_en.contains("current or differential updates"));
    assert!(rule.reason_en.contains("source availability"));
    assert!(rule.reason_en.contains("download bandwidth cost"));
    assert!(rule.reason_en.contains("unverified"));
    assert!(rule.reason_ar.contains("للمراجعة فقط"));
    assert!(rule.reason_ar.contains("تحديث تفاضلي"));
    assert!(!rule.reason_en.contains("re-downloaded on demand"));
    assert!(!review_only_cleanup_scope(EARLIER));
    assert!(review_only_cleanup_scope(EARLIER_RDP));
    assert!(review_only_cleanup_scope(EARLIER_HTTP));
    assert!(review_only_cleanup_scope(EARLIER_TEMP));
}
