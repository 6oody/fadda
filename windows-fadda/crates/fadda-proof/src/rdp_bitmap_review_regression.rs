//! Pure hypothetical persistent RDP bitmap cache retention regression.
//! Microsoft MS-RDPBCGR, MS-RDPEGDI, RDS performance tuning, and client lifecycle docs.
//! Persistence can reduce retransmission across connections; a path and age
//! cannot establish current owner/activity, server availability or accepted cost.
//! Independent synthetic facts are deliberately not classifier inputs.
//! No real remote session, client cache, bitmap content, device, network, or action.

use super::*;
use fadda_core::FolderClass;
use std::cell::Cell;

const ROOT: &str = r"g:\users\fixture\appdata\local\microsoft\terminal server client\cache";
const NESTED: &str = r"g:\users\fixture\appdata\local\microsoft\terminal server client\cache\bitmaps";
const LOOKALIKE: &str = r"g:\users\fixture\appdata\local\microsoft\terminal server client\cache-backup";
const COMPETING: &str = r"g:\users\fixture\appdata\local\d3dscache";
const EARLIER: &str = r"g:\users\fixture\appdata\locallow\microsoft\cryptneturlcache\content\ordinary\appdata\local\microsoft\terminal server client\cache";
const EARLIER_TEMP: &str = r"g:\users\fixture\appdata\local\temp\ordinary\appdata\local\microsoft\terminal server client\cache";
const LATER_CARGO: &str = r"g:\users\fixture\appdata\local\microsoft\terminal server client\cache\ordinary\.cargo\registry\cache";
const LATER_GPU: &str = r"g:\users\fixture\appdata\local\microsoft\terminal server client\cache\gpucache";
const NOW: u64 = 1_706_000_000;
const DAY: u64 = 86_400;

static LEGACY_RDP: RebuildRule = RebuildRule {
    id: "win_rdp_bitmap_cache",
    owner: "Windows Remote Desktop",
    path_contains: "\\appdata\\local\\microsoft\\terminal server client\\cache",
    reason_ar: "",
    reason_en: "RDP bitmap cache, rebuilt automatically on connect",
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
fn rdp_bitmap_same_path_cannot_prove_reconnect_retention_or_bandwidth_cost() {
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    // Three identical-input hypothetical triads. Remove means all relevant
    // clients are quiescent, exact owner/retention and available remote source
    // established, and user accepted reconnect bandwidth cost. These are
    // predeclared hypothetical facts outside this lexical classifier.
    let triplets = [
        (
            "conventional-root",
            ROOT,
            NOW - 40 * DAY,
            false,
            Some(&strong),
            NetRefLabel::KnownCache,
            [
                "persistent images still needed for reconnect on metered connection",
                "all relevant sessions quiescent, server available, accepted cost hypothetically verified",
                "current owner, retention and reconnect network cost unknown",
            ],
        ),
        (
            "bitmap-child",
            NESTED,
            NOW - 15 * DAY,
            true,
            None,
            NetRefLabel::Unknown,
            [
                "client auto-reconnect may still reuse this cache despite disconnection",
                "all relevant sessions quiescent, source and owner cost hypothetically verified",
                "current client/session and server availability unknown",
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
                "owner retains local remote-rendered material despite old age",
                "owner, disposable contents and acceptable reconnect cost hypothetically verified",
                "ordinary directory content and retention unknown",
            ],
        ),
    ];
    let mut matrix = [[0usize; 4]; 3];
    for (shape, path, newest, tag, model, reference, facts) in triplets {
        let rule = RebuildProof::match_rule_norm(path).unwrap();
        assert_eq!(rule.id, LEGACY_RDP.id);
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
            assert_eq!(matched.map(|r| r.id), Some(LEGACY_RDP.id));
            matrix[truth][col(tier)] += 1;
            tiers.push(tier);
            println!(
                "RDP_BITMAP_CASE shape={shape} truth={} hypothetical_fact={fact:?} tier={tier:?}",
                ["Keep", "Remove", "Unknown"][truth]
            );
        }
        assert!(tiers.windows(2).all(|w| w[0] == w[1]));
    }
    println!(
        "RDP_BITMAP_MATRIX keep={:?} remove={:?} unknown={:?} false_safe={} identical_input_triplets=3",
        matrix[0],
        matrix[1],
        matrix[2],
        matrix[0][0] + matrix[2][0]
    );
    assert_eq!(matrix, [[0, 3, 0, 0]; 3]);
}

#[test]
fn rdp_bitmap_old_id_and_current_scope_refuse_mock_reverify_before_guard() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing = RebuildProof::match_rule_norm(COMPETING).unwrap();
    assert_eq!(current.id, LEGACY_RDP.id);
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
        RebuildEvidence::Rule(&LEGACY_RDP).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(competing).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_RDP).matches_current_at(COMPETING, g, t),
        RebuildEvidence::CacheDirTag([0; 32]).matches_current_at(ROOT, g, t),
        RebuildEvidence::Rule(&LEGACY_RDP).matches_current(Some(&LEGACY_RDP), t),
        RebuildEvidence::Rule(current).matches_current(Some(current), t),
    ];
    println!(
        "RDP_BITMAP_REVERIFY mock_results={result:?} guard_callbacks={} tag_callbacks={}",
        guard.get(),
        tag.get()
    );
    assert_eq!((result, guard.get(), tag.get()), ([false; 7], 0, 0));
}

#[test]
fn rdp_bitmap_winning_scope_refuses_stale_prematch_and_preserves_vetoes() {
    let current = RebuildProof::match_rule_norm(ROOT).unwrap();
    let competing = RebuildProof::match_rule_norm(COMPETING).unwrap();
    let strong = ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = net(NetRefLabel::Unknown);
    let mut non_safe = 0;
    let mut exact = 0;
    let mut mismatches = Vec::new();
    for (source, rule) in [
        ("current", Some(current)),
        ("legacy", Some(&LEGACY_RDP)),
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
                    Some(LEGACY_RDP.id)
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
        "RDP_BITMAP_PREMATCH total=16 non_safe={non_safe} exact_scope_or_none={exact} vetoes=3"
    );
    assert!(mismatches.is_empty(), "stale prematch: {mismatches:?}");
    assert_eq!((non_safe, exact), (16, 16));
}

#[test]
fn rdp_bitmap_unrelated_controls_and_earlier_rule_win_unchanged() {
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
            r"g:\users\fixture\appdata\locallow\microsoft\cryptneturlcache\content",
            Some("win_cryptnet_urlcache"),
            VerdictTier::Safe,
        ),
        // Keep earlier first-match scopes unchanged, not independently proven.
        (
            EARLIER,
            Some("win_cryptnet_urlcache"),
            VerdictTier::Safe,
        ),
        (EARLIER_TEMP, Some("user_temp"), VerdictTier::Review),
        (
            r"g:\users\fixture\.cargo\registry\cache",
            Some("cargo_cache"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\local\rendererapp\gpucache",
            Some("chromium_gpucache"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\local\pip\cache",
            Some("pip_cache"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\abc.default\cache2",
            Some("firefox_cache2"),
            VerdictTier::Review,
        ),
        (
            r"g:\users\fixture\appdata\local\microsoft\terminal server client",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\users\fixture\appdata\local\microsoft\remote desktop client\cache",
            None,
            VerdictTier::ProtectedOrUnknown,
        ),
        (
            r"g:\work\rdp-cache",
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
    println!("RDP_BITMAP_OTHER_CONTROLS unchanged=12 other_legacy_safe=4 review=5 protected=3 earlier_cryptnet_and_temp_winners_unchanged=true not_proof=true");
}

#[test]
fn rdp_bitmap_exact_winning_scope_copy_acknowledges_persistence_and_cost() {
    let rule = RebuildProof::match_rule_norm(ROOT).unwrap();
    assert_eq!(
        (rule.id, rule.owner, rule.path_contains, rule.min_age_days),
        (
            LEGACY_RDP.id,
            LEGACY_RDP.owner,
            LEGACY_RDP.path_contains,
            0
        )
    );
    let default = net(NetRefLabel::Unknown);
    let results: Vec<_> = [ROOT, NESTED, LOOKALIKE, LATER_CARGO, LATER_GPU]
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
        "RDP_BITMAP_SCOPE results={results:?} copy_en={:?}",
        rule.reason_en
    );
    assert_eq!(
        results,
        vec![(VerdictTier::Review, Some(LEGACY_RDP.id)); 5]
    );
    assert!(rule_requires_review(rule));
    assert!(rule.reason_en.contains("persistent bitmap"));
    assert!(rule.reason_en.contains("review only"));
    assert!(rule.reason_en.contains("network retransmission"));
    assert!(rule.reason_en.contains("server availability"));
    assert!(rule.reason_en.contains("bandwidth cost"));
    assert!(rule.reason_en.contains("unverified"));
    assert!(rule.reason_ar.contains("للمراجعة فقط"));
    assert!(rule.reason_ar.contains("الشبكة"));
    assert!(!rule.reason_en.contains("rebuilt automatically on connect"));
    assert!(!review_only_cleanup_scope(EARLIER));
    assert!(review_only_cleanup_scope(EARLIER_TEMP));
}
