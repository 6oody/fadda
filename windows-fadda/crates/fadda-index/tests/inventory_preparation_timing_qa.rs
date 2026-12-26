//! Baseline-only timing. The actual Stage18 report runs with ordinary allocator.
#[allow(dead_code)]
#[path = "support/inventory_preparation_baseline_common.rs"]
mod common;

use common::{actual, assert_report, fixture, shadow, Fixture, PHASES, SCENARIOS};
use fadda_core::DriveInventoryReport;
use std::hint::black_box;
use std::time::Instant;

fn actual_timed(f: &Fixture) -> (DriveInventoryReport, u128) {
    let start = Instant::now();
    let report = actual(black_box(f));
    let elapsed = start.elapsed().as_nanos();
    black_box(&report);
    (report, elapsed)
}
fn shadow_timed(f: &Fixture) -> (DriveInventoryReport, u128, [u128; 7]) {
    let mut phases = [0u128; 7];
    let start = Instant::now();
    let mut previous = start;
    let report = shadow(black_box(f), |phase| {
        let now = Instant::now();
        phases[phase] = now.duration_since(previous).as_nanos();
        previous = now;
    });
    let elapsed = start.elapsed().as_nanos();
    black_box(&report);
    (report, elapsed, phases)
}
fn summary(mut samples: Vec<u128>) -> (u128, u128, u128) {
    samples.sort_unstable();
    (samples[0], samples[samples.len()/2], samples[samples.len()-1])
}

#[test]
#[ignore = "release-only pure prep baseline"]
fn release_preparation_baseline() {
    assert!(!cfg!(debug_assertions), "release required");
    const ROUNDS: usize = 9;
    for s in SCENARIOS {
        let f = fixture(s);
        let reference = actual(&f);
        assert_report(&reference, &actual(&f));
        let (probe, _, _) = shadow_timed(&f);
        assert_report(&reference, &probe);
        let mut actual_ns = Vec::with_capacity(ROUNDS);
        let mut shadow_ns = Vec::with_capacity(ROUNDS);
        let mut slices: [Vec<u128>; 7] = std::array::from_fn(|_| Vec::with_capacity(ROUNDS));
        for round in 0..ROUNDS {
            let (a, b) = if round % 2 == 0 {
                let b = shadow_timed(&f);
                (actual_timed(&f), b)
            } else {
                (actual_timed(&f), shadow_timed(&f))
            };
            assert_report(&reference, &a.0);
            assert_report(&reference, &b.0);
            actual_ns.push(a.1);
            shadow_ns.push(b.1);
            for i in 0..7 { slices[i].push(b.2[i]); }
        }
        let a = summary(actual_ns);
        let b = summary(shadow_ns);
        // Attribution-only comparison: if the instrumented shadow differs
        // substantially, don't interpret phase medians as actual baseline.
        let attribution_close = b.1 * 100 >= a.1 * 80 && b.1 * 100 <= a.1 * 120;
        println!("PREP_TOTAL case={} dirs={} root_fanout={} files={} analyzed={} coverage={:?} top_rows={} largest_rows={} findings={} rounds={} actual_min_ns={} actual_median_ns={} actual_max_ns={} shadow_min_ns={} shadow_median_ns={} shadow_max_ns={} attribution_close={} full_fields_order_exact=true", s.name,s.dirs,s.root_fanout,s.files,s.analyzed,reference.file_candidate_coverage,reference.top_dirs.len(),reference.largest_files.len(),reference.smart_findings.len(),ROUNDS,a.0,a.1,a.2,b.0,b.1,b.2,attribution_close);
        for (i, samples) in slices.into_iter().enumerate() {
            let p = summary(samples);
            println!("PREP_PHASE case={} shadow_phase={} min_ns={} median_ns={} max_ns={} attribution_close={}",s.name,PHASES[i],p.0,p.1,p.2,attribution_close);
        }
    }
    println!("PREP_TIMING_DONE scenarios=7 phases=7 rounds=9 actual_total=true shadow_attribution=true full_fields_order_exact=true default_allocator=true setup_outside=true output_drop_outside=true no_real_io=true");
}
