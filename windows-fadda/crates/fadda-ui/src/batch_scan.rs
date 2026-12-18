//! Pure coordination for a read-only, sequential volume scan.
//!
//! The UI and worker share an atomic cancel token. Backends must poll it between
//! bounded chunks; checking only between volumes does not interrupt a scan.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanEpoch(pub u64);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct VolumeKey {
    /// Mount presented to the user. The backend opens this only after checking identity.
    pub mount: PathBuf,
    /// Kernel volume ID, not a drive letter or volume label.
    pub identity: String,
}

#[derive(Debug, Clone, Default)]
pub struct ScanCancel(Arc<AtomicBool>);

impl ScanCancel {
    pub fn request(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_requested(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanPhase {
    Enumerating,
    Classifying,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub phase: ScanPhase,
    /// Count is phase-local. No percentage is implied.
    pub records_seen: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PlanError {
    NoVolumes,
    MissingIdentity(PathBuf),
    DuplicateIdentity(String),
}

pub struct BatchPlan {
    epoch: ScanEpoch,
    ordered: Vec<VolumeKey>,
    cancel: ScanCancel,
}

impl BatchPlan {
    pub fn new(epoch: ScanEpoch, ordered: Vec<VolumeKey>) -> Result<Self, PlanError> {
        if ordered.is_empty() {
            return Err(PlanError::NoVolumes);
        }
        let mut identities = BTreeSet::new();
        for volume in &ordered {
            if volume.identity.is_empty() {
                return Err(PlanError::MissingIdentity(volume.mount.clone()));
            }
            let normalized_id = volume.identity.to_ascii_lowercase();
            if !identities.insert(normalized_id.clone()) {
                return Err(PlanError::DuplicateIdentity(normalized_id));
            }
        }
        Ok(Self {
            epoch,
            ordered,
            cancel: ScanCancel::default(),
        })
    }
}

#[derive(Debug)]
pub struct ScanEvent<R> {
    pub epoch: ScanEpoch,
    pub update: Update<R>,
}

#[derive(Debug)]
pub enum Update<R> {
    Started(VolumeKey),
    Progressed(VolumeKey, Progress),
    Completed(VolumeKey, Arc<R>),
    Failed(VolumeKey, String),
    Finished { cancelled: bool },
}

/// Run on the existing worker. Failure of one volume does not stop the others.
/// 'scan' must re-check the volume identity and return a complete report or an error.
/// The published report is for browsing only; do not put deletion tokens in it.
pub fn run_batch<R>(
    plan: &BatchPlan,
    mut scan: impl FnMut(&VolumeKey, &ScanCancel, &mut dyn FnMut(Progress)) -> Result<R, String>,
    mut publish: impl FnMut(ScanEvent<R>),
) {
    let mut send = |update| {
        publish(ScanEvent {
            epoch: plan.epoch,
            update,
        })
    };
    for volume in &plan.ordered {
        if plan.cancel.is_requested() {
            break;
        }
        send(Update::Started(volume.clone()));
        if plan.cancel.is_requested() {
            break;
        }
        let result = scan(volume, &plan.cancel, &mut |progress| {
            if !plan.cancel.is_requested() {
                send(Update::Progressed(volume.clone(), progress));
            }
        });
        if plan.cancel.is_requested() {
            break; // Do not publish an in-flight partial result or start the next volume.
        }
        send(match result {
            Ok(report) => Update::Completed(volume.clone(), Arc::new(report)),
            Err(error) => Update::Failed(volume.clone(), error),
        });
    }
    send(Update::Finished {
        cancelled: plan.cancel.is_requested(),
    });
}

#[derive(Debug)]
pub enum VolumeState<R> {
    Waiting,
    Scanning(Option<Progress>),
    Complete(Arc<R>),
    Failed(String),
    Interrupted,
    NotScanned,
}

/// Frontend reducer. One instance per epoch. Never mutates a completed report.
pub struct BatchView<R> {
    epoch: ScanEpoch,
    cancel: ScanCancel,
    volumes: BTreeMap<VolumeKey, VolumeState<R>>,
    finished: Option<bool>,
}

impl<R> BatchView<R> {
    pub fn new(plan: &BatchPlan) -> Self {
        Self {
            epoch: plan.epoch,
            cancel: plan.cancel.clone(),
            volumes: plan
                .ordered
                .iter()
                .cloned()
                .map(|v| (v, VolumeState::Waiting))
                .collect(),
            finished: None,
        }
    }

    /// Called by the UI directly, not by enqueuing a command behind an active scan.
    pub fn request_cancel(&self) {
        if self.finished.is_none() {
            self.cancel.request();
        }
    }

    pub fn volume(&self, key: &VolumeKey) -> Option<&VolumeState<R>> {
        self.volumes.get(key)
    }

    /// None while active; otherwise true if interrupted, false if all attempts ended.
    pub fn finished(&self) -> Option<bool> {
        self.finished
    }

    pub fn apply(&mut self, event: ScanEvent<R>) -> bool {
        if event.epoch != self.epoch || self.finished.is_some() {
            return false;
        }
        let cancelled_here = self.cancel.is_requested();
        let (key, next) = match event.update {
            Update::Finished { cancelled } => {
                let cancelled = cancelled || cancelled_here;
                if !cancelled
                    && self.volumes.values().any(|state| {
                        matches!(state, VolumeState::Waiting | VolumeState::Scanning(_))
                    })
                {
                    return false;
                }
                if cancelled {
                    for state in self.volumes.values_mut() {
                        match state {
                            VolumeState::Waiting => *state = VolumeState::NotScanned,
                            VolumeState::Scanning(_) => *state = VolumeState::Interrupted,
                            _ => {}
                        }
                    }
                }
                self.finished = Some(cancelled);
                return true;
            }
            _ if cancelled_here => return false,
            Update::Started(key) => (key, VolumeState::Scanning(None)),
            Update::Progressed(key, progress) => (key, VolumeState::Scanning(Some(progress))),
            Update::Completed(key, report) => (key, VolumeState::Complete(report)),
            Update::Failed(key, error) => (key, VolumeState::Failed(error)),
        };
        let Some(current) = self.volumes.get_mut(&key) else {
            return false;
        };
        let valid = matches!(
            (&*current, &next),
            (VolumeState::Waiting, VolumeState::Scanning(None))
                | (VolumeState::Scanning(_), VolumeState::Scanning(Some(_)))
                | (
                    VolumeState::Scanning(_),
                    VolumeState::Complete(_) | VolumeState::Failed(_)
                )
        );
        if valid {
            *current = next;
        }
        valid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(letter: char) -> VolumeKey {
        VolumeKey {
            mount: PathBuf::from(format!("{letter}:\\")),
            identity: letter.to_string().to_ascii_lowercase(),
        }
    }

    #[test]
    fn cancellation_is_out_of_band_and_skips_remaining_volumes() {
        let (c, d, e) = (volume('C'), volume('D'), volume('E'));
        let epoch = ScanEpoch(8);
        let plan = BatchPlan::new(epoch, vec![c.clone(), d.clone(), e.clone()]).unwrap();
        let mut view = BatchView::new(&plan);
        let cancel_from_ui = view.cancel.clone();
        let mut visited = Vec::new();
        run_batch(
            &plan,
            |key, cancel, report| {
                visited.push(key.clone());
                report(Progress {
                    phase: ScanPhase::Enumerating,
                    records_seen: 5,
                });
                if *key == d {
                    cancel_from_ui.request();
                    assert!(cancel.is_requested());
                }
                Ok(42)
            },
            |event| {
                assert!(view.apply(event));
            },
        );
        assert_eq!(visited, [c.clone(), d.clone()]);
        assert!(matches!(view.volume(&c), Some(VolumeState::Complete(value)) if **value == 42));
        assert!(matches!(view.volume(&d), Some(VolumeState::Interrupted)));
        assert!(matches!(view.volume(&e), Some(VolumeState::NotScanned)));
        assert_eq!(view.finished(), Some(true));
    }

    #[test]
    fn stale_or_unexpected_events_cannot_replace_an_immutable_report() {
        let c = volume('C');
        let active = ScanEpoch(11);
        let plan = BatchPlan::new(active, vec![c.clone()]).unwrap();
        let mut view = BatchView::new(&plan);
        assert!(!view.apply(ScanEvent {
            epoch: ScanEpoch(10),
            update: Update::Started(c.clone())
        }));
        assert!(!view.apply(ScanEvent {
            epoch: active,
            update: Update::Completed(c.clone(), Arc::new(6))
        }));
        assert!(view.apply(ScanEvent {
            epoch: active,
            update: Update::Started(c.clone())
        }));
        assert!(view.apply(ScanEvent {
            epoch: active,
            update: Update::Completed(c.clone(), Arc::new(8))
        }));
        assert!(!view.apply(ScanEvent {
            epoch: active,
            update: Update::Completed(c.clone(), Arc::new(9))
        }));
        assert!(matches!(view.volume(&c), Some(VolumeState::Complete(value)) if **value == 8));
    }

    #[test]
    fn failure_on_one_volume_does_not_hide_another_ones_result() {
        let (c, d) = (volume('C'), volume('D'));
        let plan = BatchPlan::new(ScanEpoch(9), vec![c.clone(), d.clone()]).unwrap();
        let mut view = BatchView::new(&plan);
        run_batch(
            &plan,
            |key, _, _| {
                if *key == c {
                    Err("Access denied".into())
                } else {
                    Ok(7)
                }
            },
            |event| assert!(view.apply(event)),
        );
        assert!(
            matches!(view.volume(&c), Some(VolumeState::Failed(error)) if error == "Access denied")
        );
        assert!(matches!(view.volume(&d), Some(VolumeState::Complete(value)) if **value == 7));
        assert_eq!(view.finished(), Some(false));
    }

    #[test]
    fn volume_aliases_do_not_duplicate_work() {
        let c = volume('C');
        let alias = VolumeKey {
            mount: PathBuf::from(r"D:\"),
            identity: "C".into(),
        };
        assert!(matches!(
            BatchPlan::new(ScanEpoch(9), vec![c, alias]),
            Err(PlanError::DuplicateIdentity(identity)) if identity == "c"
        ));
    }

    #[test]
    fn cancelled_view_does_not_accept_buffered_completion() {
        let c = volume('C');
        let epoch = ScanEpoch(4);
        let plan = BatchPlan::new(epoch, vec![c.clone()]).unwrap();
        let mut view = BatchView::new(&plan);
        assert!(view.apply(ScanEvent {
            epoch,
            update: Update::Started(c.clone())
        }));
        view.request_cancel();
        assert!(!view.apply(ScanEvent {
            epoch,
            update: Update::Completed(c.clone(), Arc::new(4))
        }));
        assert!(view.apply(ScanEvent {
            epoch,
            update: Update::Finished { cancelled: false }
        }));
        assert!(matches!(view.volume(&c), Some(VolumeState::Interrupted)));
    }
}
