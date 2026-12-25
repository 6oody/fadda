//! Read-only UI state for explicit duplicate verification.
//! Results never participate in Smart findings, proof tokens, or cleanup.

use std::path::PathBuf;

pub(crate) mod retention_anchor;
use retention_anchor::{RetentionAnchorPlan, RetentionIntent, RetentionOffer};

pub const MAX_PICKED_FILES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchGroup {
    /// One-based ordinals of the user's exactly selected inputs.
    pub input_numbers: Vec<usize>,
    pub logical_bytes_per_file: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedInput {
    pub input_number: usize,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DuplicateReview {
    pub groups: Vec<MatchGroup>,
    pub rejected: Vec<RejectedInput>,
    pub accepted_inputs: usize,
    pub below_minimum: usize,
    pub above_maximum: usize,
    pub unverified: usize,
    pub limit_reached: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateRequest {
    pub id: u64,
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub struct DuplicateReviewState {
    paths: Vec<PathBuf>,
    sequence: u64,
    pending_id: Option<u64>,
    outcome: Option<Result<DuplicateReview, String>>,
    retention: Option<RetentionAnchorPlan>,
}

impl DuplicateReviewState {
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub fn pending(&self) -> bool {
        self.pending_id.is_some()
    }

    pub fn outcome(&self) -> Option<&Result<DuplicateReview, String>> {
        self.outcome.as_ref()
    }

    pub fn select(&mut self, paths: Vec<PathBuf>) -> bool {
        if !(2..=MAX_PICKED_FILES).contains(&paths.len()) {
            return false;
        }
        self.invalidate();
        self.paths = paths;
        true
    }

    pub fn invalidate(&mut self) {
        self.pending_id = None;
        self.outcome = None;
        self.retention = None;
    }

    pub fn can_verify(&self) -> bool {
        !self.pending() && (2..=MAX_PICKED_FILES).contains(&self.paths.len())
    }

    pub fn begin(&mut self) -> Option<DuplicateRequest> {
        if !self.can_verify() {
            return None;
        }
        self.sequence = self.sequence.wrapping_add(1);
        self.pending_id = Some(self.sequence);
        self.outcome = None;
        self.retention = None;
        Some(DuplicateRequest {
            id: self.sequence,
            paths: self.paths.clone(),
        })
    }

    pub fn finish(&mut self, id: u64, result: Result<DuplicateReview, String>) -> bool {
        if self.pending_id != Some(id) {
            return false;
        }
        self.pending_id = None;
        self.outcome = Some(result);
        self.retention = RetentionAnchorPlan::from_current(self);
        true
    }

    /// Drop only the local intent; leave the historical verification visible.
    pub(crate) fn retire_retention_intent(&mut self) {
        self.retention = None;
    }

    pub(crate) fn retention_offer(&self, input_number: usize) -> Option<RetentionOffer> {
        self.retention.as_ref()?.offer(self, input_number)
    }

    /// Local only: does not receive a Sender, backend, path, or cleanup selection.
    pub(crate) fn apply_retention_intent(&mut self, intent: RetentionIntent) -> bool {
        let Some(mut plan) = self.retention.take() else {
            return false;
        };
        let accepted = plan.apply(self, intent);
        if !plan.retired() {
            self.retention = Some(plan);
        }
        accepted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(|name| PathBuf::from(*name)).collect()
    }

    #[test]
    fn local_retention_offers_are_current_revision_bound_and_retire_with_real_review_lifecycle() {
        let mut state = DuplicateReviewState::default();
        let inputs = chosen(&[
            r"G:\Fixture\one.bin",
            r"G:\Fixture\ليلى\copy.bin",
            r"G:\Fixture\alias.bin",
            r"G:\Fixture\four.bin",
            r"G:\Fixture\five.bin",
        ]);
        let report = DuplicateReview {
            groups: vec![
                MatchGroup {
                    input_numbers: vec![1, 2],
                    logical_bytes_per_file: 2 * 1024 * 1024,
                },
                MatchGroup {
                    input_numbers: vec![4, 5],
                    logical_bytes_per_file: 3 * 1024 * 1024,
                },
            ],
            rejected: vec![RejectedInput {
                input_number: 3,
                reason: "same file or hard-link alias".into(),
            }],
            accepted_inputs: 4,
            ..Default::default()
        };
        assert!(state.select(inputs.clone()));
        assert!(state.retention_offer(1).is_none());
        let request = state.begin().unwrap();
        assert!(state.retention_offer(1).is_none());
        assert!(state.finish(request.id, Ok(report.clone())));
        assert!(state.retention_offer(3).is_none());
        assert!(state.retention_offer(0).is_none());
        assert!(state.retention_offer(6).is_none());
        let one = state.retention_offer(1).unwrap();
        let two = state.retention_offer(2).unwrap();
        let four = state.retention_offer(4).unwrap();
        assert!(one.anchor.is_none() && two.anchor.is_none() && four.anchor.is_none());
        assert_eq!(
            (
                two.intent.report_id,
                two.intent.group_index,
                two.intent.revision,
                two.intent.input_number,
                two.intent.keep
            ),
            (request.id, 0, 0, 2, true)
        );
        assert!(!state.apply_retention_intent(RetentionIntent {
            group_index: 1,
            ..two.intent
        }));
        assert!(!state.apply_retention_intent(RetentionIntent {
            keep: false,
            ..two.intent
        }));
        assert!(!state.apply_retention_intent(RetentionIntent {
            report_id: request.id.wrapping_add(1),
            ..two.intent
        }));
        assert!(!state.apply_retention_intent(RetentionIntent {
            input_number: 3,
            ..two.intent
        }));
        assert!(state.apply_retention_intent(two.intent));
        assert!(!state.apply_retention_intent(two.intent)); // old revision, including a repeated click
        assert!(!state.apply_retention_intent(one.intent)); // former same-group key
        assert_eq!(state.retention_offer(4), Some(four)); // independent group untouched
        let kept = state.retention_offer(2).unwrap();
        assert_eq!(
            (kept.anchor, kept.intent.revision, kept.intent.keep),
            (Some(2), 1, false)
        );
        let one_updated = state.retention_offer(1).unwrap();
        assert_eq!(
            (
                one_updated.anchor,
                one_updated.intent.revision,
                one_updated.intent.keep
            ),
            (Some(2), 1, true)
        );
        assert!(state.apply_retention_intent(one_updated.intent));
        assert!(!state.apply_retention_intent(kept.intent));
        let clear = state.retention_offer(1).unwrap();
        assert_eq!(
            (clear.anchor, clear.intent.revision, clear.intent.keep),
            (Some(1), 2, false)
        );
        assert!(state.apply_retention_intent(clear.intent));
        assert_eq!(state.retention_offer(1).unwrap().anchor, None);
        assert!(state.apply_retention_intent(four.intent));
        assert!(!state.finish(request.id, Ok(report.clone()))); // stale duplicate reply cannot erase current intent
        assert_eq!(state.retention_offer(4).unwrap().anchor, Some(4));
        assert_eq!(state.paths(), inputs.as_slice());
        assert_eq!(state.outcome(), Some(&Ok(report.clone())));

        let old = state.retention_offer(4).unwrap();
        let next = state.begin().unwrap();
        assert!(state.retention_offer(4).is_none());
        assert!(!state.apply_retention_intent(old.intent));
        assert!(!state.finish(request.id, Ok(report.clone())));
        assert!(state.finish(next.id, Err("synthetic failure".into())));
        assert!(state.retention_offer(4).is_none());

        let third = state.begin().unwrap();
        assert!(state.finish(third.id, Ok(report.clone())));
        let third_offer = state.retention_offer(1).unwrap();
        assert!(third_offer.anchor.is_none());
        assert!(!state.apply_retention_intent(old.intent));
        assert!(state.apply_retention_intent(third_offer.intent));
        assert!(state.select(inputs.clone())); // even identical repick retires
        assert!(state.retention_offer(1).is_none());
        assert!(!state.apply_retention_intent(third_offer.intent));
        let fourth = state.begin().unwrap();
        assert!(state.finish(fourth.id, Ok(report.clone())));
        let fresh = state.retention_offer(2).unwrap();
        assert!(fresh.anchor.is_none());
        assert!(state.apply_retention_intent(fresh.intent));
        state.invalidate();
        assert!(state.retention_offer(2).is_none());
        assert!(!state.apply_retention_intent(fresh.intent));
        println!("LOCAL_RETENTION_STATE exact_group_report_revision=true unicode_ordinary_member=true rejected_not_offered=true no_auto_choice=true stale_same_group_refused=true independent_group_preserved=true clear_change_and_new_pending_error_repick_invalidation_retire=true original_report_paths_unchanged=true");
    }

    #[test]
    fn local_retention_withholds_invalid_size_and_lossy_path_group_without_changing_report() {
        fn complete(paths: Vec<PathBuf>, bytes: u64) {
            let mut state = DuplicateReviewState::default();
            assert!(state.select(paths.clone()));
            let id = state.begin().unwrap().id;
            let report = DuplicateReview {
                groups: vec![MatchGroup {
                    input_numbers: vec![1, 2],
                    logical_bytes_per_file: bytes,
                }],
                accepted_inputs: 2,
                ..Default::default()
            };
            assert!(state.finish(id, Ok(report.clone())));
            assert!(state.retention_offer(1).is_none());
            assert!(state.retention_offer(2).is_none());
            assert_eq!(state.paths(), paths.as_slice());
            assert_eq!(state.outcome(), Some(&Ok(report)));
        }
        complete(chosen(&["synthetic-one", "synthetic-two"]), 0);
        let long_display = PathBuf::from(format!(r"G:\Fixture\{}.bin", "ordinary".repeat(20)));
        assert!(long_display.to_str().unwrap().encode_utf16().count() > 128);
        complete(
            vec![PathBuf::from("ordinary"), long_display],
            2 * 1024 * 1024,
        );
        #[cfg(windows)]
        {
            use std::{ffi::OsString, os::windows::ffi::OsStringExt};
            // In-memory text-representation negative control only; never
            // used as a filesystem path or sent to a verifier.
            let unrepresentable = PathBuf::from(OsString::from_wide(&[0xD800]));
            assert!(unrepresentable.to_str().is_none());
            complete(
                vec![PathBuf::from("ordinary"), unrepresentable],
                2 * 1024 * 1024,
            );
        }
        println!("LOCAL_RETENTION_UNAVAILABLE zero_size_refused=true lossy_or_long_text_group_withheld=true historical_report_unchanged=true no_filesystem=true");
    }

    #[test]
    fn exact_inputs_are_frozen_and_superseded_reports_are_discarded() {
        let mut state = DuplicateReviewState::default();
        assert!(state.begin().is_none());
        assert!(state.select(chosen(&["a", "b"])));
        let first = state.begin().unwrap();
        assert_eq!(first.paths, chosen(&["a", "b"]));
        assert!(state.begin().is_none());

        assert!(state.select(chosen(&["second", "new"])));
        let next = state.begin().unwrap();
        assert_ne!(first.id, next.id);
        assert!(!state.finish(first.id, Ok(DuplicateReview::default())));
        assert!(state.pending());
        assert!(state.finish(next.id, Err("unavailable".into())));
        assert!(matches!(state.outcome(), Some(Err(_))));
        assert!(!state.finish(next.id, Ok(DuplicateReview::default())));
    }

    #[test]
    fn invalidation_clears_pending_and_drops_a_late_result() {
        let mut state = DuplicateReviewState::default();
        assert!(!state.select(chosen(&["one"])));
        assert!(state.select(chosen(&["first", "second"])));
        let request = state.begin().unwrap();
        state.invalidate();
        assert!(!state.finish(request.id, Ok(DuplicateReview::default())));
        assert!(!state.pending());
        assert!(state.outcome().is_none());
        assert_eq!(state.paths(), chosen(&["first", "second"]).as_slice());
    }
}
