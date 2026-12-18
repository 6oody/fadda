//! Fabricated status/extent bridge for the test-only directory-page decoder.
//!
//! The adapter tests exact status handling and poisoned-stream behavior, not
//! Windows availability, actual status sequencing or buffer lifetime. The
//! pending guard is only a model over a borrowed slice; a real implementation
//! must own stable request/buffer/status storage through matched completion and
//! drain any cancellation before release. A fixed-capacity no-progress result
//! is deliberately reported as failure here, with no retry or growth loop.
//! No native bindings, handles, waits or other I/O.

use super::{DecodeError, Decoder, Event, Output, MAX_PAGE};

// NTSTATUS bit patterns; recognize exact statuses, not the broad NT_SUCCESS class.
const STATUS_SUCCESS: u32 = 0;
const STATUS_PENDING: u32 = 0x0000_0103;
const STATUS_BUFFER_OVERFLOW: u32 = 0x8000_0005;
const STATUS_NO_MORE_FILES: u32 = 0x8000_0006;

#[derive(Clone, Copy)]
struct FabricatedStatusBlock {
    status: u32,
    information: usize,
}

#[derive(Debug, PartialEq, Eq)]
enum Failure {
    InvalidExtent,
    Truncated,
    UnrecognizedStatus(u32),
    Stopped,
}

#[derive(Debug, PartialEq, Eq)]
enum Settled<'a> {
    CompletedPage(&'a [u8]),
    NoProgress,
    TerminalNoMore,
    Failed(Failure),
}

impl Settled<'_> {
    fn feed_bounded(self, decoder: &mut Decoder) -> Result<Output, DecodeError> {
        decoder.feed(match self {
            Self::CompletedPage(written) => Event::Data(written),
            Self::TerminalNoMore => Event::ExternalEnd,
            // This fixed-capacity lane does not retry/grow, and must not synthesize EOF.
            Self::NoProgress | Self::Failed(_) => Event::ExternalFailure,
        })
    }
}

fn settle<'a>(status: u32, block: FabricatedStatusBlock, submitted: &'a [u8]) -> Settled<'a> {
    match status {
        STATUS_SUCCESS if block.information == 0 => Settled::NoProgress,
        STATUS_SUCCESS => {
            if submitted.len() > MAX_PAGE {
                return Settled::Failed(Failure::InvalidExtent);
            }
            match submitted.get(..block.information) {
                Some(written) => Settled::CompletedPage(written),
                None => Settled::Failed(Failure::InvalidExtent),
            }
        }
        // Neither result gets to read or decode the contents, even with stale Information.
        STATUS_NO_MORE_FILES => Settled::TerminalNoMore,
        STATUS_BUFFER_OVERFLOW => Settled::Failed(Failure::Truncated),
        other => Settled::Failed(Failure::UnrecognizedStatus(other)),
    }
}

#[must_use]
enum Submission<'a> {
    Pending(PendingGuard<'a>),
    Settled(Settled<'a>),
}

fn submit_fabricated(
    returned_status: u32,
    block: FabricatedStatusBlock,
    submitted: &[u8],
) -> Submission<'_> {
    if returned_status == STATUS_PENDING {
        // Do not act on any block values until matching completion. The mock holds
        // the submitted extent in its guard; native storage is outside this test.
        Submission::Pending(PendingGuard {
            submitted,
            discard_when_settled: false,
        })
    } else {
        // The direct return status, not Status in the block, governs synchronous results.
        Submission::Settled(settle(returned_status, block, submitted))
    }
}

// Represents ownership/lifetime rules only. This borrow is NOT a native I/O guard.
#[must_use]
struct PendingGuard<'a> {
    submitted: &'a [u8],
    discard_when_settled: bool,
}

enum MockWait {
    NotSignalled,
    // Models the matching request's completion signal and its now-readable status block.
    Signalled(FabricatedStatusBlock),
}

impl<'a> PendingGuard<'a> {
    fn stop_requested(mut self) -> Self {
        // Requesting a stop does not settle or release in-flight I/O.
        self.discard_when_settled = true;
        self
    }

    fn after_wait(self, wait: MockWait) -> Submission<'a> {
        match wait {
            MockWait::NotSignalled => Submission::Pending(self),
            MockWait::Signalled(block) if block.status == STATUS_PENDING => {
                // A stale/non-final block is not an extent or terminal response.
                Submission::Pending(self)
            }
            MockWait::Signalled(_) if self.discard_when_settled => {
                Submission::Settled(Settled::Failed(Failure::Stopped))
            }
            MockWait::Signalled(block) => {
                Submission::Settled(settle(block.status, block, self.submitted))
            }
        }
    }
}

fn block(status: u32, information: usize) -> FabricatedStatusBlock {
    FabricatedStatusBlock {
        status,
        information,
    }
}

fn resolved(submission: Submission<'_>) -> Settled<'_> {
    match submission {
        Submission::Settled(settled) => settled,
        Submission::Pending(_) => panic!("the fabricated request is still running"),
    }
}

fn outstanding(submission: Submission<'_>) -> PendingGuard<'_> {
    match submission {
        Submission::Pending(guard) => guard,
        Submission::Settled(_) => panic!("an uncompleted request exposed a result"),
    }
}

#[test]
fn batched_dir_status_uses_direct_status_and_publishes_exact_extent_only() {
    let mut submitted = super::two_rows();
    let written = submitted.len();
    submitted.extend_from_slice(&super::two_rows()); // Stale contents, outside Information.
    let settled = resolved(submit_fabricated(
        STATUS_SUCCESS,
        block(STATUS_NO_MORE_FILES, written),
        &submitted,
    ));
    assert_eq!(settled, Settled::CompletedPage(&submitted[..written]));
    let mut decoder = Decoder::default();
    assert!(
        matches!(settled.feed_bounded(&mut decoder), Ok(Output::Records(rows)) if rows.len() == 2)
    );
    assert_eq!(decoder.state, super::State::AwaitingEnd);
}

#[test]
fn batched_dir_status_no_progress_cannot_become_completion_in_bounded_lane() {
    let submitted = super::two_rows();
    let settled = resolved(submit_fabricated(
        STATUS_SUCCESS,
        block(STATUS_SUCCESS, 0),
        &submitted,
    ));
    assert_eq!(settled, Settled::NoProgress);
    let mut decoder = Decoder::default();
    assert_eq!(
        settled.feed_bounded(&mut decoder),
        Err(DecodeError::ExternalFailure)
    );
    assert_eq!(
        Settled::TerminalNoMore.feed_bounded(&mut decoder),
        Err(DecodeError::UnexpectedEvent)
    );
}

#[test]
fn batched_dir_status_terminal_never_decodes_prior_contents() {
    let submitted = super::two_rows();
    let mut decoder = Decoder::default();
    let page = resolved(submit_fabricated(
        STATUS_SUCCESS,
        block(STATUS_SUCCESS, submitted.len()),
        &submitted,
    ));
    assert!(matches!(
        page.feed_bounded(&mut decoder),
        Ok(Output::Records(_))
    ));
    let end = resolved(submit_fabricated(
        STATUS_NO_MORE_FILES,
        block(STATUS_SUCCESS, submitted.len()), // Stale status/count must not win.
        &submitted,
    ));
    assert_eq!(end, Settled::TerminalNoMore);
    assert_eq!(end.feed_bounded(&mut decoder), Ok(Output::Complete));
}

#[test]
fn batched_dir_status_only_exact_success_can_publish_bytes_and_failures_stick() {
    const STATUS_MORE_ENTRIES: u32 = 0x0000_0105;
    const STATUS_NO_SUCH_FILE: u32 = 0xc000_000f;
    const STATUS_CANCELLED: u32 = 0xc000_0120;
    let submitted = super::two_rows();
    for (status, expected) in [
        (STATUS_BUFFER_OVERFLOW, Failure::Truncated),
        (
            STATUS_MORE_ENTRIES,
            Failure::UnrecognizedStatus(STATUS_MORE_ENTRIES),
        ),
        (
            STATUS_NO_SUCH_FILE,
            Failure::UnrecognizedStatus(STATUS_NO_SUCH_FILE),
        ),
        (
            STATUS_CANCELLED,
            Failure::UnrecognizedStatus(STATUS_CANCELLED),
        ),
    ] {
        let settled = resolved(submit_fabricated(
            status,
            block(STATUS_SUCCESS, submitted.len()),
            &submitted,
        ));
        assert_eq!(settled, Settled::Failed(expected));
        let mut decoder = Decoder::default();
        assert_eq!(
            settled.feed_bounded(&mut decoder),
            Err(DecodeError::ExternalFailure)
        );
        assert_eq!(
            Settled::TerminalNoMore.feed_bounded(&mut decoder),
            Err(DecodeError::UnexpectedEvent)
        );
    }
    for information in [submitted.len() + 1, usize::MAX] {
        assert_eq!(
            resolved(submit_fabricated(
                STATUS_SUCCESS,
                block(STATUS_SUCCESS, information),
                &submitted
            )),
            Settled::Failed(Failure::InvalidExtent)
        );
    }
    let oversize = vec![0; MAX_PAGE + 1];
    assert_eq!(
        resolved(submit_fabricated(
            STATUS_SUCCESS,
            block(STATUS_SUCCESS, 90),
            &oversize
        )),
        Settled::Failed(Failure::InvalidExtent)
    );
    // A bounded count alone still cannot make a syntactically incomplete record valid.
    let malformed = resolved(submit_fabricated(
        STATUS_SUCCESS,
        block(STATUS_SUCCESS, 1),
        &submitted,
    ));
    let mut decoder = Decoder::default();
    assert_eq!(
        malformed.feed_bounded(&mut decoder),
        Err(DecodeError::Header)
    );
    assert_eq!(
        Settled::TerminalNoMore.feed_bounded(&mut decoder),
        Err(DecodeError::UnexpectedEvent)
    );
}

#[test]
fn batched_dir_status_pending_waits_and_uses_only_the_signalled_block() {
    let submitted = super::two_rows();
    let decoy = block(STATUS_SUCCESS, submitted.len());
    let pending = outstanding(submit_fabricated(STATUS_PENDING, decoy, &submitted));
    let pending = outstanding(pending.after_wait(MockWait::NotSignalled));
    let pending = outstanding(
        pending.after_wait(MockWait::Signalled(block(STATUS_PENDING, submitted.len()))),
    );
    let settled = resolved(pending.after_wait(MockWait::Signalled(decoy)));
    assert_eq!(settled, Settled::CompletedPage(&submitted));

    let pending = outstanding(submit_fabricated(STATUS_PENDING, decoy, &submitted));
    assert_eq!(
        resolved(pending.after_wait(MockWait::Signalled(block(STATUS_NO_MORE_FILES, usize::MAX)))),
        Settled::TerminalNoMore
    );
}

#[test]
fn batched_dir_status_stop_retains_pending_guard_until_settled_then_discards() {
    let submitted = super::two_rows();
    for status in [STATUS_SUCCESS, STATUS_NO_MORE_FILES] {
        let pending = outstanding(submit_fabricated(
            STATUS_PENDING,
            block(STATUS_NO_MORE_FILES, 0),
            &submitted,
        ))
        .stop_requested();
        let pending = outstanding(pending.after_wait(MockWait::NotSignalled));
        let pending =
            outstanding(pending.after_wait(MockWait::Signalled(block(STATUS_PENDING, 0))));
        let discarded =
            resolved(pending.after_wait(MockWait::Signalled(block(status, submitted.len()))));
        assert_eq!(discarded, Settled::Failed(Failure::Stopped));
        let mut decoder = Decoder::default();
        assert_eq!(
            discarded.feed_bounded(&mut decoder),
            Err(DecodeError::ExternalFailure)
        );
        assert_eq!(
            Settled::TerminalNoMore.feed_bounded(&mut decoder),
            Err(DecodeError::UnexpectedEvent)
        );
    }
}
