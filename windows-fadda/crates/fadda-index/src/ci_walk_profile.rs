//! Hosted benchmark counters for the existing synchronous directory walk.
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;
use std::time::Instant;

pub(crate) const FILE_SAMPLE_STRIDE: u64 = 64;

#[derive(Default)]
pub(crate) struct Calls {
    calls: u64,
    samples: u64,
    measured_ns: u128,
}

impl Calls {
    pub(crate) fn merge(&mut self, other: Self) {
        self.calls += other.calls;
        self.samples += other.samples;
        self.measured_ns += other.measured_ns;
    }

    fn json(&self) -> String {
        format!(
            "{{\"calls\":{},\"samples\":{},\"measured_ns\":{}}}",
            self.calls, self.samples, self.measured_ns
        )
    }
}

#[inline]
pub(crate) fn measure<T>(counter: Option<&mut Calls>, stride: u64, f: impl FnOnce() -> T) -> T {
    let Some(counter) = counter else {
        return f();
    };
    let sample = counter.calls.is_multiple_of(stride);
    counter.calls += 1;
    if !sample {
        return f();
    }
    let start = Instant::now();
    let result = f();
    counter.measured_ns += start.elapsed().as_nanos();
    counter.samples += 1;
    result
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Variant {
    #[default]
    Legacy,
    SingleHandle,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Sampling {
    #[default]
    Detailed,
    HitsOnly,
}

#[derive(Default)]
pub struct WalkTiming {
    pub(crate) sampling: Sampling,
    pub(crate) variant: Variant,
    pub(crate) volume_serial: Option<u32>,
    pub(crate) single_handle: Calls,
    pub(crate) single_handle_hits: u64,
    pub(crate) walk_ns: u128,
    pub(crate) aggregate_ns: u128,
    pub(crate) read_dir_open: Calls,
    pub(crate) read_dir_next: Calls,
    pub(crate) path_metadata: Calls,
    pub(crate) directory_identity: Calls,
    pub(crate) file_hardlink_identity: Calls,
    completeness_write_ns: Option<u128>,
    index_write_attempted: bool,
}

impl WalkTiming {
    pub fn hits_receipt(&self) -> Option<String> {
        (self.sampling == Sampling::HitsOnly).then(|| {
            format!(
                "{{\"schema_version\":1,\"variant\":\"single_handle\",\"single_handle_hits\":{}}}\n",
                self.single_handle_hits
            )
        })
    }

    /// Write only bounded, path-free timings. Measured time is never extrapolated.
    /// The clock calibration is after the measured walk and is not subtracted from it.
    pub fn to_json(&self, metadata_digest: &str) -> Option<String> {
        let variant = match self.variant {
            Variant::Legacy => "legacy",
            Variant::SingleHandle => "single_handle",
        };
        let completeness_write_ns = self.completeness_write_ns?;
        let baseline = Instant::now();
        let mut clock_pair_ns = [0; 2048];
        for sample in &mut clock_pair_ns {
            let start = Instant::now();
            *sample = start.elapsed().as_nanos();
        }
        let clock_calibration_total_ns = baseline.elapsed().as_nanos();
        clock_pair_ns.sort_unstable();
        let clock_pair_p50_ns = clock_pair_ns[clock_pair_ns.len() / 2];
        Some(format!(
            concat!(
                "{{\"schema_version\":2,\"variant\":\"{}\",\"metadata_digest\":\"{}\",",
                "\"single_handle\":{},\"single_handle_hits\":{},\"walk_ns\":{},\"aggregate_ns\":{},",
                "\"completeness_write_ns\":{},\"index_write_attempted\":{},",
                "\"file_sample_stride\":{},\"clock_pair_samples\":2048,",
                "\"clock_pair_p50_ns\":{},\"clock_calibration_total_ns\":{},",
                "\"read_dir_open\":{},\"read_dir_next\":{},\"path_metadata\":{},",
                "\"directory_identity\":{},\"file_hardlink_identity\":{}}}\n"
            ),
            variant,
            metadata_digest,
            self.single_handle.json(),
            self.single_handle_hits,
            self.walk_ns,
            self.aggregate_ns,
            completeness_write_ns,
            self.index_write_attempted,
            FILE_SAMPLE_STRIDE,
            clock_pair_p50_ns,
            clock_calibration_total_ns,
            self.read_dir_open.json(),
            self.read_dir_next.json(),
            self.path_metadata.json(),
            self.directory_identity.json(),
            self.file_hardlink_identity.json(),
        ))
    }
}

#[derive(Default)]
struct State {
    config: Option<(Variant, Sampling)>,
    report: Option<WalkTiming>,
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State { config: None, report: None }) };
}

/// Scoped to the current thread and dropped on any early return.
pub struct Capture(PhantomData<Rc<()>>);

impl Capture {
    pub fn begin(variant: Variant, sampling: Sampling) -> Option<Self> {
        STATE.with(|slot| {
            let mut state = slot.borrow_mut();
            if state.config.is_some()
                || (sampling == Sampling::HitsOnly && variant != Variant::SingleHandle)
            {
                return None;
            }
            state.config = Some((variant, sampling));
            Some(Self(PhantomData))
        })
    }

    pub fn finish(self) -> Option<WalkTiming> {
        STATE.with(|slot| slot.borrow_mut().report.take())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        STATE.with(|slot| *slot.borrow_mut() = State::default());
    }
}

pub fn is_active() -> bool {
    active_config().is_some_and(|(_, sampling)| sampling == Sampling::Detailed)
}

pub(crate) fn active_config() -> Option<(Variant, Sampling)> {
    STATE.with(|slot| slot.borrow().config)
}

pub(crate) fn publish(report: WalkTiming) {
    STATE.with(|slot| {
        let mut state = slot.borrow_mut();
        if state.config.is_some() {
            state.report = Some(report);
        }
    });
}

pub fn record_persistence(elapsed_ns: u128, index_write_attempted: bool) {
    STATE.with(|slot| {
        if let Some(report) = slot.borrow_mut().report.as_mut() {
            report.completeness_write_ns = Some(elapsed_ns);
            report.index_write_attempted = index_write_attempted;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampling_counts_all_calls_and_measures_only_every_64th() {
        let mut calls = Calls::default();
        for expected in 0..130 {
            assert_eq!(
                measure(Some(&mut calls), FILE_SAMPLE_STRIDE, || expected),
                expected
            );
        }
        assert_eq!(calls.calls, 130);
        assert_eq!(calls.samples, 3);
    }

    #[test]
    fn guard_clears_capture_and_records_only_complete_reports() {
        let guard = Capture::begin(Variant::Legacy, Sampling::Detailed).unwrap();
        assert!(Capture::begin(Variant::Legacy, Sampling::Detailed).is_none());
        publish(WalkTiming::default());
        record_persistence(42, false);
        assert!(guard
            .finish()
            .unwrap()
            .to_json("fixture-digest")
            .unwrap()
            .contains("\"completeness_write_ns\":42"));
        assert!(!is_active());
        assert!(Capture::begin(Variant::Legacy, Sampling::Detailed)
            .unwrap()
            .finish()
            .is_none());
    }

    #[test]
    fn hit_receipts_do_not_emit_sampled_metrics_and_reject_legacy() {
        assert!(Capture::begin(Variant::Legacy, Sampling::HitsOnly).is_none());
        let guard = Capture::begin(Variant::SingleHandle, Sampling::HitsOnly).unwrap();
        assert!(!is_active());
        let report = WalkTiming {
            sampling: Sampling::HitsOnly,
            variant: Variant::SingleHandle,
            single_handle_hits: 10,
            ..WalkTiming::default()
        };
        publish(report);
        let receipt = guard.finish().unwrap();
        assert!(receipt.to_json("unused").is_none());
        assert!(receipt
            .hits_receipt()
            .unwrap()
            .contains("\"single_handle_hits\":10"));
    }
}
