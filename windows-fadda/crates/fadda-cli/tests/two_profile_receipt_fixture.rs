//! Pure contract for joining two owned-profile receipts, not a producer or benchmark.
//! The opaque volume IDs are fabricated. A future hosted caller must independently
//! prove scope ownership, exact file witness provenance, and unchanged sources.

use fadda_ui::profile_advisory::ObservationRule::{self, FirefoxCache, UserTemp};
use std::collections::BTreeMap;

type FileRow = (&'static str, u64);
type AdvisoryRow = (&'static str, (ObservationRule, u32, u64));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Scope {
    root: &'static str,
    volume_id: u32,
}

#[derive(Clone, Copy)]
struct ExpectedProfile {
    scope: Scope,
    files: &'static [FileRow],
    observations: &'static [AdvisoryRow],
    omitted: u32,
}

// Independently labeled 5/8-file smoke profiles from assert_recommendations_ci.ps1.
// Exact path spelling and logical length are evidence, not just matching totals.
const EXPECTED: [ExpectedProfile; 2] = [
    ExpectedProfile {
        scope: Scope {
            root: r"X:\Users\fadda-recs-a",
            volume_id: 17,
        },
        files: &[
            (r"appdata\local\temp\a.tmp", 4_096),
            (r"appdata\local\temp\b.tmp", 2_048),
            (r"documents\appdata\local\temp\keep.txt", 8_192),
            (r"documents\work\keep.txt", 12_288),
            (
                r"appdata\local\synthetic-app\crashpad\reports\old.dmp",
                16_384,
            ),
        ],
        observations: &[(r"appdata\local\temp", (UserTemp, 2, 6_144))],
        omitted: 0,
    },
    ExpectedProfile {
        scope: Scope {
            root: r"Y:\Users\fadda-recs-b",
            volume_id: 29,
        },
        files: &[
            (r"appdata\local\temp\b.tmp", 8_192),
            (
                r"appdata\local\mozilla\firefox\profiles\fixture.default\cache2\entries\0123456789abcdef0123456789abcdef01234567",
                32_768,
            ),
            (
                r"appdata\local\mozilla\firefox\profiles\fixture.default\cache2-backup\keep.bin",
                16_384,
            ),
            (
                r"appdata\roaming\mozilla\firefox\profiles\fixture.default\cache2\keep.bin",
                24_576,
            ),
            (r"documents\appdata\local\temp\keep.txt", 12_288),
            (r"documents\work\keep.txt", 20_480),
            (
                r"appdata\local\mozilla\firefox\profiles\indexed.default\cache2\index",
                4_096,
            ),
            (
                r"appdata\local\mozilla\firefox\profiles\indexed.default\cache2\entries\0123456789abcdef0123456789abcdef01234567",
                32_768,
            ),
        ],
        observations: &[
            (r"appdata\local\temp", (UserTemp, 1, 8_192)),
            (
                r"appdata\local\mozilla\firefox\profiles\indexed.default\cache2",
                (FirefoxCache, 2, 36_864),
            ),
        ],
        omitted: 1,
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Exhausted,
    Unfinished,
    Skipped,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Coverage {
    skipped: Option<u32>,
    directory_open_errors: Option<u32>,
    iteration_errors: Option<u32>,
    metadata_errors: Option<u32>,
}

const COMPLETE: Coverage = Coverage {
    skipped: Some(0),
    directory_open_errors: Some(0),
    iteration_errors: Some(0),
    metadata_errors: Some(0),
};

#[derive(Clone)]
struct Inventory {
    scope: Scope,
    end: End,
    coverage: Coverage,
    files: Vec<FileRow>,
}

#[derive(Clone)]
struct Advisory {
    scope: Scope,
    actionable: bool,
    omitted: Option<u32>,
    rows: Vec<AdvisoryRow>,
}

#[derive(Debug, PartialEq, Eq)]
enum Reject {
    AmbiguousAdmission,
    MissingOrExtraReceipt,
    ScopeBinding,
    IncompleteInventory,
    InventoryManifest,
    AdvisoryManifest,
}

fn one_for<T>(receipts: &[T], scope: Scope, binding: impl Fn(&T) -> Scope) -> Result<&T, Reject> {
    let mut found = receipts.iter().filter(|r| binding(r) == scope);
    match (found.next(), found.next()) {
        (Some(receipt), None) => Ok(receipt),
        _ => Err(Reject::ScopeBinding),
    }
}

fn exact_rows<T: Copy + Eq>(actual: &[(&str, T)], expected: &[(&str, T)]) -> bool {
    // Compare exact names as keys; duplicates are invalid even at the same size.
    if actual.len() != expected.len() || actual.len() > 16 {
        return false;
    }
    let a: BTreeMap<_, _> = actual.iter().copied().collect();
    let b: BTreeMap<_, _> = expected.iter().copied().collect();
    a.len() == actual.len() && b.len() == expected.len() && a == b
}

fn verify(
    expected: [ExpectedProfile; 2],
    inventory: &[Inventory],
    advisory: &[Advisory],
) -> Result<(), Reject> {
    let [a, b] = expected;
    if a.scope.volume_id == 0
        || b.scope.volume_id == 0
        || a.scope.volume_id == b.scope.volume_id
        || a.scope.root.eq_ignore_ascii_case(b.scope.root)
    {
        return Err(Reject::AmbiguousAdmission);
    }
    if inventory.len() != 2 || advisory.len() != 2 {
        return Err(Reject::MissingOrExtraReceipt);
    }
    for expected in expected {
        let walk = one_for(inventory, expected.scope, |r| r.scope)?;
        let review = one_for(advisory, expected.scope, |r| r.scope)?;
        if walk.end != End::Exhausted || walk.coverage != COMPLETE {
            return Err(Reject::IncompleteInventory);
        }
        if !exact_rows(&walk.files, expected.files) {
            return Err(Reject::InventoryManifest);
        }
        if review.actionable
            || review.omitted != Some(expected.omitted)
            || !exact_rows(&review.rows, expected.observations)
        {
            return Err(Reject::AdvisoryManifest);
        }
    }
    Ok(())
}

fn observed() -> ([Inventory; 2], [Advisory; 2]) {
    (
        EXPECTED.map(|p| Inventory {
            scope: p.scope,
            end: End::Exhausted,
            coverage: COMPLETE,
            files: p.files.to_vec(),
        }),
        EXPECTED.map(|p| Advisory {
            scope: p.scope,
            actionable: false,
            omitted: Some(p.omitted),
            rows: p.observations.to_vec(),
        }),
    )
}

fn rejects(walks: &[Inventory], reviews: &[Advisory], reason: Reject) {
    assert_eq!(verify(EXPECTED, walks, reviews), Err(reason));
}

#[test]
fn accepts_exact_two_profile_manifests_independent_of_receipt_order() {
    let (mut walks, mut reviews) = observed();
    let totals = walks
        .each_ref()
        .map(|r| (r.files.len(), r.files.iter().map(|row| row.1).sum::<u64>()));
    assert_eq!(totals, [(5, 43_008), (8, 151_552)]);
    walks.reverse();
    reviews[1].rows.reverse();
    walks[0].files.reverse();
    assert_eq!(verify(EXPECTED, &walks, &reviews), Ok(()));
}

#[test]
fn rejects_missing_duplicated_or_misbound_receipts() {
    let (walks, mut reviews) = observed();
    rejects(&walks[..1], &reviews, Reject::MissingOrExtraReceipt);
    rejects(&walks, &reviews[..1], Reject::MissingOrExtraReceipt);
    let duplicate = [walks[0].clone(), walks[0].clone()];
    rejects(&duplicate, &reviews, Reject::ScopeBinding);
    reviews[1].scope = reviews[0].scope;
    rejects(&walks, &reviews, Reject::ScopeBinding);
    reviews[1].scope = Scope {
        root: r"Y:\Users\another-profile",
        ..EXPECTED[1].scope
    };
    rejects(&walks, &reviews, Reject::ScopeBinding);
    reviews[1].scope = Scope {
        volume_id: EXPECTED[0].scope.volume_id,
        ..EXPECTED[1].scope
    };
    rejects(&walks, &reviews, Reject::ScopeBinding);
}

#[test]
fn rejects_ambiguous_or_unverified_admission_even_with_matching_payloads() {
    let (mut walks, mut reviews) = observed();
    for scope in [
        Scope {
            volume_id: EXPECTED[0].scope.volume_id,
            ..EXPECTED[1].scope
        },
        Scope {
            volume_id: 0,
            ..EXPECTED[1].scope
        },
        Scope {
            root: r"x:\users\fadda-recs-a",
            ..EXPECTED[1].scope
        },
    ] {
        let mut plan = EXPECTED;
        plan[1].scope = scope;
        walks[1].scope = scope;
        reviews[1].scope = scope;
        assert_eq!(
            verify(plan, &walks, &reviews),
            Err(Reject::AmbiguousAdmission)
        );
    }
}

#[test]
fn full_rows_do_not_compensate_for_skips_unknown_or_unfinished_inventory() {
    let (mut walks, reviews) = observed();
    for end in [End::Skipped, End::Unfinished] {
        walks[0].end = end;
        rejects(&walks, &reviews, Reject::IncompleteInventory);
    }
    walks[0].end = End::Exhausted;
    for coverage in [
        Coverage {
            skipped: Some(1),
            ..COMPLETE
        },
        Coverage {
            skipped: None,
            ..COMPLETE
        },
        Coverage {
            directory_open_errors: Some(1),
            ..COMPLETE
        },
        Coverage {
            iteration_errors: None,
            ..COMPLETE
        },
        Coverage {
            metadata_errors: Some(1),
            ..COMPLETE
        },
    ] {
        walks[0].coverage = coverage;
        rejects(&walks, &reviews, Reject::IncompleteInventory);
    }
}

#[test]
fn exact_totals_do_not_compensate_for_missing_renamed_duplicated_or_wrong_length_files() {
    let (mut walks, reviews) = observed();
    walks[0].files.pop();
    rejects(&walks, &reviews, Reject::InventoryManifest);
    walks[0].files = EXPECTED[0].files.to_vec();
    walks[0].files[0].0 = r"appdata\local\temp\other.tmp";
    rejects(&walks, &reviews, Reject::InventoryManifest);
    walks[0].files[0].0 = walks[0].files[1].0;
    rejects(&walks, &reviews, Reject::InventoryManifest);
    walks[0].files = EXPECTED[0].files.to_vec();
    walks[0].files[0].1 -= 1;
    walks[0].files[1].1 += 1;
    rejects(&walks, &reviews, Reject::InventoryManifest);
}

#[test]
fn rejects_actionable_mismatched_or_incompletely_counted_advice() {
    let (walks, mut reviews) = observed();
    reviews[0].actionable = true;
    rejects(&walks, &reviews, Reject::AdvisoryManifest);
    reviews[0].actionable = false;
    reviews[0].omitted = None;
    rejects(&walks, &reviews, Reject::AdvisoryManifest);
    reviews[0].omitted = Some(0);
    reviews[1].omitted = Some(0);
    rejects(&walks, &reviews, Reject::AdvisoryManifest);
    reviews[1].omitted = Some(1);
    reviews[1].rows[1] = reviews[1].rows[0];
    rejects(&walks, &reviews, Reject::AdvisoryManifest);
    reviews[1].rows[1] = EXPECTED[1].observations[1];
    reviews[1].rows[1].1 .2 -= 1;
    rejects(&walks, &reviews, Reject::AdvisoryManifest);
}
