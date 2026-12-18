//! Inert display types for one explicitly selected profile. No cleanup token or action.

use crate::batch_scan::{ScanCancel, ScanEpoch};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservationRule {
    UserTemp,
    FirefoxCache,
}

impl ObservationRule {
    pub fn id(self) -> &'static str {
        match self {
            Self::UserTemp => "user_temp",
            Self::FirefoxCache => "firefox_cache2",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileObservation {
    pub relative: String,
    pub rule: ObservationRule,
    pub files: u32,
    pub logical_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvisoryReport {
    pub elapsed_ms: u128,
    pub omitted: usize,
    pub items: Vec<ProfileObservation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdvisoryError {
    Unsupported,
    InvalidSelection,
    ScopeUnavailable(String),
    IdentityChanged,
    Cancelled,
}

impl AdvisoryError {
    pub fn label_ar(&self) -> &'static str {
        match self {
            Self::Unsupported => "ملاحظات الحساب غير متاحة في الوضع ده",
            Self::InvalidSelection => "اختار مجلّد حساب مستخدم واحد مباشرة داخل Users",
            Self::ScopeUnavailable(_) => "تعذّر التحقق من المجلّد أو من أدلة التصنيف",
            Self::IdentityChanged => "تغيّرت هوية القرص أو مجلّد الحساب. اختاره من جديد",
            Self::Cancelled => "توقّفت المراجعة. لم تُعرض نتائج جزئية",
        }
    }
}

impl std::fmt::Display for AdvisoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::Unsupported => "Available on Windows only",
            Self::InvalidSelection => "Expected one explicit absolute Users profile path",
            Self::ScopeUnavailable(detail) => detail,
            Self::IdentityChanged => "Profile volume identity changed during observation",
            Self::Cancelled => "Observation cancelled",
        };
        f.write_str(text)
    }
}

#[derive(Debug, Clone)]
pub struct AdvisoryJob {
    pub epoch: ScanEpoch,
    pub profile: PathBuf,
    pub cancel: ScanCancel,
}

#[derive(Debug, Clone)]
pub struct AdvisoryCompletion {
    pub epoch: ScanEpoch,
    pub result: Result<AdvisoryReport, AdvisoryError>,
}

#[derive(Debug, Clone, Default)]
pub struct AdvisoryState {
    profile: Option<PathBuf>,
    next_epoch: u64,
    pending: Option<(ScanEpoch, ScanCancel)>,
    outcome: Option<Result<AdvisoryReport, AdvisoryError>>,
}

impl AdvisoryState {
    pub fn profile(&self) -> Option<&Path> {
        self.profile.as_deref()
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn cancelling(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|(_, cancel)| cancel.is_requested())
    }

    pub fn outcome(&self) -> Option<&Result<AdvisoryReport, AdvisoryError>> {
        self.outcome.as_ref()
    }

    pub fn select(&mut self, profile: PathBuf) -> bool {
        if self.busy() {
            return false;
        }
        self.profile = Some(profile);
        self.outcome = None;
        true
    }

    pub fn begin(&mut self) -> Option<AdvisoryJob> {
        if self.busy() {
            return None;
        }
        let profile = self.profile.clone()?;
        self.next_epoch = self.next_epoch.wrapping_add(1);
        let epoch = ScanEpoch(self.next_epoch);
        let cancel = ScanCancel::default();
        self.pending = Some((epoch, cancel.clone()));
        self.outcome = None;
        Some(AdvisoryJob {
            epoch,
            profile,
            cancel,
        })
    }

    pub fn cancel(&self) {
        if let Some((_, ref cancel)) = self.pending {
            cancel.request();
        }
    }

    pub fn finish(&mut self, completion: AdvisoryCompletion) -> bool {
        let Some((epoch, cancel)) = self.pending.as_ref() else {
            return false;
        };
        if *epoch != completion.epoch {
            return false;
        }
        let result = if cancel.is_requested() {
            Err(AdvisoryError::Cancelled)
        } else {
            completion.result
        };
        self.pending = None;
        self.outcome = Some(result);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn completed(job: &AdvisoryJob) -> AdvisoryCompletion {
        AdvisoryCompletion {
            epoch: job.epoch,
            result: Ok(AdvisoryReport {
                elapsed_ms: 12,
                omitted: 0,
                items: vec![],
            }),
        }
    }

    #[test]
    fn advisory_requires_explicit_selection_and_cancellation_suppresses_buffered_success() {
        let mut state = AdvisoryState::default();
        assert!(state.begin().is_none());
        let first = PathBuf::from(r"X:\Users\TestA");
        assert!(state.select(first.clone()));
        let job = state.begin().unwrap();
        assert_eq!(job.profile, first);
        assert!(!state.select(PathBuf::from(r"Y:\Users\TestB")));
        state.cancel();
        assert!(job.cancel.is_requested());
        assert!(
            state.begin().is_none(),
            "do not run a new worker while the old one drains"
        );
        assert!(state.finish(completed(&job)));
        assert!(matches!(
            state.outcome(),
            Some(Err(AdvisoryError::Cancelled))
        ));
    }

    #[test]
    fn older_epoch_cannot_update_new_profile_results() {
        let mut state = AdvisoryState::default();
        assert!(state.select(PathBuf::from(r"X:\Users\A")));
        let prior = state.begin().unwrap();
        assert!(state.finish(completed(&prior)));
        assert!(state.select(PathBuf::from(r"Y:\Users\B")));
        assert!(state.outcome().is_none());
        let current = state.begin().unwrap();
        assert!(!state.finish(completed(&prior)));
        assert!(state.busy());
        assert!(state.finish(completed(&current)));
    }
}
