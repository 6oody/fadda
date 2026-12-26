//! QA-only top150 exact borrowed projection hypothesis, ordinary allocator timing.
#[allow(dead_code)]
#[path = "support/tree_projection_heap_qa_common.rs"]
mod common;
use common::{actual, assert_projection, assert_report, candidate_projection, fixture, report_with, Fixture, Lane, Scenario, Shape, SCENARIOS};
use fadda_core::{DriveInventoryReport, TreeChildrenProjection};
use std::hint::black_box;
use std::path::PathBuf;
use std::time::Instant;

#[test]
fn exact_projection_malformed_aliases() {
    let mut f = fixture(Scenario { name:"pure_malformed", dirs:12, root_fanout:11, files:8, analyzed:5, unavailable:false, shape:Shape::Unique, expected:None });
    let alias = f.index.nodes[&1001].full_path.clone();
    let n = f.index.nodes.get_mut(&1002).unwrap();
    n.frn = 1001; // mismatched map key and repeated FRN
    n.full_path = alias.clone();
    n.name = String::new();
    n.subtree_bytes = u64::MAX;
    let n = f.index.nodes.get_mut(&1003).unwrap();
    n.frn = 5; // legacy test uses n.frn, so this row is excluded
    f.index.nodes.get_mut(&1004).unwrap().subtree_bytes = 0;
    let n = f.index.nodes.get_mut(&1005).unwrap();
    n.name.clear();
    n.full_path = PathBuf::from(r"Q:\synthetic\مجلد_😀");
    #[cfg(windows)]
    {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        let mut units: Vec<u16> = r"Q:\synthetic\".encode_utf16().collect();
        units.push(0xd800);
        n.full_path = PathBuf::from(OsString::from_wide(&units));
    }
    f.index.indexed_files[0].size_bytes = 0;
    f.index.indexed_files[1].path = alias;
    f.index.indexed_files[1].parent_frn = 5;
    f.index.indexed_files[1].size_bytes = u64::MAX;
    f.index.indexed_files[2].path = f.index.indexed_files[1].path.clone();
    f.index.indexed_files[2].size_bytes = u64::MAX;
    f.index.indexed_files[2].parent_frn = 5;
    let mut checks = 0;
    for parent in [5, 1001, 999999] {
        for total in [0, 1, 1024 * 1024, u64::MAX] {
            let a = f.index.tree_children_projection(parent, total);
            let b = candidate_projection(&f.index, parent, total);
            assert_projection(&a, &b.0);
            checks += 1;
        }
    }
    let baseline = actual(&f);
    assert_report(&baseline, &report_with(&f, true));
    let stale = f.index.indexed_files[1].clone();
    f.index.invalidate_file_candidates();
    f.index.indexed_files.push(stale); // intentionally stale metadata cannot become a recorded row
    for parent in [5, 1001, 999999] {
        for total in [0, 1, 1024 * 1024, u64::MAX] {
            let a = f.index.tree_children_projection(parent, total);
            let b = candidate_projection(&f.index, parent, total);
            assert_projection(&a, &b.0);
            assert_eq!(b.0.tracked_count, None);
            checks += 1;
        }
    }
    assert_report(&actual(&f), &report_with(&f, true));
    println!("HEAP_MALFORMED checks={checks} zero_unknown_aliases_key_mismatch_utf16=true full_report_exact=true no_real_io=true");
}

fn project_timed(f: &Fixture, parent: u64, total: u64, alt: bool) -> (TreeChildrenProjection, u128) {
    let start = Instant::now();
    let p = if alt { candidate_projection(black_box(&f.index), parent, total).0 } else { black_box(&f.index).tree_children_projection(parent, total) };
    let ns = start.elapsed().as_nanos();
    black_box(&p);
    (p, ns)
}
fn report_timed(f: &Fixture, mode: usize) -> (DriveInventoryReport,u128) {
    let start = Instant::now();
    let r = match mode {
        0 => actual(black_box(f)),
        1 => report_with(black_box(f),false),
        _ => report_with(black_box(f),true),
    };
    let ns = start.elapsed().as_nanos();
    black_box(&r);
    (r,ns)
}
fn summary(mut samples: Vec<u128>) -> (u128,u128,u128) {
    samples.sort_unstable();
    (samples[0],samples[samples.len()/2],samples[samples.len()-1])
}
fn significant_regression(a:u128,b:u128,percent:u128,epsilon:u128) -> bool {
    b*100 > a*(100+percent) && b.saturating_sub(a)>epsilon
}

#[test]
#[ignore = "release-only total prep and projection timing"]
fn release_heap_projection_hypothesis() {
    assert!(!cfg!(debug_assertions), "release required");
    const ROUNDS: usize = 7;
    let mut report_regressions=0;
    let mut projection_regressions=0;
    let mut calibration_failures=0;
    let mut wide_wins=0;
    for s in SCENARIOS {
        let f=fixture(s);
        let parent=f.index.root_frn().unwrap();
        let total=f.index.nodes[&parent].subtree_bytes;
        let p=f.index.tree_children_projection(parent,total);
        let (q,lane)=candidate_projection(&f.index,parent,total);
        if let Some(expected)=s.expected { assert_eq!(lane,expected); }
        assert_projection(&p,&q);
        let reference=actual(&f);
        assert_report(&reference,&report_with(&f,false));
        assert_report(&reference,&report_with(&f,true));
        let mut projections:[Vec<u128>;2]=std::array::from_fn(|_|Vec::new());
        let mut reports:[Vec<u128>;3]=std::array::from_fn(|_|Vec::new());
        for r in 0..ROUNDS {
            let (a,b)=if r%2==0 {
                let b=project_timed(&f,parent,total,true); (project_timed(&f,parent,total,false),b)
            } else {
                (project_timed(&f,parent,total,false),project_timed(&f,parent,total,true))
            };
            assert_projection(&p,&a.0);
            assert_projection(&p,&b.0);
            projections[0].push(a.1);projections[1].push(b.1);
            let order=match r%3 {0=>[0,1,2],1=>[2,0,1],_=>[1,2,0]};
            for mode in order {
                let (out,ns)=report_timed(&f,mode);
                assert_report(&reference,&out);
                reports[mode].push(ns);
            }
        }
        let [p0,p1]=projections.map(summary);
        let [r0,r1,r2]=reports.map(summary);
        if significant_regression(p0.1,p1.1,10,10_000) { projection_regressions+=1; }
        if significant_regression(r0.1,r2.1,5,100_000) { report_regressions+=1; }
        let calibration=(r1.1*100>=r0.1*80 && r1.1*100<=r0.1*120) || r1.1.abs_diff(r0.1)<=100_000;
        if !calibration { calibration_failures+=1; }
        if (s.name=="wide_unique_g"||s.name=="wide_below_ties_h") && lane==Lane::UniqueTop && r2.1*100<=r0.1*80 { wide_wins+=1; }
        println!("HEAP_TIMING case={} dirs={} fanout={} files={} analyzed={} lane={lane:?} tracked={:?} rows={} rounds={ROUNDS} p_legacy_min_ns={} p_legacy_median_ns={} p_legacy_max_ns={} p_candidate_min_ns={} p_candidate_median_ns={} p_candidate_max_ns={} r_actual_min_ns={} r_actual_median_ns={} r_actual_max_ns={} r_shadow_median_ns={} r_candidate_min_ns={} r_candidate_median_ns={} r_candidate_max_ns={} calibration={} exact=true",s.name,s.dirs,s.root_fanout,s.files,s.analyzed,p.tracked_count,p.rows.len(),p0.0,p0.1,p0.2,p1.0,p1.1,p1.2,r0.0,r0.1,r0.2,r1.1,r2.0,r2.1,r2.2,calibration);
    }
    let gate=projection_regressions==0&&report_regressions==0&&calibration_failures==0&&wide_wins==2;
    println!("HEAP_SPEED_GATE projection_regressions={projection_regressions} report_regressions={report_regressions} calibration_failures={calibration_failures} wide_wins={wide_wins} evaluate={gate}");
    println!("HEAP_TIMING_DONE scenarios=16 rounds=7 actual_projection=true actual_report=true exact_fields_order=true fallback_reread_included=true setup_outside=true default_allocator=true no_real_io=true");
}
