//! Exact hosted-fixture opt-in coarse MFT phase timing. No path or IO APIs.
//! Timers surround existing read chunks and aggregate/write calls, never records.
use crate::ci_mft_chunk_plan::{ChunkMode, ChunkWitness};
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;
use std::time::Instant;

#[derive(Clone, Copy)]
pub enum Stage {
    Setup = 0,
    ReadSeek = 1,
    FixupParseIngest = 2,
    ReconcileVolume = 3,
    AggregateFinish = 4,
    MftReport = 5,
    SaveIndex = 6,
    PersistReports = 7,
}

const STAGES: usize = 8;

#[derive(Default)]
struct State {
    elapsed_ns: [u128; STAGES],
    calls: [u64; STAGES],
    scan_begins: u64,
    scan_completes: u64,
    chunks: u64,
    chunk_read_bytes: u64,
    processed_records: u64,
    complete_records: u64,
    complete_total_records: u64,
    save_attempted: bool,
    save_succeeded: bool,
    chunk_mode: Option<ChunkMode>,
    chunk_witness: Option<ChunkWitness>,
}

thread_local! {
    static ACTIVE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// No clock invoked when the feature-built binary runs with capture absent.
pub fn start(stage: Stage) -> Option<Timer> {
    ACTIVE
        .with(|slot| slot.borrow().is_some())
        .then(|| Timer {
            stage,
            started: Instant::now(),
            _not_send: PhantomData,
        })
}

pub struct Timer {
    stage: Stage,
    started: Instant,
    _not_send: PhantomData<Rc<()>>,
}

impl Drop for Timer {
    fn drop(&mut self) {
        let elapsed = self.started.elapsed().as_nanos();
        ACTIVE.with(|slot| {
            if let Some(state) = slot.borrow_mut().as_mut() {
                let index = self.stage as usize;
                state.elapsed_ns[index] = state.elapsed_ns[index].saturating_add(elapsed);
                state.calls[index] = state.calls[index].saturating_add(1);
            }
        });
    }
}

pub fn begin_scan() {
    ACTIVE.with(|slot| {
        if let Some(state) = slot.borrow_mut().as_mut() {
            state.scan_begins = state.scan_begins.saturating_add(1);
        }
    });
}

pub fn record_chunk(read_bytes: u64, processed_records: u64) {
    ACTIVE.with(|slot| {
        if let Some(state) = slot.borrow_mut().as_mut() {
            state.chunks = state.chunks.saturating_add(1);
            state.chunk_read_bytes = state.chunk_read_bytes.saturating_add(read_bytes);
            state.processed_records = state.processed_records.saturating_add(processed_records);
        }
    });
}

pub fn complete_scan(records: u64, total_records: u64) {
    ACTIVE.with(|slot| {
        if let Some(state) = slot.borrow_mut().as_mut() {
            state.scan_completes = state.scan_completes.saturating_add(1);
            state.complete_records = records;
            state.complete_total_records = total_records;
        }
    });
}

pub fn record_save(attempted: bool, succeeded: bool) {
    ACTIVE.with(|slot| {
        if let Some(state) = slot.borrow_mut().as_mut() {
            state.save_attempted = attempted;
            state.save_succeeded = succeeded;
        }
    });
}

pub fn active_chunk_mode() -> Option<ChunkMode> {
    ACTIVE.with(|slot| slot.borrow().as_ref().and_then(|s| s.chunk_mode))
}

pub fn record_chunk_witness(witness: ChunkWitness) {
    ACTIVE.with(|slot| {
        if let Some(state) = slot.borrow_mut().as_mut() {
            state.chunk_witness = Some(witness);
        }
    });
}

pub struct Capture {
    active: bool,
    _not_send: PhantomData<Rc<()>>,
}

impl Capture {
    pub fn begin() -> Option<Self> {
        Self::begin_with_chunk_mode(None)
    }

    pub fn begin_chunk_review(mode: ChunkMode) -> Option<Self> {
        Self::begin_with_chunk_mode(Some(mode))
    }

    fn begin_with_chunk_mode(mode: Option<ChunkMode>) -> Option<Self> {
        ACTIVE.with(|slot| {
            let mut state = slot.borrow_mut();
            if state.is_some() {
                return None;
            }
            *state = Some(State { chunk_mode: mode, ..State::default() });
            Some(Self {
                active: true,
                _not_send: PhantomData,
            })
        })
    }

    /// Only a single completed direct MFT scan and existing saved index qualify.
    pub fn finish(mut self) -> Option<Profile> {
        let state = ACTIVE.with(|slot| slot.borrow_mut().take())?;
        self.active = false;
        if !state.valid() {
            return None;
        }
        Some(Profile(state))
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if self.active {
            ACTIVE.with(|slot| {
                slot.borrow_mut().take();
            });
        }
    }
}

impl State {
    fn valid(&self) -> bool {
        self.scan_begins == 1
            && self.scan_completes == 1
            && self.chunks > 0
            && self.chunk_read_bytes > 0
            && self.processed_records > 0
            && self.processed_records == self.complete_records
            && self.complete_records == self.complete_total_records
            && self.calls == [1, self.chunks, self.chunks, 1, 1, 1, 1, 1]
            && self.save_attempted
            && self.save_succeeded
            && match (self.chunk_mode, self.chunk_witness.as_ref()) {
                (None, None) => true,
                (Some(mode), Some(witness)) => {
                    witness.cap_bytes == mode.capacity()
                        && witness.prefix_bytes == self.chunk_read_bytes
                        && self.processed_records.checked_mul(witness.record_size as u64)
                            == Some(witness.prefix_bytes)
                        && witness.ranges > 0
                }
                _ => false,
            }
    }
}

pub struct Profile(State);

impl Profile {
    /// Coarse scope-bound durations; decode/ingest is deliberately combined
    /// rather than per-record clocks or a changed streaming algorithm.
    /// Chunk bytes are bytes returned by existing reads, not physical I/O.
    pub fn to_json(self, inventory_return_ns: u128, terminal_return_ns: u128) -> Option<String> {
        let state = self.0;
        let ns = &state.elapsed_ns;
        let inventory_sum = ns[..6].iter().try_fold(0u128, |sum, n| sum.checked_add(*n))?;
        let measured_sum = ns.iter().try_fold(0u128, |sum, n| sum.checked_add(*n))?;
        if inventory_return_ns > terminal_return_ns
            || inventory_sum > inventory_return_ns
            || measured_sum > terminal_return_ns
            || ns[6].checked_add(ns[7])? > terminal_return_ns - inventory_return_ns
        {
            return None;
        }
        let mut json = format!(
            concat!(
                "{{\"schema_version\":1,\"chunks\":{},\"chunk_read_bytes\":{},",
                "\"processed_records\":{},\"complete_total_records\":{},",
                "\"setup_ns\":{},\"read_seek_ns\":{},\"fixup_parse_ingest_ns\":{},",
                "\"reconcile_volume_ns\":{},\"aggregate_finish_ns\":{},",
                "\"mft_report_ns\":{},\"save_index_ns\":{},\"persist_reports_ns\":{},",
                "\"inventory_measured_sum_ns\":{},\"index_saved\":true}}"
            ),
            state.chunks,
            state.chunk_read_bytes,
            state.processed_records,
            state.complete_total_records,
            ns[0],
            ns[1],
            ns[2],
            ns[3],
            ns[4],
            ns[5],
            ns[6],
            ns[7],
            inventory_sum
        );
        if let Some(witness) = state.chunk_witness {
            let _ = json.pop(); // original closing brace only
            json.push_str(&format!(
                concat!(
                    ",\"chunk_cap_bytes\":{},\"coverage_prefix_bytes\":{},\"coverage_ranges\":{},",
                    "\"record_bytes\":{},\"sector_bytes\":{},\"cluster_bytes\":{},",
                    "\"ordered_extent_prefix_sha256\":\"{}\",\"authoritative_extents\":true,\"full_delivery\":true}}"
                ),
                witness.cap_bytes,
                witness.prefix_bytes,
                witness.ranges,
                witness.record_size,
                witness.sector_size,
                witness.cluster_size,
                witness.digest
            ));
        }
        Some(json)
    }
}

/// Existing analyze JSON is byte-identical when capture is absent.
pub fn append_to_analyze_json(mut base: String, profile_json: Option<&str>) -> Option<String> {
    let Some(profile) = profile_json else {
        return Some(base);
    };
    if !base.ends_with("}\n") || !profile.starts_with('{') || !profile.ends_with('}') {
        return None;
    }
    base.truncate(base.len() - 2);
    base.push_str(",\"ci_mft_profile\":");
    base.push_str(profile);
    base.push_str("}\n");
    Some(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record_complete() {
        begin_scan();
        drop(start(Stage::Setup));
        for _ in 0..2 {
            drop(start(Stage::ReadSeek));
            drop(start(Stage::FixupParseIngest));
            record_chunk(1024, 1);
        }
        drop(start(Stage::ReconcileVolume));
        drop(start(Stage::AggregateFinish));
        drop(start(Stage::MftReport));
        complete_scan(2, 2);
        drop(start(Stage::SaveIndex));
        record_save(true, true);
        drop(start(Stage::PersistReports));
    }

    #[test]
    fn disabled_and_abandoned_capture_is_inert() {
        assert!(start(Stage::Setup).is_none());
        begin_scan();
        record_chunk(1024, 1);
        complete_scan(1, 1);
        record_save(true, true);
        let capture = Capture::begin().unwrap();
        assert!(Capture::begin().is_none());
        drop(capture);
        assert!(start(Stage::ReadSeek).is_none());
        assert!(Capture::begin().unwrap().finish().is_none());
        assert!(start(Stage::Setup).is_none());
    }

    #[test]
    fn complete_profile_uses_exact_chunk_counters_and_path_free_fields() {
        let capture = Capture::begin().unwrap();
        record_complete();
        let profile = capture.finish().unwrap();
        let json = profile.to_json(u128::MAX / 2, u128::MAX).unwrap();
        assert!(json.contains("\"chunks\":2"));
        assert!(json.contains("\"chunk_read_bytes\":2048"));
        assert!(json.contains("\"processed_records\":2"));
        assert!(json.contains("\"fixup_parse_ingest_ns\":"));
        assert!(!json.contains("target_root"));
        assert!(start(Stage::Setup).is_none());
    }

    #[test]
    fn invalid_counts_or_unbounded_phase_order_refuse() {
        let capture = Capture::begin().unwrap();
        record_complete();
        record_chunk(1024, 1);
        assert!(capture.finish().is_none());

        let capture = Capture::begin().unwrap();
        record_complete();
        record_save(true, false);
        assert!(capture.finish().is_none());

        let capture = Capture::begin().unwrap();
        record_complete();
        assert!(capture.finish().unwrap().to_json(2, 1).is_none());
    }

    #[test]
    fn chunk_capture_requires_exact_witness_and_mode() {
        let capture = Capture::begin_chunk_review(ChunkMode::MiB16).unwrap();
        record_complete();
        assert!(capture.finish().is_none());
        let capture = Capture::begin_chunk_review(ChunkMode::MiB16).unwrap();
        record_complete();
        record_chunk_witness(ChunkWitness {
            cap_bytes: ChunkMode::MiB16.capacity(),
            prefix_bytes: 2048,
            ranges: 1,
            record_size: 1024,
            sector_size: 512,
            cluster_size: 4096,
            digest: "a".repeat(64),
        });
        let json = capture.finish().unwrap().to_json(u128::MAX / 2, u128::MAX).unwrap();
        assert!(json.contains("\"chunk_cap_bytes\":16777216"));
        assert!(json.contains("\"coverage_prefix_bytes\":2048"));
        assert!(json.contains("\"authoritative_extents\":true"));
    }

    #[test]
    fn legacy_json_unchanged_and_opt_in_field_only() {
        let base = "{\"inventory_return_ns\":17,\"terminal_return_ns\":20}\n";
        assert_eq!(append_to_analyze_json(base.to_owned(), None), Some(base.to_owned()));
        assert_eq!(
            append_to_analyze_json(base.to_owned(), Some("{\"chunks\":2}")),
            Some("{\"inventory_return_ns\":17,\"terminal_return_ns\":20,\"ci_mft_profile\":{\"chunks\":2}}\n".into())
        );
        assert!(append_to_analyze_json("bad".into(), Some("{}")).is_none());
        assert!(append_to_analyze_json(base.into(), Some("bad")).is_none());
    }
}
