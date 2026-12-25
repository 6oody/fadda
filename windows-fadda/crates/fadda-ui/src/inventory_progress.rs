//! Read-only phase marker for a selected Analyze acquisition attempt.
//!
//! Production messages carry only epoch and requested drive, never counts or
//! completion/action evidence. Counted observations remain synthetic test-only.
//! A progress latch never owns action state.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InventoryCoverage {
    Unknown,
    #[cfg(test)]
    Partial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InventoryObservation {
    Returned {
        coverage: InventoryCoverage,
    },
    #[cfg(test)]
    Counted {
        coverage: InventoryCoverage,
        observed_files: u64,
        observed_logical_bytes: u64,
    },
}

impl InventoryObservation {
    pub(crate) fn coverage(self) -> InventoryCoverage {
        match self {
            Self::Returned { coverage } => coverage,
            #[cfg(test)]
            Self::Counted { coverage, .. } => coverage,
        }
    }
}

/// An acquisition attempt returned for this exact requested Analyze.
/// No counts, physical-volume identity, coverage, or authorization fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InventoryReturnedNotice {
    scan_id: u64,
    drive: String,
}

impl InventoryReturnedNotice {
    pub(crate) fn new(scan_id: u64, drive: &str) -> Self {
        Self {
            scan_id,
            drive: drive.into(),
        }
    }

    pub(crate) fn matches_scope(&self, scan_id: u64, drive: &str) -> bool {
        self.scan_id == scan_id && self.drive.eq_ignore_ascii_case(drive)
    }
}

/// A native worker command may publish the phase at most once.
pub(crate) struct InventoryReturnedOnce(Option<InventoryReturnedNotice>);

impl InventoryReturnedOnce {
    pub(crate) fn new(scan_id: u64, drive: &str) -> Self {
        Self(Some(InventoryReturnedNotice::new(scan_id, drive)))
    }

    pub(crate) fn take(&mut self) -> Option<InventoryReturnedNotice> {
        self.0.take()
    }
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InventoryProgressMessage {
    scan_id: u64,
    drive: String,
    observation: InventoryObservation,
}

#[cfg(test)]
impl InventoryProgressMessage {
    pub(crate) fn matches_scope(&self, scan_id: u64, drive: &str) -> bool {
        self.scan_id == scan_id && self.drive.eq_ignore_ascii_case(drive)
    }

    // Synthetic fixture messages only. No production issuer.
    pub(crate) fn returned(scan_id: u64, drive: &str, coverage: InventoryCoverage) -> Self {
        Self {
            scan_id,
            drive: drive.into(),
            observation: InventoryObservation::Returned { coverage },
        }
    }

    pub(crate) fn counted(
        scan_id: u64,
        drive: &str,
        coverage: InventoryCoverage,
        observed_files: u64,
        observed_logical_bytes: u64,
    ) -> Self {
        Self {
            scan_id,
            drive: drive.into(),
            observation: InventoryObservation::Counted {
                coverage,
                observed_files,
                observed_logical_bytes,
            },
        }
    }
}

#[derive(Debug, Clone)]
struct PendingInventory {
    scan_id: u64,
    drive: String,
    observation: Option<InventoryObservation>,
}

/// At most one phase marker and one immutable counted observation per pending
/// request. Retiring it never affects the final Analyze receipt or selection.
#[derive(Debug, Clone, Default)]
pub(crate) struct InventoryProgress {
    pending: Option<PendingInventory>,
}

impl InventoryProgress {
    pub(crate) fn begin(&mut self, scan_id: u64, drive: &str) {
        self.pending = Some(PendingInventory {
            scan_id,
            drive: drive.into(),
            observation: None,
        });
    }

    /// Returns true only if there was actually an observation to remove from UI.
    pub(crate) fn retire(&mut self) -> bool {
        self.pending.take().and_then(|p| p.observation).is_some()
    }

    pub(crate) fn current(&self, scan_id: u64, drive: &str) -> Option<&InventoryObservation> {
        let pending = self.pending.as_ref()?;
        (pending.scan_id == scan_id && pending.drive.eq_ignore_ascii_case(drive))
            .then_some(())
            .and(pending.observation.as_ref())
    }

    pub(crate) fn accept_returned(&mut self, message: InventoryReturnedNotice) -> bool {
        self.accept_observation(
            message.scan_id,
            &message.drive,
            InventoryObservation::Returned {
                coverage: InventoryCoverage::Unknown,
            },
        )
    }

    fn accept_observation(
        &mut self,
        scan_id: u64,
        drive: &str,
        observation: InventoryObservation,
    ) -> bool {
        let Some(pending) = self.pending.as_mut() else {
            return false;
        };
        if scan_id != pending.scan_id || !drive.eq_ignore_ascii_case(&pending.drive) {
            return false;
        }
        let admissible = match (pending.observation, observation) {
            (None, InventoryObservation::Returned { .. }) => true,
            #[cfg(test)]
            (
                Some(InventoryObservation::Returned { coverage: before }),
                InventoryObservation::Counted {
                    coverage: after, ..
                },
            ) => !(before == InventoryCoverage::Partial && after == InventoryCoverage::Unknown),
            // No counted-first, repeated/replacement, regression or additional counts.
            _ => false,
        };
        if !admissible {
            return false;
        }
        pending.observation = Some(observation);
        true
    }

    #[cfg(test)]
    pub(crate) fn accept(&mut self, message: InventoryProgressMessage) -> bool {
        self.accept_observation(message.scan_id, &message.drive, message.observation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_phase_notice_is_one_shot_scope_bound_and_never_counted() {
        let mut once = InventoryReturnedOnce::new(41, "G");
        let notice = once.take().unwrap();
        assert!(notice.matches_scope(41, "g"));
        assert!(!notice.matches_scope(40, "G"));
        assert!(!notice.matches_scope(41, "H"));
        assert!(once.take().is_none());
        let mut progress = InventoryProgress::default();
        assert!(!progress.accept_returned(notice.clone()));
        progress.begin(41, "G");
        assert!(progress.accept_returned(notice.clone()));
        assert_eq!(
            progress.current(41, "G"),
            Some(&InventoryObservation::Returned {
                coverage: InventoryCoverage::Unknown,
            })
        );
        assert!(!progress.accept_returned(notice.clone()));
        progress.begin(42, "G");
        assert!(!progress.accept_returned(notice));
        let new = InventoryReturnedNotice::new(42, "G");
        assert!(progress.accept_returned(new.clone()));
        assert!(progress.retire());
        assert!(!progress.accept_returned(new));
        println!("INVENTORY_PHASE_NOTICE one_shot=true request_scope_bound=true unknown_coverage=true no_counts=true duplicate_stale_retired_refused=true");
    }

    #[test]
    fn typed_progress_accepts_only_current_ordered_observations_and_retires() {
        use InventoryCoverage::{Partial, Unknown};
        let mut state = InventoryProgress::default();
        assert!(!state.accept(InventoryProgressMessage::returned(1, "G", Unknown)));
        state.begin(1, "G");
        assert!(state.current(1, "G").is_none());
        assert!(!state.accept(InventoryProgressMessage::counted(1, "G", Unknown, 5, 100)));
        assert!(!state.accept(InventoryProgressMessage::returned(2, "G", Unknown)));
        assert!(!state.accept(InventoryProgressMessage::returned(1, "H", Unknown)));
        assert!(state.accept(InventoryProgressMessage::returned(1, "g", Unknown)));
        assert_eq!(
            state.current(1, "G"),
            Some(&InventoryObservation::Returned { coverage: Unknown })
        );
        assert!(state.current(2, "G").is_none());
        assert!(state.current(1, "H").is_none());
        assert!(!state.accept(InventoryProgressMessage::returned(1, "G", Partial)));
        assert!(state.accept(InventoryProgressMessage::counted(1, "G", Partial, 5, 100)));
        let observed = InventoryObservation::Counted {
            coverage: Partial,
            observed_files: 5,
            observed_logical_bytes: 100,
        };
        assert_eq!(state.current(1, "G"), Some(&observed));
        assert!(!state.accept(InventoryProgressMessage::counted(1, "G", Partial, 6, 101)));
        assert!(!state.accept(InventoryProgressMessage::returned(1, "G", Unknown)));
        assert_eq!(state.current(1, "G"), Some(&observed));

        state.begin(2, "H");
        assert!(state.current(1, "G").is_none());
        assert!(!state.accept(InventoryProgressMessage::counted(1, "G", Partial, 5, 100)));
        assert!(state.accept(InventoryProgressMessage::returned(2, "H", Partial)));
        assert!(!state.accept(InventoryProgressMessage::counted(2, "H", Unknown, 0, 0)));
        assert_eq!(
            state.current(2, "H"),
            Some(&InventoryObservation::Returned { coverage: Partial })
        );
        assert!(state.accept(InventoryProgressMessage::counted(2, "H", Partial, 0, 0)));
        assert_eq!(
            state.current(2, "H"),
            Some(&InventoryObservation::Counted {
                coverage: Partial,
                observed_files: 0,
                observed_logical_bytes: 0,
            })
        );
        assert!(state.retire());
        assert!(state.current(2, "H").is_none());
        assert!(!state.accept(InventoryProgressMessage::returned(2, "H", Unknown)));
        assert!(!state.retire());
        state.begin(3, "H");
        assert!(
            !state.retire(),
            "no visible observation but latch still retired"
        );
        assert!(!state.accept(InventoryProgressMessage::returned(3, "H", Unknown)));
        println!("INVENTORY_PROGRESS_CONTRACT no_provider=true counted_first_refused=true wrong_epoch_drive_refused=true repeated_regressed_refused=true known_partial_not_downgraded=true explicit_zero_distinct=true new_and_retired_reject_late=true");
    }
}
