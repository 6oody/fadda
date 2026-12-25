//! Read-only one-shot Windows text-size observation plumbing.
//! No worker is started by the default window. The current enlarged pilot
//! intentionally withholds unmeasured Restore, so automatic activation is
//! not yet safe. A future owner must keep at most one probe in flight.

use crate::transfer_text_flow::TextScale;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use windows::UI::ViewManagement::UISettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ProbeFailure {
    Apartment,
    Activation,
    Read,
    InvalidFactor,
    Spawn,
    Disconnected,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ScaleReceipt {
    pub(super) sequence: u64,
    pub(super) result: Result<TextScale, ProbeFailure>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ScaleStatus {
    Unknown(Option<ProbeFailure>),
    Observed(TextScale),
    Stale(TextScale, ProbeFailure),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct TextSizeState {
    last_sequence: u64,
    status: ScaleStatus,
}

impl Default for TextSizeState {
    fn default() -> Self {
        Self {
            last_sequence: 0,
            status: ScaleStatus::Unknown(None),
        }
    }
}

impl TextSizeState {
    /// Ignore a duplicate or out-of-order observation, even if its value
    /// differs. Return true only if the presentation/status changed.
    pub(super) fn apply(&mut self, receipt: ScaleReceipt) -> bool {
        if receipt.sequence <= self.last_sequence {
            return false;
        }
        self.last_sequence = receipt.sequence;
        let next = match receipt.result {
            Ok(scale) => ScaleStatus::Observed(scale),
            Err(error) => match self.status {
                ScaleStatus::Observed(scale) | ScaleStatus::Stale(scale, _) => {
                    ScaleStatus::Stale(scale, error)
                }
                ScaleStatus::Unknown(_) => ScaleStatus::Unknown(Some(error)),
            },
        };
        let changed = self.status != next;
        self.status = next;
        changed
    }

    pub(super) fn effective_scale(self) -> Option<TextScale> {
        match self.status {
            ScaleStatus::Observed(scale) | ScaleStatus::Stale(scale, _) => Some(scale),
            ScaleStatus::Unknown(_) => None,
        }
    }

    pub(super) fn enlarged(self) -> bool {
        self.effective_scale()
            .is_some_and(|scale| Some(scale) != TextScale::from_percent(100.0))
    }

    pub(super) fn stale(self) -> bool {
        matches!(self.status, ScaleStatus::Stale(_, _))
    }

    #[cfg(test)]
    pub(super) fn status(self) -> ScaleStatus {
        self.status
    }
}

fn checked_factor(value: f64) -> Result<TextScale, ProbeFailure> {
    if !value.is_finite() || !(1.0..=2.25).contains(&value) {
        return Err(ProbeFailure::InvalidFactor);
    }
    TextScale::from_percent((value * 100.0) as f32).ok_or(ProbeFailure::InvalidFactor)
}

/// Read on a fresh background MTA. A successful RoInitialize (including
/// S_FALSE) is balanced after dropping the UISettings instance. Never call
/// this from the paint/input thread. No HWND, setter or event subscription.
fn read_windows_text_size() -> Result<TextScale, ProbeFailure> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { RoUninitialize() };
        }
    }
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| ProbeFailure::Apartment)?;
    let _apartment = Apartment;
    let settings = UISettings::new().map_err(|_| ProbeFailure::Activation)?;
    let factor = settings.TextScaleFactor().map_err(|_| ProbeFailure::Read)?;
    checked_factor(factor)
}

/// One-shot probe owner. Receipts contain only the scalar/typed failure and
/// sequence. Polling is nonblocking; dropping the receiver does not join
/// the worker or allow a late HWND post. The optional live provider is not
/// called automatically in this revision.
#[allow(dead_code)]
pub(super) struct ScaleProbe {
    sequence: u64,
    done: bool,
    rx: Receiver<ScaleReceipt>,
}

#[allow(dead_code)]
impl ScaleProbe {
    pub(super) fn start_windows(sequence: u64) -> Result<Self, ProbeFailure> {
        Self::start_with_reader(sequence, read_windows_text_size)
    }

    pub(super) fn start_with_reader(
        sequence: u64,
        read: impl FnOnce() -> Result<TextScale, ProbeFailure> + Send + 'static,
    ) -> Result<Self, ProbeFailure> {
        let (tx, rx) = mpsc::sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("fadda-text-size-probe".into())
            .spawn(move || {
                let result = read();
                // A closed owner never receives a late receipt; no blocking
                // send or join back to the UI thread.
                let _ = tx.try_send(ScaleReceipt { sequence, result });
            })
            .map_err(|_| ProbeFailure::Spawn)?;
        drop(worker); // detach; never join on the caller/UI thread
        Ok(Self {
            sequence,
            done: false,
            rx,
        })
    }

    pub(super) fn poll(&mut self) -> Option<ScaleReceipt> {
        if self.done {
            return None;
        }
        let receipt = match self.rx.try_recv() {
            Ok(receipt) => receipt,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => ScaleReceipt {
                sequence: self.sequence,
                result: Err(ProbeFailure::Disconnected),
            },
        };
        self.done = true;
        Some(receipt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};
    use std::time::{Duration, Instant};

    #[test]
    fn injected_read_only_probe_never_waits_for_blocked_provider() {
        let gate = Arc::new(Barrier::new(2));
        let worker_gate = Arc::clone(&gate);
        // The worker cannot finish before the caller reaches the barrier.
        // A synchronous provider would deadlock this controlled fixture.
        let mut probe = ScaleProbe::start_with_reader(12, move || {
            worker_gate.wait();
            checked_factor(1.5)
        })
        .unwrap();
        assert!(probe.poll().is_none());
        gate.wait();
        let deadline = Instant::now() + Duration::from_secs(5);
        let receipt = loop {
            if let Some(receipt) = probe.poll() {
                break receipt;
            }
            assert!(
                Instant::now() < deadline,
                "injected provider did not return"
            );
            std::thread::yield_now();
        };
        assert_eq!(receipt.sequence, 12);
        assert_eq!(receipt.result, checked_factor(1.5));
        assert!(probe.poll().is_none());
    }

    #[test]
    fn observation_distinguishes_unknown_stale_and_out_of_order() {
        let mut state = TextSizeState::default();
        assert_eq!(state.status(), ScaleStatus::Unknown(None));
        assert!(state.apply(ScaleReceipt {
            sequence: 1,
            result: Err(ProbeFailure::Activation)
        }));
        assert_eq!(
            state.status(),
            ScaleStatus::Unknown(Some(ProbeFailure::Activation))
        );
        assert_eq!(state.effective_scale(), None);
        let s150 = checked_factor(1.5).unwrap();
        let s225 = checked_factor(2.25).unwrap();
        assert!(state.apply(ScaleReceipt {
            sequence: 2,
            result: Ok(s150)
        }));
        assert!(!state.apply(ScaleReceipt {
            sequence: 1,
            result: Ok(s225)
        }));
        assert_eq!(state.status(), ScaleStatus::Observed(s150));
        assert!(state.apply(ScaleReceipt {
            sequence: 3,
            result: Err(ProbeFailure::Read)
        }));
        assert_eq!(state.status(), ScaleStatus::Stale(s150, ProbeFailure::Read));
        assert_eq!(state.effective_scale(), Some(s150));
        assert!(state.enlarged() && state.stale());
        assert!(state.apply(ScaleReceipt {
            sequence: 4,
            result: Ok(s225)
        }));
        assert_eq!(state.status(), ScaleStatus::Observed(s225));
        assert!(!state.apply(ScaleReceipt {
            sequence: 5,
            result: Ok(s225)
        }));
        assert!(!state.apply(ScaleReceipt {
            sequence: 4,
            result: Ok(s150)
        }));
        assert!(state.apply(ScaleReceipt {
            sequence: 6,
            result: checked_factor(1.0)
        }));
        assert!(!state.enlarged());
        for bad in [0.99, 2.26, f64::NAN, f64::INFINITY] {
            assert_eq!(checked_factor(bad), Err(ProbeFailure::InvalidFactor));
        }
    }
}
