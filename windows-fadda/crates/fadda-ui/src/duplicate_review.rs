//! Read-only UI state for explicit duplicate verification.
//! Results never participate in Smart findings, proof tokens, or cleanup.

use std::path::PathBuf;

#[cfg(test)]
pub(crate) mod retention_anchor;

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
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(|name| PathBuf::from(*name)).collect()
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
