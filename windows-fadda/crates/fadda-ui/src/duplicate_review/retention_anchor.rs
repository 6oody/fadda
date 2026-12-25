//! Local retention-intent review state; not a worker or cleanup action.
//! An intent is tied to the current historical report and exact original ordinal.
//! Trust the accepted explicit verifier result only as a historical report;
//! its handles are closed after verification. No current identity, metadata,
//! reference, allocated/reclaimable-byte, or cleanup proof is issued.

use super::{DuplicateReview, DuplicateReviewState, MAX_PICKED_FILES};
use std::path::PathBuf;

// Pinned to fadda-index/smart.rs MIN_TRACKED_FILE_BYTES on this source revision.
// No dependency or production policy change; zero/unavailable is not a match we
// can offer an intent marker against in this held model.
const MIN_MATCH_BYTES: u64 = 1024 * 1024;
// Bounded local-intent display pilot only, not a verification or path policy.
const MAX_INTENT_PATH_UNITS: usize = 128;
pub(crate) const SCOPE_AR: &str =
    "نية الاحتفاظ للمراجعة فقط، مش حفظ أو حذف أو حجر. التطابق كان وقت التحقق للبيانات الأساسية؛ خصائص الملفات والمراجع والمساحة المستردّة مش مثبتة.";
pub(crate) const UNMARKED_AR: &str = "مفيش نسخة مختارة للاحتفاظ. مش هنختار عنك.";
pub(crate) const OTHER_AR: &str =
    "باقي مطابقات المجموعة اللي فيها نية احتفاظ للمراجعة فقط، مش ترشيح للحذف أو الحجر.";

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReviewOrdinal {
    pub(crate) number: usize,
    pub(crate) path: PathBuf,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RetentionGroupView {
    report_id: u64,
    group_index: usize,
    revision: u64,
    pub(crate) keep: Option<ReviewOrdinal>,
    pub(crate) review_only: Vec<ReviewOrdinal>,
    // Deliberately no bytes/selection/token/action fields.
}

/// The only command accepted by this local model carries no path, bytes,
/// token, worker command or action authority. Revision is the rendered group
/// revision, preventing old pointer/keyboard keys from changing a new intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RetentionIntent {
    pub(crate) report_id: u64,
    pub(crate) group_index: usize,
    pub(crate) revision: u64,
    pub(crate) input_number: usize,
    pub(crate) keep: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RetentionOffer {
    pub(crate) intent: RetentionIntent,
    pub(crate) anchor: Option<usize>,
}

#[derive(Debug, Clone)]
struct Receipt {
    report_id: u64,
    paths: Vec<PathBuf>,
    report: DuplicateReview,
    anchors: Vec<(u64, Option<usize>)>,
}

#[derive(Debug, Clone)]
pub(crate) struct RetentionAnchorPlan(Option<Receipt>);

fn valid_report(paths: &[PathBuf], report: &DuplicateReview) -> bool {
    let count = paths.len();
    if !(2..=MAX_PICKED_FILES).contains(&count)
        || report.groups.is_empty()
        || report.accepted_inputs.checked_add(report.rejected.len()) != Some(count)
    {
        return false;
    }
    // The real explicit verifier rejects repeated physical IDs upstream. This
    // model only checks report membership, never infers identity from spelling.
    let mut claimed = vec![false; count + 1];
    for rejected in &report.rejected {
        let n = rejected.input_number;
        if n == 0 || n > count || std::mem::replace(&mut claimed[n], true) {
            return false;
        }
    }
    let mut group_members = 0usize;
    let mut grouped_paths: Vec<&PathBuf> = Vec::new();
    for group in &report.groups {
        if group.input_numbers.len() < 2
            || !(MIN_MATCH_BYTES..=fadda_core::DUPLICATE_MAX_FILE_BYTES)
                .contains(&group.logical_bytes_per_file)
            || group
                .input_numbers
                .windows(2)
                .any(|pair| pair[0] >= pair[1])
        {
            return false;
        }
        for &n in &group.input_numbers {
            if n == 0 || n > count || std::mem::replace(&mut claimed[n], true) {
                return false;
            }
            let path = &paths[n - 1];
            if grouped_paths.contains(&path) {
                return false;
            }
            grouped_paths.push(path);
            group_members += 1;
        }
    }
    // A partial report can still carry a verified group; nothing outside it
    // is inferred or added. Exclusions/rejections must not be group members.
    group_members
        .checked_add(report.below_minimum)
        .and_then(|n| n.checked_add(report.above_maximum))
        .and_then(|n| n.checked_add(report.unverified))
        .is_some_and(|n| n <= report.accepted_inputs)
}

impl RetentionAnchorPlan {
    pub(crate) fn from_current(state: &DuplicateReviewState) -> Option<Self> {
        if state.pending() {
            return None;
        }
        let Some(Ok(report)) = &state.outcome else {
            return None;
        };
        if !valid_report(&state.paths, report) {
            return None;
        }
        Some(Self(Some(Receipt {
            report_id: state.sequence,
            paths: state.paths.clone(),
            report: report.clone(),
            anchors: vec![(0, None); report.groups.len()],
        })))
    }

    fn current_receipt(&self, state: &DuplicateReviewState) -> Option<&Receipt> {
        self.0.as_ref().filter(|receipt| {
            !state.pending()
                && receipt.report_id == state.sequence
                && receipt.paths == state.paths
                && matches!(state.outcome.as_ref(), Some(Ok(report)) if report == &receipt.report)
        })
    }

    fn current(&mut self, state: &DuplicateReviewState) -> Option<&mut Receipt> {
        if self.current_receipt(state).is_none() {
            self.0 = None;
        }
        self.0.as_mut()
    }

    pub(crate) fn retired(&self) -> bool {
        self.0.is_none()
    }

    /// A group with a lossy or beyond-pilot path label gets no intent controls.
    /// This is display admission only, never identity proof or a verifier limit.
    /// The historical verification result remains unchanged.
    pub(crate) fn offer(
        &self,
        state: &DuplicateReviewState,
        input_number: usize,
    ) -> Option<RetentionOffer> {
        let receipt = self.current_receipt(state)?;
        let (group_index, group) = receipt
            .report
            .groups
            .iter()
            .enumerate()
            .find(|(_, group)| group.input_numbers.contains(&input_number))?;
        if !group.input_numbers.iter().all(|n| {
            receipt.paths[*n - 1]
                .to_str()
                .is_some_and(|path| path.encode_utf16().count() <= MAX_INTENT_PATH_UNITS)
        }) {
            return None;
        }
        let (revision, anchor) = receipt.anchors[group_index];
        Some(RetentionOffer {
            intent: RetentionIntent {
                report_id: receipt.report_id,
                group_index,
                revision,
                input_number,
                keep: anchor != Some(input_number),
            },
            anchor,
        })
    }

    /// Recheck the exact rendered intent against the current receipt/group.
    /// Changing or clearing the anchor creates a new group revision.
    pub(crate) fn apply(&mut self, state: &DuplicateReviewState, intent: RetentionIntent) -> bool {
        if self
            .offer(state, intent.input_number)
            .map(|offer| offer.intent)
            != Some(intent)
        {
            // Stale offered keys do not erase unrelated valid choices.
            let _ = self.current(state);
            return false;
        }
        let Some(receipt) = self.current(state) else {
            return false;
        };
        let slot = &mut receipt.anchors[intent.group_index];
        let Some(revision) = slot.0.checked_add(1) else {
            self.0 = None;
            return false;
        };
        *slot = (revision, intent.keep.then_some(intent.input_number));
        true
    }

    /// The only mutator is an explicit user intent in this synthetic model.
    /// A stale intent aimed at another report/group is ignored. A stale live
    /// receipt retires the entire plan and drops the historical snapshot.
    #[cfg(test)]
    pub(crate) fn mark(
        &mut self,
        state: &DuplicateReviewState,
        report_id: u64,
        group_index: usize,
        number: Option<usize>,
    ) -> bool {
        let Some(receipt) = self.current(state) else {
            return false;
        };
        if receipt.report_id != report_id {
            return false;
        }
        let Some(group) = receipt.report.groups.get(group_index) else {
            return false;
        };
        if number.is_some_and(|n| !group.input_numbers.contains(&n)) {
            return false;
        }
        let slot = &mut receipt.anchors[group_index];
        if slot.1 != number {
            let Some(revision) = slot.0.checked_add(1) else {
                self.0 = None;
                return false;
            };
            *slot = (revision, number);
        }
        true
    }

    #[cfg(test)]
    pub(crate) fn view(
        &mut self,
        state: &DuplicateReviewState,
        group_index: usize,
    ) -> Option<RetentionGroupView> {
        let receipt = self.current(state)?;
        let group = receipt.report.groups.get(group_index)?;
        let (revision, anchor) = receipt.anchors[group_index];
        let member = |number: usize| ReviewOrdinal {
            number,
            path: receipt.paths[number - 1].clone(),
        };
        Some(RetentionGroupView {
            report_id: receipt.report_id,
            group_index,
            revision,
            keep: anchor.map(&member),
            review_only: anchor.map_or_else(Vec::new, |keep| {
                group
                    .input_numbers
                    .iter()
                    .copied()
                    .filter(|&n| n != keep)
                    .map(&member)
                    .collect()
            }),
        })
    }

    #[cfg(test)]
    pub(crate) fn view_still_current(
        &mut self,
        state: &DuplicateReviewState,
        view: &RetentionGroupView,
    ) -> bool {
        self.view(state, view.group_index).as_ref() == Some(view)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{MatchGroup, RejectedInput};
    use super::*;

    fn paths(count: usize) -> Vec<PathBuf> {
        (1..=count)
            .map(|n| PathBuf::from(format!(r"G:\Fixture\file-{n}.bin")))
            .collect()
    }

    fn group(numbers: &[usize], logical_bytes_per_file: u64) -> MatchGroup {
        MatchGroup {
            input_numbers: numbers.to_vec(),
            logical_bytes_per_file,
        }
    }

    fn accepted(paths: Vec<PathBuf>, report: DuplicateReview) -> (DuplicateReviewState, u64) {
        let mut state = DuplicateReviewState::default();
        assert!(state.select(paths));
        let request = state.begin().unwrap();
        assert!(state.finish(request.id, Ok(report)));
        (state, request.id)
    }

    #[test]
    fn report_scoped_anchor_is_explicit_per_group_and_preserves_exact_ordinals() {
        let chosen = paths(7);
        let report = DuplicateReview {
            groups: vec![
                group(&[1, 3], MIN_MATCH_BYTES),
                group(&[2, 5, 6], 2 * MIN_MATCH_BYTES),
            ],
            rejected: vec![RejectedInput {
                input_number: 4,
                reason: "same file or hard-link alias".into(),
            }],
            accepted_inputs: 6,
            unverified: 1,
            limit_reached: true,
            ..Default::default()
        };
        let (state, id) = accepted(chosen.clone(), report.clone());
        let mut plan = RetentionAnchorPlan::from_current(&state).unwrap();
        for g in [0, 1] {
            let view = plan.view(&state, g).unwrap();
            assert!(view.keep.is_none() && view.review_only.is_empty()); // Never choose automatically.
        }
        assert!(!plan.mark(&state, id.wrapping_add(1), 0, Some(1)));
        assert!(!plan.mark(&state, id, 0, Some(2))); // Other group.
        assert!(!plan.mark(&state, id, 0, Some(4))); // Report-rejected alias.
        assert!(!plan.mark(&state, id, 1, Some(7))); // Unverified input, never appears.
        assert!(!plan.mark(&state, id, 2, Some(1))); // No such group.
        assert!(plan.mark(&state, id, 0, Some(3)));
        let first = plan.view(&state, 0).unwrap();
        assert_eq!(
            first.keep,
            Some(ReviewOrdinal {
                number: 3,
                path: chosen[2].clone()
            })
        );
        assert_eq!(
            first.review_only,
            vec![ReviewOrdinal {
                number: 1,
                path: chosen[0].clone()
            }]
        );
        assert!(plan.view(&state, 1).unwrap().keep.is_none());
        assert!(plan.mark(&state, id, 1, Some(5)));
        let second = plan.view(&state, 1).unwrap();
        assert_eq!(
            second.keep,
            Some(ReviewOrdinal {
                number: 5,
                path: chosen[4].clone()
            })
        );
        assert_eq!(
            second.review_only,
            vec![
                ReviewOrdinal {
                    number: 2,
                    path: chosen[1].clone()
                },
                ReviewOrdinal {
                    number: 6,
                    path: chosen[5].clone()
                },
            ]
        );
        assert!(plan.mark(&state, id, 1, Some(5)));
        assert!(plan.view_still_current(&state, &second));
        assert!(plan.mark(&state, id, 0, Some(1)));
        assert!(!plan.view_still_current(&state, &first));
        assert!(plan.view_still_current(&state, &second));
        let changed = plan.view(&state, 0).unwrap();
        assert_eq!(changed.keep.unwrap().number, 1);
        assert_eq!(changed.review_only[0].number, 3);
        assert!(plan.mark(&state, id, 1, None));
        assert!(!plan.view_still_current(&state, &second));
        let cleared = plan.view(&state, 1).unwrap();
        assert!(cleared.keep.is_none() && cleared.review_only.is_empty());
        assert_eq!(state.paths(), chosen);
        assert_eq!(state.outcome(), Some(&Ok(report)));
        println!("RETENTION_ANCHOR_GROUPS two_and_three_member_groups=true no_auto_choice=true exact_original_paths=true report_rejected_alias_and_unverified_not_members=true partial_scope_only=true independent_group_revision=true no_io_no_action=true");
    }

    #[test]
    fn malformed_or_unmeasured_match_reports_never_offer_held_anchor() {
        let chosen = paths(4);
        let positive = DuplicateReview {
            groups: vec![group(&[1, 2], MIN_MATCH_BYTES)],
            accepted_inputs: 4,
            ..Default::default()
        };
        assert!(
            RetentionAnchorPlan::from_current(&accepted(chosen.clone(), positive.clone()).0)
                .is_some()
        );
        let cases = [
            vec![],
            vec![group(&[1], MIN_MATCH_BYTES)],
            vec![group(&[1, 2], 0)],
            vec![group(&[1, 2], MIN_MATCH_BYTES - 1)],
            vec![group(&[1, 2], fadda_core::DUPLICATE_MAX_FILE_BYTES + 1)],
            vec![group(&[1, 2], u64::MAX)],
            vec![group(&[0, 1], MIN_MATCH_BYTES)],
            vec![group(&[1, 5], MIN_MATCH_BYTES)],
            vec![group(&[1, 1], MIN_MATCH_BYTES)],
            vec![group(&[2, 1], MIN_MATCH_BYTES)],
            vec![
                group(&[1, 2], MIN_MATCH_BYTES),
                group(&[2, 3], MIN_MATCH_BYTES),
            ],
        ];
        for groups in cases {
            let suspect = DuplicateReview {
                groups,
                ..positive.clone()
            };
            assert!(
                RetentionAnchorPlan::from_current(&accepted(chosen.clone(), suspect).0).is_none()
            );
        }
        // Structural contradiction: the alias/rejected ordinal may never
        // appear inside the supposed verified group.
        let rejected_member = DuplicateReview {
            accepted_inputs: 3,
            rejected: vec![RejectedInput {
                input_number: 2,
                reason: "alias rejected".into(),
            }],
            ..positive.clone()
        };
        let duplicate_rejection = DuplicateReview {
            accepted_inputs: 2,
            rejected: vec![
                RejectedInput {
                    input_number: 3,
                    reason: "refused".into()
                };
                2
            ],
            ..positive.clone()
        };
        let invalid_rejection = DuplicateReview {
            accepted_inputs: 3,
            rejected: vec![RejectedInput {
                input_number: 5,
                reason: "refused".into(),
            }],
            ..positive.clone()
        };
        let missing_accepted = DuplicateReview {
            accepted_inputs: 3,
            ..positive.clone()
        };
        let impossible_coverage = DuplicateReview {
            unverified: 3,
            ..positive.clone()
        };
        // Ensure count overflow is conservative without arithmetic wrapping.
        let overflow_coverage = DuplicateReview {
            below_minimum: usize::MAX,
            ..positive.clone()
        };
        for suspect in [
            rejected_member,
            duplicate_rejection,
            invalid_rejection,
            missing_accepted,
            impossible_coverage,
            overflow_coverage,
        ] {
            assert!(
                RetentionAnchorPlan::from_current(&accepted(chosen.clone(), suspect).0).is_none()
            );
        }
        let mut same_path = chosen.clone();
        same_path[1] = same_path[0].clone();
        assert!(RetentionAnchorPlan::from_current(&accepted(same_path, positive).0).is_none());
        let mut pending = DuplicateReviewState::default();
        assert!(RetentionAnchorPlan::from_current(&pending).is_none());
        assert!(pending.select(chosen));
        let request = pending.begin().unwrap();
        assert!(RetentionAnchorPlan::from_current(&pending).is_none());
        assert!(pending.finish(request.id, Err("unavailable".into())));
        assert!(RetentionAnchorPlan::from_current(&pending).is_none());
        println!("RETENTION_ANCHOR_REPORT_GATE one_valid_group=true eighteen_malformed_refused=true no_result_pending_failure_refused=true zero_unknown_and_saturation_refused=true no_physical_proof_claim=true");
    }

    #[test]
    fn stale_report_and_input_change_drop_held_anchor_snapshot() {
        let chosen = paths(2);
        let report = DuplicateReview {
            groups: vec![group(&[1, 2], MIN_MATCH_BYTES)],
            accepted_inputs: 2,
            ..Default::default()
        };
        let (mut state, id) = accepted(chosen.clone(), report.clone());
        let mut plan = RetentionAnchorPlan::from_current(&state).unwrap();
        assert!(plan.mark(&state, id, 0, Some(1)));
        let stale_view = plan.view(&state, 0).unwrap();
        // New explicit verification request retires old intent even with
        // the same exact selected paths and later byte-equal report.
        let new = state.begin().unwrap();
        assert_ne!(new.id, id);
        assert!(!plan.view_still_current(&state, &stale_view));
        assert!(plan.0.is_none());
        assert!(!state.finish(id, Ok(report.clone())));
        assert!(state.finish(new.id, Ok(report.clone())));
        assert!(plan.view(&state, 0).is_none()); // Permanently retired.
        let mut current = RetentionAnchorPlan::from_current(&state).unwrap();
        assert!(!current.mark(&state, id, 0, Some(1)));
        assert!(current.view(&state, 0).unwrap().keep.is_none());
        assert!(current.mark(&state, new.id, 0, Some(2)));

        // An explicit repick, even one retaining the names, retires intent.
        assert!(state.select(chosen.clone()));
        assert!(current.view(&state, 0).is_none());
        assert!(current.0.is_none());

        // Separate controls with a live report whose input list or report
        // payload is inconsistent without an epoch bump are withheld as well.
        let (mut mismatch_paths, id) = accepted(chosen.clone(), report.clone());
        let mut plan = RetentionAnchorPlan::from_current(&mismatch_paths).unwrap();
        assert!(plan.mark(&mismatch_paths, id, 0, Some(1)));
        mismatch_paths.paths[0] = PathBuf::from(r"G:\Fixture\different.bin");
        assert!(plan.view(&mismatch_paths, 0).is_none() && plan.0.is_none());
        let (mut mismatch_report, id) = accepted(chosen, report.clone());
        let mut plan = RetentionAnchorPlan::from_current(&mismatch_report).unwrap();
        assert!(plan.mark(&mismatch_report, id, 0, Some(2)));
        let mut changed_report = report;
        changed_report.groups[0].logical_bytes_per_file += 1;
        mismatch_report.outcome = Some(Ok(changed_report));
        assert!(plan.view(&mismatch_report, 0).is_none() && plan.0.is_none());

        let mut reopened = RetentionAnchorPlan::from_current(&mismatch_report).unwrap();
        mismatch_report.invalidate();
        assert!(reopened.view(&mismatch_report, 0).is_none() && reopened.0.is_none());
        println!("RETENTION_ANCHOR_RETIRE stale_and_new_report=true same_input_repick=true mismatched_exact_paths_or_payload=true invalidation_drops_snapshot=true no_action=true");
    }
}
