//! Separate allocation census so timing binary retains the ordinary allocator.
#[allow(dead_code)]
#[path = "support/classifier_guard_qa_common.rs"]
mod common;

use common::{corpus, run_classifier, slash_free, SCENARIOS};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default)]
struct Counts {
    alloc: u64,
    realloc: u64,
    bytes: u64,
}
impl Counts {
    fn events(self) -> u64 { self.alloc.saturating_add(self.realloc) }
}

thread_local! {
    static COUNT: Cell<Option<Counts>> = const { Cell::new(None) };
}

fn count(size: usize, realloc: bool) {
    // Only count the current measuring thread. Const-initialized Cell holds
    // counters directly and performs no allocation or logging.
    let _ = COUNT.try_with(|state| {
        if let Some(mut c) = state.get() {
            if realloc { c.realloc = c.realloc.saturating_add(1); }
            else { c.alloc = c.alloc.saturating_add(1); }
            c.bytes = c.bytes.saturating_add(size as u64);
            state.set(Some(c));
        }
    });
}

struct CountingSystem;
unsafe impl GlobalAlloc for CountingSystem {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() { count(layout.size(), false); }
        p
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() { count(layout.size(), false); }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) };
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(p, layout, new_size) };
        if !p.is_null() { count(new_size, true); }
        p
    }
}

#[global_allocator]
static ALLOC: CountingSystem = CountingSystem;

fn measure(rows: &[common::Row], candidate: bool) -> (u64, Counts) {
    COUNT.with(|state| {
        assert!(state.get().is_none());
        state.set(Some(Counts::default()));
    });
    let checksum = run_classifier(rows, candidate);
    let tally = COUNT.with(|state| state.replace(None).unwrap());
    (checksum, tally)
}

#[test]
#[ignore = "release allocation census only"]
fn count_classifier_allocations() {
    assert!(!cfg!(debug_assertions), "release required");
    let mut gate_failures = 0;
    for scenario in SCENARIOS {
        let rows = corpus(scenario);
        let free = slash_free(&rows) as u64;
        let (a_sum, a) = measure(&rows, false);
        let (b_sum, b) = measure(&rows, true);
        assert_eq!(a_sum, b_sum);
        // Predeclared: >=1 fewer successful allocation/reallocation event per
        // nonempty slash-free row, requested bytes not greater; no-slash-free
        // cases have identical counts and requested bytes. Census is not RSS.
        let ok = if free == 0 {
            a.events() == b.events() && a.bytes == b.bytes
        } else {
            a.events() >= b.events().saturating_add(free) && b.bytes < a.bytes
        };
        if !ok { gate_failures += 1; }
        println!("CLASSIFIER_ALLOC case={} rows={} slash_free={free} legacy_alloc={} legacy_realloc={} legacy_events={} legacy_bytes={} candidate_alloc={} candidate_realloc={} candidate_events={} candidate_bytes={} gate={ok} checksum_exact=true", scenario.label,scenario.n,a.alloc,a.realloc,a.events(),a.bytes,b.alloc,b.realloc,b.events(),b.bytes);
    }
    let gate = gate_failures == 0;
    println!("CLASSIFIER_ALLOC_GATE failures={gate_failures} evaluate={gate}");
    println!("CLASSIFIER_ALLOC_DONE scenarios=6 rows_total=3300000 counting_thread_only=true requested_bytes_not_rss=true setup_outside=true no_real_io=true");
}
