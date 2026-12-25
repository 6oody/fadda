//! Staged read-only InventoryReturned progress contract.
//!
//! No worker/backend/provider emission is enabled. Observation events and their
//! acceptance are test-only until a truthful live source and message transport
//! are independently verified. A progress latch never owns action state.

#[allow(dead_code)] // Dormant until a verified producer is explicitly integrated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InventoryCoverage {
    Unknown,
    Partial,
}

#[allow(dead_code)] // Non-test renderer is compiled; no runtime construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InventoryObservation {
    Returned { coverage: InventoryCoverage },
    Counted {
        coverage: InventoryCoverage,
        observed_files: u64,
        observed_logical_bytes: u64,
    },
}

impl InventoryObservation {
    pub(crate) fn coverage(self) -> InventoryCoverage {
        match self {
            Self::Returned { coverage } | Self::Counted { coverage, .. } => coverage,
        }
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
        Self { scan_id, drive: drive.into(), observation: InventoryObservation::Returned { coverage } }
    }

    pub(crate) fn counted(
        scan_id: u64, drive: &str, coverage: InventoryCoverage,
        observed_files: u64, observed_logical_bytes: u64,
    ) -> Self {
        Self {
            scan_id, drive: drive.into(),
            observation: InventoryObservation::Counted { coverage, observed_files, observed_logical_bytes },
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
    #[cfg(test)]
    pub(crate) fn begin(&mut self, scan_id: u64, drive: &str) {
        self.pending = Some(PendingInventory { scan_id, drive: drive.into(), observation: None });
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

    #[cfg(test)]
    pub(crate) fn accept(&mut self, message: InventoryProgressMessage) -> bool {
        let Some(pending) = self.pending.as_mut() else { return false; };
        if message.scan_id != pending.scan_id || !message.drive.eq_ignore_ascii_case(&pending.drive) {
            return false;
        }
        let admissible = match (pending.observation, message.observation) {
            (None, InventoryObservation::Returned { .. }) => true,
            (Some(InventoryObservation::Returned { coverage: before }),
                InventoryObservation::Counted { coverage: after, .. }) =>
                    !(before == InventoryCoverage::Partial && after == InventoryCoverage::Unknown),
            // No counted-first, repeated/replacement, regression or additional counts.
            _ => false,
        };
        if !admissible { return false; }
        pending.observation = Some(message.observation);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(state.current(1, "G"), Some(&InventoryObservation::Returned { coverage: Unknown }));
        assert!(state.current(2, "G").is_none());
        assert!(state.current(1, "H").is_none());
        assert!(!state.accept(InventoryProgressMessage::returned(1, "G", Partial)));
        assert!(state.accept(InventoryProgressMessage::counted(1, "G", Partial, 5, 100)));
        let observed = InventoryObservation::Counted {
            coverage: Partial, observed_files: 5, observed_logical_bytes: 100,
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
        assert_eq!(state.current(2, "H"), Some(&InventoryObservation::Returned { coverage: Partial }));
        assert!(state.accept(InventoryProgressMessage::counted(2, "H", Partial, 0, 0)));
        assert_eq!(state.current(2, "H"), Some(&InventoryObservation::Counted {
            coverage: Partial, observed_files: 0, observed_logical_bytes: 0,
        }));
        assert!(state.retire());
        assert!(state.current(2, "H").is_none());
        assert!(!state.accept(InventoryProgressMessage::returned(2, "H", Unknown)));
        assert!(!state.retire());
        state.begin(3, "H");
        assert!(!state.retire(), "no visible observation but latch still retired");
        assert!(!state.accept(InventoryProgressMessage::returned(3, "H", Unknown)));
        println!("INVENTORY_PROGRESS_CONTRACT no_provider=true counted_first_refused=true wrong_epoch_drive_refused=true repeated_regressed_refused=true known_partial_not_downgraded=true explicit_zero_distinct=true new_and_retired_reject_late=true");
    }
}
