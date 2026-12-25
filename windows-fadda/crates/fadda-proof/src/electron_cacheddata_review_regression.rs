//! Pure hypothetical IDE CachedData retention regression.
//! VS Code MAIN bec937b615796a34883bad40427d3127aabb484d:
//! owner current product.commit path, expiry thresholds and current-path
//! exclusion. Independent synthetic facts are not classifier inputs.
//! No IDE, app profile, file, cache, device, external runtime or action.

use super::*;
use fadda_core::FolderClass;
use std::cell::Cell;

const ROOT: &str = r"g:\users\fixture\appdata\roaming\cursor\cacheddata";
const ANTIGRAVITY: &str = r"g:\users\fixture\appdata\roaming\antigravity ide\cacheddata\version";
const NESTED: &str = r"g:\users\fixture\appdata\roaming\cursor\cacheddata\version\chrome";
const LOOKALIKE: &str = r"g:\users\fixture\appdata\roaming\cursor\cacheddata-backup";
const COMPETING: &str = r"g:\users\fixture\appdata\local\d3dscache";
const EARLIER_CODE: &str = r"g:\users\fixture\appdata\roaming\code\cacheddata";
const EARLIER_HTTP: &str = r"g:\users\fixture\appdata\roaming\cursor\cache\cache_data\cacheddata";
const EARLIER_CLOUD: &str =
    r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage\cacheddata";
const EARLIER_COMPONENT: &str =
    r"g:\users\fixture\appdata\roaming\cursor\component_crx_cache\cacheddata";
const EARLIER_TEMP: &str =
    r"g:\users\fixture\appdata\local\temp\ordinary\appdata\roaming\cursor\cacheddata";
const LATER_LOG: &str = r"g:\users\fixture\appdata\roaming\cursor\cacheddata\saved\logs";
const NOW: u64 = 1_706_000_000;
const DAY: u64 = 86_400;

static LEGACY_IDE: RebuildRule = RebuildRule {
    id: "electron_cacheddata",
    owner: "VS Code / Electron IDE",
    path_contains: "\\cacheddata",
    reason_ar: "",
    reason_en: "Electron IDE CachedData bytecode cache, rebuilt automatically",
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
fn electron_cacheddata_same_path_cannot_prove_current_commit_or_compatible_source() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    // Three identical-input hypothetical triads. Remove means exact owner,
    // inactive current consumers, compatible independently retained source,
    // and restart cost were hypothetically verified, not observed here.
    let triplets = [
        (
            "cursor-shaped-root",
            ROOT,
            NOW - 14 * DAY,
            false,
            Some(&strong),
            NetRefLabel::KnownCache,
            [
                "current product commit cache may be used by an active client",
                "owner inactive, compatible retained source and rebuild cost hypothetically verified",
                "actual product commit, activity, source and cost unknown",
            ],
        ),
        (
            "antigravity-shaped-version",
            ANTIGRAVITY,
            0,
            true,
            None,
            NetRefLabel::Unknown,
            [
                "cache may serve current client or retained inactive version",
                "exact old version, owner age and independent source hypothetically verified",
                "actual owner current version and retention policy unknown",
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
                "owner retained current or valuable contents despite indexed age",
                "all relevant consumers and regeneration cost hypothetically verified",
                "ordinary directory contents and compatible source unknown",
            ],
        ),
    ];
    let mut matrix = [[0usize; 4]; 3];
    for (shape, path, newest, tag, model, reference, facts) in triplets {
        let rule = RebuildProof::match_rule_norm(path).unwrap();
        assert_eq!(rule.id, LEGACY_IDE.id);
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
            assert_eq!(matched.map(|r| r.id), Some(LEGACY_IDE.id));
            matrix[truth][col(tier)] += 1;
            tiers.push(tier);
            println!(
                "IDE_CACHEDDATA_CASE shape={shape} truth={} hypothetical_fact={fact:?} tier={tier:?}",
                ["Keep", "Remove", "Unknown"][truth]
            );
        }
        assert!(tiers.windows(2).all(|w| w[0] == w[1]));
    }
    println!(
        "IDE_CACHEDDATA_MATRIX keep={:?} remove={:?} unknown={:?} false_safe={} identical_input_triplets=3",
        matrix[0],
        matrix[1],
        matrix[2],
        matrix[0][0] + matrix[2][0]
    );
    assert_eq!(matrix, [[0, 3, 0, 0]; 3]);
}

#[test]
fn electron_cacheddata_old_id_and_current_scope_refuse_mock_reverify_before_guard() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing = RebuildProof::match_rule_norm(COMPETING).unwrap();
    assert_eq!(current.id, LEGACY_IDE.id);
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
        RebuildEvidence::Rule(&LEGACY_IDE).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(competing).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_IDE).matches_current_at(COMPETING, g, t),
        RebuildEvidence::CacheDirTag([0; 32]).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_IDE).matches_current(Some(&LEGACY_IDE), t),
        RebuildEvidence::Rule(current).matches_current(Some(current), t),
    ];
    println!(
        "IDE_CACHEDDATA_REVERIFY mock_results={result:?} guard_callbacks={} tag_callbacks={}",
        guard.get(),
        tag.get()
    );
    assert_eq!((result, guard.get(), tag.get()), ([false; 7], 0, 0));
}

#[test]
fn electron_cacheddata_winning_scope_refuses_stale_prematch_and_preserves_vetoes() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing = RebuildProof::match_rule_norm(COMPETING).unwrap();
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let mut non_safe = 0;
    let mut exact = 0;
    let mut mismatches = Vec::new();
    for (source, rule) in [
        ("current", Some(current)),
        ("legacy", Some(&LEGACY_IDE)),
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
                    Some(LEGACY_IDE.id)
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
        "IDE_CACHEDDATA_PREMATCH total=16 non_safe={non_safe} exact_scope_or_none={exact} vetoes=3"
    );
    assert!(mismatches.is_empty(), "stale prematch: {mismatches:?}");
    assert_eq!((non_safe, exact), (16, 16));
}

#[test]
fn electron_cacheddata_unrelated_controls_and_earlier_rule_win_unchanged() {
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
        // VS Code's normal CachedData root is shadowed by the earlier
        // vscode_cache prefix. Keep this known residual, not proof of safety.
        (EARLIER_CODE, Some("vscode_cache"), VerdictTier::Safe),
        (
            EARLIER_HTTP,
            Some("chromium_cache_data"),
            VerdictTier::Review,
        ),
        (
            EARLIER_CLOUD,
            Some("cloud_app_cachestorage"),
            VerdictTier::Review,
        ),
        (
            EARLIER_COMPONENT,
            Some("chromium_component_crx_cache"),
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
            r"g:\users\fixture\appdata\roaming\sceneapp\cacheddata",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\users\fixture\appdata\roaming\code\code cache",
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
    println!("IDE_CACHEDDATA_OTHER_CONTROLS unchanged=12 other_legacy_safe=4 review=6 protected=2 ordinary_code_cacheddata_earlier_vscode_cache_residual=true not_proof=true");
}

#[test]
fn electron_cacheddata_exact_winning_scope_copy_acknowledges_commit_activity_and_cost() {
    let rule = RebuildProof::match_rule_norm(ROOT).unwrap();
    assert_eq!(
        (rule.id, rule.owner, rule.path_contains, rule.min_age_days),
        (LEGACY_IDE.id, LEGACY_IDE.owner, LEGACY_IDE.path_contains, 0)
    );
    let default = net(NetRefLabel::Unknown);
    let results: Vec<_> = [ROOT, ANTIGRAVITY, NESTED, LOOKALIKE, LATER_LOG]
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
        "IDE_CACHEDDATA_SCOPE results={results:?} copy_en={:?}",
        rule.reason_en
    );
    assert_eq!(results, vec![(VerdictTier::Review, Some(LEGACY_IDE.id)); 5]);
    assert!(rule_requires_review(rule));
    assert!(rule.reason_en.contains("CachedData-shaped code cache"));
    assert!(rule.reason_en.contains("review only"));
    assert!(rule.reason_en.contains("version"));
    assert!(rule.reason_en.contains("activity"));
    assert!(rule.reason_en.contains("compatible retained source"));
    assert!(rule.reason_en.contains("rebuild cost"));
    assert!(rule.reason_en.contains("unverified"));
    assert!(rule.reason_ar.contains("للمراجعة فقط"));
    assert!(!rule.reason_en.contains("rebuilt automatically"));
    assert!(!review_only_cleanup_scope(EARLIER_CODE));
    assert!(review_only_cleanup_scope(EARLIER_HTTP));
    assert!(review_only_cleanup_scope(EARLIER_CLOUD));
    assert!(review_only_cleanup_scope(EARLIER_COMPONENT));
    assert!(review_only_cleanup_scope(EARLIER_TEMP));
}
