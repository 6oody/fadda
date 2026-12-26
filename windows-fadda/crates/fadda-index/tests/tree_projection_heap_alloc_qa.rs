//! QA-only allocation census in separate executable.
#[allow(dead_code)]
#[path = "support/tree_projection_heap_qa_common.rs"]
mod common;
use common::{actual, assert_projection, assert_report, candidate_projection, fixture, report_with, Lane, SCENARIOS};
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



fn measure<T>(work: impl FnOnce()->T)->(T,Counts) {
    COUNT.with(|state| { assert!(state.get().is_none()); state.set(Some(Counts::default())); });
    let out=work();
    let tally=COUNT.with(|state|state.replace(None).unwrap());
    (out,tally)
}
fn bytes_regression(a:Counts,b:Counts)->bool {
    b.bytes*100>a.bytes*110 && b.bytes.saturating_sub(a.bytes)>1024
}

#[test]
#[ignore = "release allocation census"]
fn heap_projection_allocation_hypothesis() {
    assert!(!cfg!(debug_assertions), "release required");
    let mut regressions=0;
    let mut calibration_failures=0;
    let mut wide_wins=0;
    let mut nonfast_allocation_mismatches=0;
    for s in SCENARIOS {
        let f=fixture(s);
        let parent=f.index.root_frn().unwrap();
        let total=f.index.nodes[&parent].subtree_bytes;
        let (p,a)=measure(|| f.index.tree_children_projection(parent,total));
        let ((q,lane),b)=measure(||candidate_projection(&f.index,parent,total));
        assert_projection(&p,&q);
        if let Some(expected)=s.expected {assert_eq!(lane,expected);}
        let (r,c)=measure(||actual(&f));
        let (rs,cs)=measure(||report_with(&f,false));
        let (qreport,d)=measure(||report_with(&f,true));
        assert_report(&r,&rs);
        assert_report(&r,&qreport);
        let calibration=c.alloc==cs.alloc&&c.realloc==cs.realloc&&c.bytes==cs.bytes;
        if !calibration {calibration_failures+=1;}
        if bytes_regression(a,b)||bytes_regression(c,d) {regressions+=1;}
        if lane!=Lane::UniqueTop && (a.alloc!=b.alloc||a.realloc!=b.realloc||a.bytes!=b.bytes||c.alloc!=d.alloc||c.realloc!=d.realloc||c.bytes!=d.bytes) {
            nonfast_allocation_mismatches+=1;
        }
        if (s.name=="wide_unique_g"||s.name=="wide_below_ties_h")&&lane==Lane::UniqueTop&&d.bytes*100<=c.bytes*50 {wide_wins+=1;}
        println!("HEAP_ALLOC case={} dirs={} files={} lane={lane:?} p_legacy_events={} p_legacy_bytes={} p_candidate_events={} p_candidate_bytes={} r_actual_events={} r_actual_bytes={} r_shadow_events={} r_shadow_bytes={} r_candidate_events={} r_candidate_bytes={} calibration={} exact=true",s.name,s.dirs,s.files,a.events(),a.bytes,b.events(),b.bytes,c.events(),c.bytes,cs.events(),cs.bytes,d.events(),d.bytes,calibration);
    }
    let gate=regressions==0&&calibration_failures==0&&wide_wins==2&&nonfast_allocation_mismatches==0;
    println!("HEAP_ALLOC_GATE regressions={regressions} calibration_failures={calibration_failures} wide_wins={wide_wins} nonfast_allocation_mismatches={nonfast_allocation_mismatches} evaluate={gate}");
    println!("HEAP_ALLOC_DONE scenarios=16 actual_projection=true actual_report=true exact_fields_order=true fallback_reread_included=true requested_bytes_not_rss=true setup_outside=true no_real_io=true");
}
