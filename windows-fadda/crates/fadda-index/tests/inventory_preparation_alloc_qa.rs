//! Separate baseline allocation census; instrumented shadow only for phase attribution.
#[allow(dead_code)]
#[path = "support/inventory_preparation_baseline_common.rs"]
mod common;
use common::{actual, assert_report, fixture, shadow, Fixture, PHASES, SCENARIOS};
use fadda_core::DriveInventoryReport;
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


fn start() {
    COUNT.with(|state| {
        assert!(state.get().is_none());
        state.set(Some(Counts::default()));
    });
}
fn stop() -> Counts { COUNT.with(|state| state.replace(None).unwrap()) }
fn snapshot() -> Counts { COUNT.with(|state| state.get().unwrap()) }
fn delta(a: Counts, b: Counts) -> Counts {
    Counts { alloc: a.alloc-b.alloc, realloc: a.realloc-b.realloc, bytes: a.bytes-b.bytes }
}

fn actual_census(f: &Fixture) -> (DriveInventoryReport, Counts) {
    start();
    let report = actual(f);
    let counts = stop();
    (report, counts)
}
fn shadow_census(f: &Fixture) -> (DriveInventoryReport, Counts, [Counts; 7]) {
    let mut checkpoints = [Counts::default(); 7];
    start();
    let report = shadow(f, |i| { checkpoints[i] = snapshot(); });
    let counts = stop();
    assert_eq!(counts.events(), checkpoints[6].events());
    assert_eq!(counts.bytes, checkpoints[6].bytes);
    let mut phases = [Counts::default(); 7];
    let mut previous = Counts::default();
    for i in 0..7 {
        phases[i] = delta(checkpoints[i], previous);
        previous = checkpoints[i];
    }
    (report, counts, phases)
}

#[test]
#[ignore = "release allocation census"]
fn preparation_allocation_baseline() {
    assert!(!cfg!(debug_assertions), "release required");
    for s in SCENARIOS {
        let f = fixture(s);
        let reference = actual(&f);
        let (a, actual_counts) = actual_census(&f);
        let (b, shadow_counts, phases) = shadow_census(&f);
        assert_report(&reference, &a);
        assert_report(&reference, &b);
        let allocation_totals_exact = actual_counts.alloc == shadow_counts.alloc
            && actual_counts.realloc == shadow_counts.realloc && actual_counts.bytes == shadow_counts.bytes;
        println!("PREP_ALLOC_TOTAL case={} dirs={} files={} analyzed={} actual_alloc={} actual_realloc={} actual_events={} actual_requested_bytes={} shadow_alloc={} shadow_realloc={} shadow_events={} shadow_requested_bytes={} allocation_totals_exact={} report_exact=true",s.name,s.dirs,s.files,s.analyzed,actual_counts.alloc,actual_counts.realloc,actual_counts.events(),actual_counts.bytes,shadow_counts.alloc,shadow_counts.realloc,shadow_counts.events(),shadow_counts.bytes,allocation_totals_exact);
        for (i,p) in phases.into_iter().enumerate() {
            println!("PREP_ALLOC_PHASE case={} shadow_phase={} alloc={} realloc={} events={} requested_bytes={} allocation_totals_exact={}",s.name,PHASES[i],p.alloc,p.realloc,p.events(),p.bytes,allocation_totals_exact);
        }
    }
    println!("PREP_ALLOC_DONE scenarios=7 phases=7 actual_total=true shadow_attribution=true full_fields_order_exact=true requested_bytes_not_rss=true setup_outside=true no_real_io=true");
}
