//! Standalone allocation-build test module, enabled only by explicit QA cfg.
//! Timing executable is separately built without this allocator.
use super::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Events {
    alloc_calls: usize,
    alloc_bytes: usize,
    dealloc_calls: usize,
    dealloc_bytes: usize,
    realloc_calls: usize,
    realloc_old_bytes: usize,
    realloc_new_bytes: usize,
}

impl Events {
    fn requests(self) -> usize {
        self.alloc_calls + self.realloc_calls
    }

    fn requested_bytes(self) -> usize {
        self.alloc_bytes + self.realloc_new_bytes
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counters {
    all: Events,
    nested: Events,
}

thread_local! {
    static ACTIVE: Cell<Option<Counters>> = const { Cell::new(None) };
    static IN_NESTED: Cell<bool> = const { Cell::new(false) };
}

fn record(update: impl Fn(&mut Events)) {
    let _ = ACTIVE.try_with(|active| {
        if let Some(mut count) = active.get() {
            update(&mut count.all);
            if IN_NESTED.try_with(Cell::get).unwrap_or(false) {
                update(&mut count.nested);
            }
            active.set(Some(count));
        }
    });
}

struct ScopedAllocator;

#[global_allocator]
static ALLOCATOR: ScopedAllocator = ScopedAllocator;

unsafe impl GlobalAlloc for ScopedAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            record(|c| {
                c.alloc_calls = c.alloc_calls.saturating_add(1);
                c.alloc_bytes = c.alloc_bytes.saturating_add(layout.size());
            });
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            record(|c| {
                c.alloc_calls = c.alloc_calls.saturating_add(1);
                c.alloc_bytes = c.alloc_bytes.saturating_add(layout.size());
            });
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        record(|c| {
            c.dealloc_calls = c.dealloc_calls.saturating_add(1);
            c.dealloc_bytes = c.dealloc_bytes.saturating_add(layout.size());
        });
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
            record(|c| {
                c.realloc_calls = c.realloc_calls.saturating_add(1);
                c.realloc_old_bytes = c.realloc_old_bytes.saturating_add(layout.size());
                c.realloc_new_bytes = c.realloc_new_bytes.saturating_add(new_size);
            });
        }
        new_ptr
    }
}

fn count_scope<T>(work: impl FnOnce() -> T) -> (T, Counters) {
    ACTIVE.with(|active| {
        assert!(active.replace(Some(Counters::default())).is_none());
    });
    assert!(!IN_NESTED.with(Cell::get));
    let value = black_box(work());
    assert!(!IN_NESTED.with(Cell::get));
    let events = ACTIVE.with(|active| active.replace(None).expect("active region"));
    (value, events)
}

#[derive(Default)]
struct NestedAudit {
    rows: usize,
}

impl MaterializeAudit for NestedAudit {
    fn row(&mut self, make: impl FnOnce() -> TreeNodeSummary) -> TreeNodeSummary {
        self.rows += 1;
        IN_NESTED.with(|slot| assert!(!slot.replace(true)));
        let value = make();
        IN_NESTED.with(|slot| assert!(slot.replace(false)));
        value
    }
}

fn measure_allocation_case(label: &str, f: Fixture, expect_gain: bool) -> bool {
    // The empty/no-root report has no actual projection. Calling the inert
    // empty projection here measures the direct zero-row control only.
    let root = root_args(&f.index);
    let (parent, total) = root.unwrap_or((5, 0));
    let (prior, actual_counts) =
        count_scope(|| f.index.tree_children_projection(parent, total));
    let mut old_audit = NestedAudit::default();
    let (old, old_counts) =
        count_scope(|| legacy_model(&f.index, parent, total, &mut old_audit));
    assert_projection(&prior, &old);
    // Same host/build/allocator and exact projection. Attribute nested
    // allocation events only if its complete outer event receipt equals
    // the original actual projection, not an isolated clone estimate.
    assert_eq!(actual_counts.all, old_counts.all);
    assert_eq!(actual_counts.nested, Events::default());
    if let Some(count) = prior.tracked_count {
        assert_eq!(old_audit.rows, count);
    }
    let mut new_audit = NestedAudit::default();
    let (candidate, new_counts) = count_scope(|| {
        candidate_projection(
            &f.index,
            parent,
            total,
            false,
            Fault::None,
            &mut new_audit,
        )
    });
    assert_projection(&prior, &candidate.projection);
    assert!(!candidate.fell_back);
    let nested_old_reqs = old_counts.nested.requests();
    let nested_old_bytes = old_counts.nested.requested_bytes();
    let nested_new_reqs = new_counts.nested.requests();
    let nested_new_bytes = new_counts.nested.requested_bytes();

    // Non-shell small structural gate invokes legacy directly: nested
    // attribution is intentionally not recorded by the wrapper there.
    let structural = if candidate.used_shells {
        assert_eq!(new_audit.rows, prior.rows.len());
        assert_eq!(new_audit.rows, candidate.materialized);
        assert!(new_audit.rows <= LIMIT);
        new_counts.all.requests() <= actual_counts.all.requests()
            && new_counts.all.requested_bytes() <= actual_counts.all.requested_bytes()
            && nested_new_reqs <= nested_old_reqs
            && nested_new_bytes <= nested_old_bytes
    } else {
        assert_eq!(candidate.materialized, 0);
        assert_eq!(new_audit.rows, 0);
        assert_eq!(new_counts.nested, Events::default());
        new_counts.all == actual_counts.all
    };
    let wide = !expect_gain
        || (candidate.used_shells
            && nested_old_reqs > 0
            && nested_old_bytes > 0
            && nested_new_reqs * 100 <= nested_old_reqs * 5
            && nested_new_bytes * 100 <= nested_old_bytes * 10);
    let passed = structural && wide;
    println!(
        "WIDE_SHELL_ALLOCS case={label} nodes={} analyzed={} coverage={:?} root={root:?} \
         old_constructed={} retained={} capacity={} shell={} materialized={} \
         old_nested_requests={nested_old_reqs} old_nested_bytes={nested_old_bytes} \
         new_nested_requests={nested_new_reqs} new_nested_bytes={nested_new_bytes} \
         old_outer_requests={} old_outer_bytes={} new_outer_requests={} new_outer_bytes={} \
         actual_events={:?} legacy_events={:?} candidate_events={:?} \
         expect_gain={expect_gain} structural={structural} passed={passed} exact=true",
        f.index.nodes.len(),
        f.analyzed.len(),
        f.index.file_candidate_coverage(),
        old_audit.rows,
        prior.rows.len(),
        prior.rows.capacity(),
        candidate.used_shells,
        candidate.materialized,
        actual_counts.all.requests(),
        actual_counts.all.requested_bytes(),
        new_counts.all.requests(),
        new_counts.all.requested_bytes(),
        actual_counts,
        old_counts,
        new_counts,
    );
    passed
}

#[test]
fn pure_wide_shell_nested_allocation_exact() {
    assert!(!black_box(cfg!(debug_assertions)), "release required");
    let mut wide_passed = 0usize;
    let mut controls_passed = 0usize;
    let mut failures = Vec::new();
    let mut cases = 0usize;
    visit_fixtures(|label, f, expect_gain| {
        cases += 1;
        if measure_allocation_case(label, f, expect_gain) {
            if expect_gain {
                wide_passed += 1;
            } else {
                controls_passed += 1;
            }
        } else {
            failures.push(label);
        }
    });
    assert_eq!(cases, 14);
    println!(
        "WIDE_SHELL_ALLOC_GATE cases={cases}/14 wide={wide_passed}/6 controls={controls_passed}/8 \
         actual_outer_exact=true separate_allocator_build=true no_rss_claim=true"
    );
    assert!(failures.is_empty(), "predeclared wide shell allocation gate failed: {failures:?}");
}
