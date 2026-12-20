//! Test-owned serial composition only. No runtime caller, devices, clocks, or serializer.
//! The fake collector's accepted receipts stand for independently verified inputs.
//! The exact file/advisory manifests belong to two_profile_receipt_fixture.rs.
//! An in-memory collector trace does not prove hosted mount or process provenance.

use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Profile {
    A,
    B,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Inventory,
    Advisory,
}

type Request = (Profile, Stage);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Disposition {
    CompleteInventory,
    ObservationOnly,
    Incomplete,
    Actionable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Receipt {
    request: Request,
    disposition: Disposition,
}

type Pair = [[Receipt; 2]; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reject {
    DuplicateProfile,
    Cancelled,
    CollectorFailed,
    WrongBinding,
    Unverified,
}

fn compose_and_publish(
    profiles: [Profile; 2],
    mut collect: impl FnMut(Request) -> Result<Receipt, Reject>,
    cancelled: impl Fn() -> bool,
    publish: impl FnOnce(Pair),
) -> Result<(), Reject> {
    if profiles[0] == profiles[1] {
        return Err(Reject::DuplicateProfile);
    }
    let mut verify = |profile, stage, expected| {
        if cancelled() {
            return Err(Reject::Cancelled);
        }
        let request = (profile, stage);
        let receipt = collect(request)?;
        if receipt.request != request {
            return Err(Reject::WrongBinding);
        }
        if receipt.disposition != expected {
            return Err(Reject::Unverified);
        }
        Ok(receipt)
    };
    let mut profile_pair = |profile| {
        // Hold each receipt locally; no callback exposes a half-finished pair.
        let inventory = verify(profile, Stage::Inventory, Disposition::CompleteInventory)?;
        let advisory = verify(profile, Stage::Advisory, Disposition::ObservationOnly)?;
        Ok([inventory, advisory])
    };
    let first = profile_pair(profiles[0])?;
    let second = profile_pair(profiles[1])?;
    if cancelled() {
        return Err(Reject::Cancelled);
    }
    publish([first, second]);
    Ok(())
}

fn accepted(request: Request) -> Receipt {
    Receipt {
        request,
        disposition: match request.1 {
            Stage::Inventory => Disposition::CompleteInventory,
            Stage::Advisory => Disposition::ObservationOnly,
        },
    }
}

const ORDER: [Request; 4] = [
    (Profile::A, Stage::Inventory),
    (Profile::A, Stage::Advisory),
    (Profile::B, Stage::Inventory),
    (Profile::B, Stage::Advisory),
];

#[test]
fn one_fake_collector_composes_both_profiles_before_publishing_once() {
    for (plan, expected) in [
        ([Profile::A, Profile::B], ORDER),
        (
            [Profile::B, Profile::A],
            [ORDER[2], ORDER[3], ORDER[0], ORDER[1]],
        ),
    ] {
        let mut calls = Vec::new();
        let mut outputs = Vec::new();
        assert_eq!(
            compose_and_publish(
                plan,
                |request| {
                    calls.push(request);
                    Ok(accepted(request))
                },
                || false,
                |pair| outputs.push(pair),
            ),
            Ok(())
        );
        assert_eq!(calls, expected);
        assert_eq!(
            outputs,
            [[
                [accepted(expected[0]), accepted(expected[1])],
                [accepted(expected[2]), accepted(expected[3])]
            ]]
        );
    }
}

fn assert_refused(
    fault_at: Request,
    fault: Result<Receipt, Reject>,
    expected: Reject,
    expected_calls: &[Request],
) {
    let mut calls = Vec::new();
    let result = compose_and_publish(
        [Profile::A, Profile::B],
        |request| {
            calls.push(request);
            if request == fault_at {
                fault
            } else {
                Ok(accepted(request))
            }
        },
        || false,
        |_| panic!("a rejected pair must never be published"),
    );
    assert_eq!(result, Err(expected));
    assert_eq!(calls, expected_calls);
}

#[test]
fn rejects_cross_profile_or_cross_stage_reply_before_more_collection() {
    for wrong in [ORDER[0], ORDER[3]] {
        assert_refused(
            ORDER[2],
            Ok(accepted(wrong)),
            Reject::WrongBinding,
            &ORDER[..3],
        );
    }
}

#[test]
fn rejected_inventory_or_actionable_advisory_cannot_publish_partial_results() {
    for (index, disposition) in [(2, Disposition::Incomplete), (3, Disposition::Actionable)] {
        let request = ORDER[index];
        assert_refused(
            request,
            Ok(Receipt {
                request,
                disposition,
            }),
            Reject::Unverified,
            &ORDER[..=index],
        );
    }
    assert_refused(
        ORDER[3],
        Err(Reject::CollectorFailed),
        Reject::CollectorFailed,
        &ORDER,
    );
}

#[test]
fn cancellation_during_or_after_collection_prevents_publication() {
    for stop_after in [0, 1, 4] {
        let count = Cell::new(0);
        assert_eq!(
            compose_and_publish(
                [Profile::A, Profile::B],
                |request| {
                    count.set(count.get() + 1);
                    Ok(accepted(request))
                },
                || count.get() >= stop_after,
                |_| panic!("cancelled pairs must not be published"),
            ),
            Err(Reject::Cancelled)
        );
        assert_eq!(count.get(), stop_after);
    }
}

#[test]
fn duplicate_plan_does_not_invoke_collector_or_publisher() {
    assert_eq!(
        compose_and_publish(
            [Profile::A, Profile::A],
            |_| panic!("invalid plan must not reach the collector"),
            || false,
            |_| panic!("invalid plan must not publish"),
        ),
        Err(Reject::DuplicateProfile)
    );
}
