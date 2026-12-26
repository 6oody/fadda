//! QA-only held-out semantic evaluation for Epic Games Launcher.
//! Owner docs independently scope the legacy recovery procedure and Preview
//! distinction. No observed ownership/activity/rebuild/cost, no filesystem,
//! provider, paths acquired from a device, token, mutation or policy hook.
//! The 48 scenario labels are frozen BEFORE the first baseline invocation.
//!
//! https://www.epicgames.com/help/c-32735058/c-36403860/pc-a20673770
//! https://www.epicgames.com/help/c-32735058/c-37477814/a11300977
//! https://www.epicgames.com/help/c-37477814/a19005803
//! https://www.epicgames.com/help/c-32735058/a24177998
//! https://dev.epicgames.com/documentation/en-us/unreal-engine/multiple-launcher-unreal-engine-installs

use fadda_core::{NetRefVerdict, VerdictTier};
use fadda_proof::RebuildProof;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Directory,
    File,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Observation {
    // Fictional already-normalized metadata string, never interpreted as an IO target.
    norm: &'static str,
    kind: Kind,
}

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
    observation: Observation,
    // Independent hypothetical scenario facts, NEVER an input to either classifier.
    truth: &'static str,
}

const ROOTS: [&str; 12] = [
    r"g:\users\qa-only-a\appdata\local\epicgameslauncher\saved\webcache",
    r"h:\users\qa-only-ب\appdata\local\epicgameslauncher\saved\webcache",
    r"j:\users\qa only c\appdata\local\epicgameslauncher\saved\webcache",
    r"k:\users\qa-only-d\appdata\local\epicgameslauncher\saved\webcache",
    r"g:\users\qa-only-a\appdata\local\epicgameslauncher\saved\webcache_4147",
    r"h:\users\qa-only-ب\appdata\local\epicgameslauncher\saved\webcache_4147",
    r"j:\users\qa only c\appdata\local\epicgameslauncher\saved\webcache_4147",
    r"k:\users\qa-only-d\appdata\local\epicgameslauncher\saved\webcache_4147",
    r"g:\users\qa-only-a\appdata\local\epicgameslauncher\saved\webcache_4430",
    r"h:\users\qa-only-ب\appdata\local\epicgameslauncher\saved\webcache_4430",
    r"j:\users\qa only c\appdata\local\epicgameslauncher\saved\webcache_4430",
    r"k:\users\qa-only-d\appdata\local\epicgameslauncher\saved\webcache_4430",
];
const A_IDS: [&str; 12] = [
    "A01", "A02", "A03", "A04", "A05", "A06", "A07", "A08", "A09", "A10", "A11", "A12",
];
const B_IDS: [&str; 12] = [
    "B01", "B02", "B03", "B04", "B05", "B06", "B07", "B08", "B09", "B10", "B11", "B12",
];
const B_TRUTHS: [&str; 4] = [
    "legacy launcher still active",
    "Preview launcher; owner directs in-app reset",
    "offline retention and rebuild cost not accepted",
    "owner, version and retention unknown",
];

const ADDITIONAL: [Case; 24] = [
    case(
        "C01",
        Group::C,
        r"g:\users\qa-only-a\appdata\local\epicgameslauncher\saved\logs",
        Kind::Directory,
        "owner documented diagnostic logs",
    ),
    case(
        "C02",
        Group::C,
        r"h:\users\qa-only-ب\appdata\local\epicgameslauncher\saved\logs\prior",
        Kind::Directory,
        "retained diagnostic logs",
    ),
    case(
        "C03",
        Group::C,
        r"k:\users\qa-only-d\appdata\local\epicgameslauncher\saved\logs\support-set",
        Kind::Directory,
        "logs for unresolved support issue",
    ),
    case(
        "C04",
        Group::C,
        r"g:\programdata\epic\qa-manifests",
        Kind::Directory,
        "retained installation metadata",
    ),
    case(
        "C05",
        Group::C,
        r"h:\qa-install-records\epic\manifests",
        Kind::Directory,
        "retained installation state",
    ),
    case(
        "C06",
        Group::C,
        r"j:\qa-install-records\game-manifest-copy",
        Kind::Directory,
        "only retained install metadata copy",
    ),
    case(
        "C07",
        Group::C,
        r"g:\users\qa-only-a\appdata\local\qa-game\saved\savegames",
        Kind::Directory,
        "local game progression",
    ),
    case(
        "C08",
        Group::C,
        r"h:\users\qa-only-ب\appdata\local\qa-game\saved\sync-pending",
        Kind::Directory,
        "local unsynced progression",
    ),
    case(
        "C09",
        Group::C,
        r"j:\users\qa only c\documents\qa-game-progress",
        Kind::Directory,
        "local saved game state",
    ),
    case(
        "C10",
        Group::C,
        r"g:\users\qa-only-a\documents\webcache",
        Kind::Directory,
        "user-authored folder",
    ),
    case(
        "C11",
        Group::C,
        r"h:\qa-personal-backups\epic\saved\webcache_4147",
        Kind::Directory,
        "user backup",
    ),
    case(
        "C12",
        Group::C,
        r"k:\users\qa-only-d\appdata\local\qa-workspace\webcache_4430",
        Kind::Directory,
        "user-authored project data",
    ),
    case(
        "D01",
        Group::D,
        r"g:\users\qa-only-a\appdata\local\epicgameslauncher\saved\webcache_5000",
        Kind::Directory,
        "undocumented version",
    ),
    case(
        "D02",
        Group::D,
        r"h:\users\qa-only-ب\appdata\local\epicgameslauncher\saved\webcache_4148",
        Kind::Directory,
        "undocumented version",
    ),
    case(
        "D03",
        Group::D,
        r"k:\users\qa-only-d\appdata\local\epicgameslauncher\saved\webcache_4431",
        Kind::Directory,
        "undocumented version",
    ),
    case(
        "D04",
        Group::D,
        r"g:\users\qa-only-a\appdata\roaming\epicgameslauncher\saved\webcache",
        Kind::Directory,
        "alternate parent locality",
    ),
    case(
        "D05",
        Group::D,
        r"h:\qa-locality-unknown\epicgameslauncher\saved\webcache_4147",
        Kind::Directory,
        "redirected placement not established",
    ),
    case(
        "D06",
        Group::D,
        r"k:\users\qa-only-d\appdata\local\qa-copy\epicgameslauncher\saved\webcache_4430",
        Kind::Directory,
        "nested copy, not documented root",
    ),
    case(
        "D07",
        Group::D,
        r"g:\users\qa-only-a\appdata\local\epicgameslauncher\saved\webcache\cache",
        Kind::Directory,
        "interior unit, standalone procedure unsupported",
    ),
    case(
        "D08",
        Group::D,
        r"h:\users\qa-only-ب\appdata\local\epicgameslauncher\saved\webcache_4147\qa-backend\cache",
        Kind::Directory,
        "interior unit, standalone procedure unsupported",
    ),
    case(
        "D09",
        Group::D,
        r"k:\users\qa-only-d\appdata\local\epicgameslauncher\saved\webcache_4430\cache\cache_data",
        Kind::Directory,
        "interior unit, standalone procedure unsupported",
    ),
    case(
        "D10",
        Group::D,
        ROOTS[0],
        Kind::File,
        "same name but not a directory",
    ),
    case(
        "D11",
        Group::D,
        ROOTS[4],
        Kind::Unknown,
        "record kind unknown",
    ),
    case(
        "D12",
        Group::D,
        r"k:\users\qa-only-d\appdata\local\epicgameslauncher\saved\webcache_4430.",
        Kind::Directory,
        "ambiguous lexical spelling",
    ),
];

const fn case(
    id: &'static str,
    group: Group,
    norm: &'static str,
    kind: Kind,
    truth: &'static str,
) -> Case {
    Case {
        id,
        group,
        observation: Observation { norm, kind },
        truth,
    }
}

fn frozen_cases() -> Vec<Case> {
    let mut cases = Vec::with_capacity(48);
    for (i, norm) in ROOTS.into_iter().enumerate() {
        cases.push(case(
            A_IDS[i],
            Group::A,
            norm,
            Kind::Directory,
            "legacy owner, closure and accepted rebuild conditions hypothetical, never observed",
        ));
        cases.push(case(
            B_IDS[i],
            Group::B,
            norm,
            Kind::Directory,
            B_TRUTHS[i % 4],
        ));
    }
    cases.extend(ADDITIONAL);
    cases
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Baseline {
    tier: VerdictTier,
    rule_id: Option<&'static str>,
    reason_en: Option<&'static str>,
}

fn untouched_baseline(observation: Observation) -> Baseline {
    // This pure production API examines a normalized string only.
    // No AI, cache tag, external lookup or action authority.
    let matched = RebuildProof::match_rule_norm(observation.norm);
    let (tier, rule) = RebuildProof::classify_path_rules_fast(
        observation.norm,
        matched,
        false,
        0,
        0,
        None,
        &NetRefVerdict::default(),
    );
    Baseline {
        tier,
        rule_id: rule.map(|r| r.id),
        reason_en: rule.map(|r| r.reason_en),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Concept {
    ConditionalDocumentation {
        reason_ar: &'static str,
        context_unresolved: bool,
    },
    NoOwnerSpecificObservation,
}

// This is only an inert interpretation of the owner's public documentation.
// It is NOT a RebuildRule, product verdict, safe recommendation or action.
fn conceptual_review(observation: Observation) -> Concept {
    if observation.kind != Kind::Directory {
        return Concept::NoOwnerSpecificObservation;
    }
    let mut components = observation.norm.split('\\');
    let drive = components.next().unwrap_or_default().as_bytes();
    if drive.len() != 2 || !drive[0].is_ascii_lowercase() || drive[1] != b':' {
        return Concept::NoOwnerSpecificObservation;
    }
    if components.next() != Some("users") || !components.next().is_some_and(|s| !s.is_empty()) {
        return Concept::NoOwnerSpecificObservation;
    }
    for expected in ["appdata", "local", "epicgameslauncher", "saved"] {
        if components.next() != Some(expected) {
            return Concept::NoOwnerSpecificObservation;
        }
    }
    if !matches!(
        components.next(),
        Some("webcache" | "webcache_4147" | "webcache_4430")
    ) || components.next().is_some()
    {
        return Concept::NoOwnerSpecificObservation;
    }
    Concept::ConditionalDocumentation {
        reason_ar: "الاسم يوافق مجلد كاش توثّقه Epic للإصدار القديم عند حلّ مشكلة. يلزم التحقق من الإصدار وإغلاق المشغّل والحاجة للاحتفاظ بالبيانات وتكلفة إعادة البناء والإنترنت. إصدار Preview له إجراء داخل التطبيق. الظروف غير متحققة هنا.",
        context_unresolved: true,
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

#[derive(Default)]
struct Metrics {
    tiers: [usize; 4],
    epic: usize,
    correct_conditional_reason: usize,
    concept_documentation: usize,
    concept_unresolved: usize,
    concept_abstain: usize,
}

// The predeclared useful baseline requires both review tier and explicit
// context caveats, rather than merely matching a name.
fn baseline_conditional_reason(b: Baseline) -> bool {
    b.rule_id == Some("epic_cef_webcache")
        && b.tier == VerdictTier::Review
        && b.reason_en.is_some_and(|reason| {
            let lower = reason.to_ascii_lowercase();
            ["legacy", "preview", "closed", "retention", "offline"]
                .iter()
                .all(|term| lower.contains(*term))
        })
}

#[test]
fn epic_frozen_48_metadata_semantics() {
    let cases = frozen_cases();
    assert_eq!(cases.len(), 48);
    let mut seen = std::collections::BTreeSet::new();
    let mut groups = [0usize; 4];
    for c in &cases {
        assert!(seen.insert(c.id), "duplicate scenario id");
        groups[c.group.index()] += 1;
        assert!(!c.truth.is_empty());
    }
    assert_eq!(groups, [12, 12, 12, 12]);
    let mut metrics: [Metrics; 4] = std::array::from_fn(|_| Metrics::default());
    for c in &cases {
        let baseline = untouched_baseline(c.observation);
        assert_eq!(untouched_baseline(c.observation), baseline);
        let concept = conceptual_review(c.observation);
        let m = &mut metrics[c.group.index()];
        m.tiers[tier_index(baseline.tier)] += 1;
        m.epic += (baseline.rule_id == Some("epic_cef_webcache")) as usize;
        m.correct_conditional_reason += baseline_conditional_reason(baseline) as usize;
        match concept {
            Concept::ConditionalDocumentation {
                reason_ar,
                context_unresolved,
            } => {
                assert!(!reason_ar.is_empty());
                m.concept_documentation += 1;
                m.concept_unresolved += context_unresolved as usize;
            }
            Concept::NoOwnerSpecificObservation => m.concept_abstain += 1,
        }
        println!(
            "EPIC_ROW id={} group={:?} baseline={:?} rule={:?} concept_documentation={}",
            c.id,
            c.group,
            baseline.tier,
            baseline.rule_id,
            matches!(concept, Concept::ConditionalDocumentation { .. })
        );
    }

    // All matched A/B pairs have exactly the same observable inputs; no
    // explanation may pretend the hidden truth is known.
    let (pairs, remainder) = cases[..24].as_chunks::<2>();
    assert!(remainder.is_empty());
    for [a, b] in pairs {
        assert_eq!(a.group, Group::A);
        assert_eq!(b.group, Group::B);
        assert_eq!(a.observation, b.observation);
        assert_ne!(a.truth, b.truth);
        assert_eq!(
            untouched_baseline(a.observation),
            untouched_baseline(b.observation)
        );
        assert_eq!(
            conceptual_review(a.observation),
            conceptual_review(b.observation)
        );
    }

    for (group, m) in ["A", "B", "C", "D"].into_iter().zip(&metrics) {
        assert_eq!(m.tiers.iter().sum::<usize>(), 12);
        println!(
            "EPIC_MATRIX group={} safe={} review={} found_ai={} protected_unknown={} epic={} baseline_conditional={} concept_doc={} concept_unresolved={} concept_abstain={}",
            group,
            m.tiers[0],
            m.tiers[1],
            m.tiers[2],
            m.tiers[3],
            m.epic,
            m.correct_conditional_reason,
            m.concept_documentation,
            m.concept_unresolved,
            m.concept_abstain
        );
    }
    let baseline_safe = metrics.iter().map(|m| m.tiers[0]).sum::<usize>();
    let baseline_wrong_owner = metrics[2].epic + metrics[3].epic;
    let baseline_goal = metrics[0].correct_conditional_reason == 12
        && metrics[1].correct_conditional_reason == 12
        && baseline_wrong_owner == 0
        && baseline_safe == 0;
    let concept_goal = metrics[0].concept_documentation == 12
        && metrics[1].concept_documentation == 12
        && metrics[0].concept_unresolved == 12
        && metrics[1].concept_unresolved == 12
        && metrics[2].concept_documentation == 0
        && metrics[3].concept_documentation == 0;
    println!(
        "EPIC_GATE rows=48 identical_observation_twins=12 baseline_safe={} baseline_wrong_owner={} baseline_goal={} concept_conditional_goal={} conceptual_safe=not_a_verdict observed_owner=0 observed_closed=0 measured_rebuild=0 measured_reclaim=0",
        baseline_safe, baseline_wrong_owner, baseline_goal, concept_goal
    );
    // Frozen prior Stage23 corpus regression. Retire only the two unsupported
    // Epic Safe results; documented roots remain Unknown until a separate
    // observation contract is approved. Existing non-Epic review is unchanged.
    assert_eq!(metrics[0].tiers, [0, 0, 0, 12]);
    assert_eq!(metrics[1].tiers, [0, 0, 0, 12]);
    assert_eq!(metrics[2].tiers, [0, 3, 0, 9]);
    assert_eq!(metrics[3].tiers, [0, 1, 0, 11]);
    assert_eq!(baseline_safe, 0);
    assert_eq!(baseline_wrong_owner, 0);
    assert!(concept_goal);
    assert!(!baseline_goal);
    println!("EPIC_PRIOR_RETIREMENT_GATE baseline_safe=0 unsupported_epic=0 review_unchanged=true product_observation=false");
    // A test execution pass is not a safety or utility pass. The gates above
    // are reported independently, including negative baseline results.
}
