//! Standalone synthetic-only experiment: preparation after typed metadata is ready.
//! Never discovers/drives/opens paths, scans, runs a producer, proof/guard/model,
//! changes state, or calls the UI. Reports and summaries are actual pure methods.
use fadda_core::{
    AiSuggestion, AnalyzedItem, DirAggregate, DriveInventoryReport, FileCandidateCoverage,
    FolderClass, IndexedFileEntry, NetRefVerdict, SmartFileCategory, VerdictTier,
};
use fadda_index::mft::{MftIndexBuilder, ParsedMftRecord};
use fadda_index::smart::MAX_TRACKED_FILES;
use fadda_index::PersistentIndex;
use fadda_ui::UiSummary;
use std::hint::black_box;
use std::path::PathBuf;
use std::sync::{mpsc, atomic::{AtomicUsize, Ordering}};
use std::time::Instant;

const NOW: u64 = 1_900_000_000;
const EPOCH: u64 = 42;
const WORKERS: usize = 2;
const INPUT_ELAPSED_MS: u64 = 0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CoverageInput { KnownZero, KnownRich, Unknown }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Scope { epoch: u64, admission: usize, drive: &'static str }
#[derive(Clone, Copy)]
struct Plan {
    drive: &'static str,
    dirs: usize,
    fanout: usize,
    retained: usize,
    analyzed: usize,
    coverage: CoverageInput,
}
const PLANS: [Plan;3] = [
    Plan { drive:"q", dirs:20_013, fanout:247, retained:0, analyzed:512, coverage:CoverageInput::KnownZero },
    Plan { drive:"r", dirs:80_021, fanout:30_001, retained:6000, analyzed:6000, coverage:CoverageInput::KnownRich },
    Plan { drive:"s", dirs:200_029, fanout:883, retained:6000, analyzed:3000, coverage:CoverageInput::Unknown },
];

struct Snapshot { scope: Scope, index: PersistentIndex, analyzed: Vec<AnalyzedItem> }
fn hash(mut x:u64)->u64 {
    x^=x>>30; x=x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x^=x>>27; x=x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x^(x>>31)
}
fn frn(i:usize)->u64 { if i==0 {5} else {1000+i as u64} }

fn record(index:u64,dir:bool)->ParsedMftRecord {
    ParsedMftRecord {
        record_index:index,frn:index,parent_frn:5,is_dir:dir,
        is_reparse_or_offline:false,is_junction_or_symlink:false,is_cloud_placeholder:false,
        is_wof_file:false,name:if dir{String::new()}else{format!("typed_{index}.bin")},
        size_bytes:if dir{0}else{2*1024*1024},allocated_bytes:if dir{0}else{2*1024*1024},
        has_explicit_data:!dir,ads_stream_count:0,ads_bytes:0,dir_index_alloc_bytes:0,
        extra_hardlinks:0,mtime_secs:NOW,
    }
}

fn snapshot(admission:usize,plan:Plan)->Snapshot {
    assert!(plan.retained<=MAX_TRACKED_FILES);
    let scope=Scope{epoch:EPOCH,admission,drive:plan.drive};
    let root=PathBuf::from(format!("{}:\\fabricated-prepared-{}",plan.drive.to_ascii_uppercase(),admission));
    // Pure typed synthetic builder provides private coverage initialization.
    // No raw record parsing, OS acquisition, input path read or scan.
    let mut builder=MftIndexBuilder::with_capacity_hint(&root,plan.retained+1);
    builder.ingest(record(5,true));
    for i in 0..plan.retained {builder.ingest(record(16+i as u64,false));}
    let mut index=builder.finish(0,0,0);
    assert_eq!(index.file_candidate_coverage(),FileCandidateCoverage::RecordedBounded{retained:plan.retained});
    index.nodes.clear();
    index.nodes.reserve(plan.dirs);
    for i in 0..plan.dirs {
        let m=hash(i as u64+admission as u64*7919+121);
        let parent=if i<=plan.fanout{0}else{1+(m as usize%(i-1))};
        let name=if i==0{String::new()}else if i%11==0{format!("مجلد_😀_{i}")}else{format!("folder_{i}")};
        let path=if i==0{root.clone()}else{index.nodes[&frn(parent)].full_path.join(&name)};
        let own_bytes=if i%13==0{0}else if i%17==0{20*1024*1024}else{(m%512+1)*1024*1024};
        let own_files=(m%31) as u32;
        index.nodes.insert(frn(i),DirAggregate{
            frn:frn(i),parent_frn:frn(parent),name,full_path:path,own_bytes,own_files,
            subtree_bytes:own_bytes,subtree_files:own_files,
            newest_mtime_secs:NOW-m%100000,oldest_mtime_secs:NOW-m%3000000,
            ext_hist:[0;16],has_cache_tag:false,has_executables:false,dirty:false,cached_ai:None,
        });
    }
    let mut files:Vec<IndexedFileEntry>=Vec::with_capacity(plan.retained);
    for i in 0..plan.retained {
        let h=hash(i as u64+admission as u64*1511+700);
        let parent=if i%6==0{5}else{frn(1+h as usize%(plan.dirs-1))};
        let ext=["msi","zip","dmp","bin"][i%4];
        let name=format!("ملف_{i}.{ext}");
        let mut path=index.nodes[&parent].full_path.join(&name);
        if i%17==0 {path=path.with_file_name(format!("Downloads/{name}"));}
        if i%29==0&&i>0 {path=PathBuf::from(files[i-1].path.to_string_lossy().to_ascii_uppercase());}
        let size=if i%9==0{120*1024*1024}else{(h%350+1)*1024*1024};
        files.push(IndexedFileEntry{
            path,name,size_bytes:size,mtime_secs:NOW-(h%160)*86_400,parent_frn:parent,
            category:[SmartFileCategory::OldInstaller,SmartFileCategory::ArchiveOrBackup,SmartFileCategory::LogOrDump,SmartFileCategory::LargeForgotten][i%4],
        });
        let node=index.nodes.get_mut(&parent).unwrap();
        node.own_bytes=node.own_bytes.saturating_add(size);
        node.own_files=node.own_files.saturating_add(1);
    }
    if plan.coverage==CoverageInput::Unknown {
        index.invalidate_file_candidates();
        // Adversarial fabricated stale vector: Unknown coverage must hide it.
        index.indexed_files=files;
        assert_eq!(index.recorded_file_candidates().len(),0);
        assert_eq!(index.file_candidate_coverage(),FileCandidateCoverage::RequiresFullAnalysis);
    } else {
        index.indexed_files=files;
        assert_eq!(index.recorded_file_candidates().len(),plan.retained);
    }
    index.recompute_subtrees(); // fixture setup, never measured

    // Supplied synthetic outcome labels, no actual proof/AI or permission.
    let mut analyzed:Vec<AnalyzedItem>=Vec::with_capacity(plan.analyzed);
    for i in 0..plan.analyzed {
        let h=hash(i as u64+admission as u64*701+55);
        let node=&index.nodes[&frn(1+h as usize%(plan.dirs-1))];
        let path=if i%11==0&&i>0 {analyzed[i-1].path.clone()}else{node.full_path.clone()};
        let tier=if plan.coverage==CoverageInput::KnownZero {VerdictTier::ProtectedOrUnknown}else{
            [VerdictTier::Review,VerdictTier::FoundByAi,VerdictTier::Review,VerdictTier::ProtectedOrUnknown][i%4]
        };
        let ai=(i%3!=0).then(||AiSuggestion{
            probs:[0.0;10],top_class:[FolderClass::Cache,FolderClass::TempLog,FolderClass::DeadLeftover,FolderClass::InstallerArchive,FolderClass::BigBackupVm,FolderClass::PersonalData][i%6],
            top_confidence:0.0,junk_confidence:0.0,veto_confidence:0.0,abstained:true,
            explanation_ar:"اختبار اصطناعي".into(),explanation_en:"synthetic input".into(),
        });
        analyzed.push(AnalyzedItem{
            path,size_bytes:if i%19==0{1}else{node.subtree_bytes},file_count:node.subtree_files,
            tier,rule_id:match i%5{0=>Some("fixture_review".into()),1=>Some(String::new()),_=>None},
            owner_app:None,reason_ar:"مراجعة تجريبية، ليست إذن حذف".into(),reason_en:"synthetic supplied review, not deletion authority".into(),
            ai,netref:NetRefVerdict::default(),selected:false,
        });
    }
    Snapshot{scope,index,analyzed}
}

struct Prepared {
    scope:Scope, report:DriveInventoryReport, summary:UiSummary,
    report_ns:u128, summary_ns:u128,
}
fn prepare(s:&Snapshot)->Prepared {
    let started=Instant::now();
    let report=s.index.build_inventory_report(s.scope.drive,INPUT_ELAPSED_MS,NOW,&s.analyzed);
    let report_ns=started.elapsed().as_nanos();
    let summary_started=Instant::now();
    let summary=UiSummary::from_items(&s.analyzed,INPUT_ELAPSED_MS as u128,false,None,None,Some("بيانات اصطناعية".into()));
    let summary_ns=summary_started.elapsed().as_nanos();
    black_box((&report,&summary));
    Prepared{scope:s.scope,report,summary,report_ns,summary_ns}
}

pub fn assert_report(a: &DriveInventoryReport, b: &DriveInventoryReport) {
    assert_eq!(a.drive_letter, b.drive_letter);
    assert_eq!((a.total_files, a.total_dirs, a.total_bytes, a.elapsed_ms, a.scan_mode), (b.total_files, b.total_dirs, b.total_bytes, b.elapsed_ms, b.scan_mode));
    assert_eq!(a.top_dirs, b.top_dirs);
    for (x, y) in a.top_dirs.iter().zip(&b.top_dirs) {
        assert_eq!(x.pct_of_drive.map(f32::to_bits), y.pct_of_drive.map(f32::to_bits));
    }
    assert_eq!(a.top_dirs_tracked_count, b.top_dirs_tracked_count);
    assert_eq!(a.file_candidate_coverage, b.file_candidate_coverage);
    assert_eq!(a.largest_files, b.largest_files);
    assert_eq!(a.smart_findings, b.smart_findings);
    assert_eq!(a.duplicate_groups, b.duplicate_groups);
    assert_eq!(a.duplicate_coverage, b.duplicate_coverage);
    assert!(a.smart_findings.iter().all(|x| !x.selected));
    assert!(a.top_dirs.len() <= 150 && a.largest_files.len() <= 120 && a.smart_findings.len() <= 150);
    assert_eq!(a.duplicate_coverage, None);
    assert!(a.duplicate_groups.is_empty());
}


fn assert_summary(a:&UiSummary,b:&UiSummary) {
    assert_eq!((a.safe_bytes,a.safe_count,a.review_bytes,a.review_count,a.ai_bytes,a.ai_count,a.elapsed_ms,a.warm_path),
        (b.safe_bytes,b.safe_count,b.review_bytes,b.review_count,b.ai_bytes,b.ai_count,b.elapsed_ms,b.warm_path));
    assert_eq!(a.fallback_notice_ar,b.fallback_notice_ar);
    assert_eq!(a.low_disk_notice_ar,b.low_disk_notice_ar);
    assert_eq!(a.completeness_notice_ar,b.completeness_notice_ar);
    assert_eq!(a.headline_ar(),b.headline_ar());
    assert_eq!((a.safe_bytes,a.safe_count),(0,0));
}
fn assert_prepared(a:&Prepared,b:&Prepared) {
    assert_eq!(a.scope,b.scope);
    assert_report(&a.report,&b.report);
    assert_summary(&a.summary,&b.summary);
}
fn coverage_known(r:&DriveInventoryReport)->bool { r.file_candidate_coverage.retained_count().is_some() }
// Conservative experimental marker: a consumed current-scope report with
// known bounded candidate coverage and at least one explained, unticked row.
// Unknown still permits directory observation; it is NOT complete coverage.
fn useful(r:&DriveInventoryReport)->bool {
    coverage_known(r) && r.smart_findings.iter().any(|x|!x.reason_ar.trim().is_empty()&&!x.selected)
}

struct Batch {
    results:Vec<Prepared>, completion_order:Vec<usize>,
    first_any_ns:Option<u128>,first_useful_ns:Option<u128>,terminal_ns:u128,
    all_coverage_known:bool, consumes:[u128;3],
}
fn batch(snapshots:&[Snapshot], concurrent:bool)->Batch {
    assert_eq!(snapshots.len(),3);
    let start=Instant::now();
    let mut slots:Vec<Option<Prepared>>=std::iter::repeat_with(||None).take(snapshots.len()).collect();
    let mut order=Vec::with_capacity(snapshots.len());
    let mut first_any_ns=None;let mut first_useful_ns=None;
    let mut consumes=[0;3];
    let mut consume=|p:Prepared| {
        let i=p.scope.admission;
        assert!(i<snapshots.len());
        assert_eq!(p.scope,snapshots[i].scope);
        assert_eq!(p.scope.epoch,EPOCH);
        assert_eq!(p.report.drive_letter,p.scope.drive.to_ascii_uppercase());
        assert!(slots[i].is_none());
        let qualifies=useful(&p.report);
        let ns=start.elapsed().as_nanos();
        consumes[i]=ns;
        first_any_ns.get_or_insert(ns);
        if qualifies {first_useful_ns.get_or_insert(ns);}
        order.push(i);
        slots[i]=Some(p);
    };
    if concurrent {
        let next=AtomicUsize::new(0);
        let (tx,rx)=mpsc::channel();
        std::thread::scope(|threads|{
            for _ in 0..WORKERS {
                let sender=tx.clone();
                let next=&next;
                threads.spawn(move || loop {
                    let i=next.fetch_add(1,Ordering::Relaxed);
                    if i>=snapshots.len(){break;}
                    sender.send(prepare(black_box(&snapshots[i]))).unwrap();
                });
            }
            drop(tx);
            for p in rx {consume(p);}
        });
    } else {
        for s in snapshots {consume(prepare(black_box(s)));}
    }
    drop(consume);
    let results:Vec<_>=slots.into_iter().map(|x|x.expect("every admitted scope returned")).collect();
    let all_coverage_known=results.iter().all(|p|coverage_known(&p.report));
    let terminal_ns=start.elapsed().as_nanos();
    assert_eq!(order.len(),3);
    assert!(consumes.iter().all(|&t|t<=terminal_ns));
    if let Some(t)=first_useful_ns {assert!(t<=terminal_ns);}
    Batch{results,completion_order:order,first_any_ns,first_useful_ns,terminal_ns,all_coverage_known,consumes}
}

fn assert_batch(reference:&[Prepared], b:&Batch, has_useful:bool) {
    assert_eq!(reference.len(),b.results.len());
    for (i,(x,y)) in reference.iter().zip(&b.results).enumerate() {
        assert_eq!(y.scope.admission,i);assert_prepared(x,y);
    }
    let mut order=b.completion_order.clone();order.sort_unstable();
    assert_eq!(order,[0,1,2]);
    assert!(b.first_any_ns.is_some());
    assert_eq!(b.first_useful_ns.is_some(),has_useful);
    let expected_known=reference.iter().all(|p|coverage_known(&p.report));
    assert_eq!(b.all_coverage_known,expected_known);
    if has_useful {assert_eq!(b.first_useful_ns,Some(b.consumes[1]));}
}
fn verify_fixture(snapshots:&[Snapshot], r:&[Prepared]) {
    assert_eq!(snapshots.len(),3);
    assert_eq!(r[0].report.file_candidate_coverage,FileCandidateCoverage::RecordedBounded{retained:0});
    assert!(r[0].report.smart_findings.is_empty()&&!useful(&r[0].report));
    assert_eq!(r[1].report.file_candidate_coverage,FileCandidateCoverage::RecordedBounded{retained:6000});
    assert!(useful(&r[1].report)&&!r[1].report.largest_files.is_empty());
    assert_eq!(r[2].report.file_candidate_coverage,FileCandidateCoverage::RequiresFullAnalysis);
    assert!(!useful(&r[2].report)&&r[2].report.largest_files.is_empty());
    assert!(r[2].report.smart_findings.iter().all(|f|f.is_dir));
    assert!(snapshots[2].index.indexed_files.len()==6000&&snapshots[2].index.recorded_file_candidates().is_empty());
    for p in r {assert_eq!((p.summary.safe_bytes,p.summary.safe_count),(0,0));}
}

#[test]
fn synthetic_batch_empty_control() {
    let snapshots:Vec<_>=(0..3).map(|i|{
        let plan=Plan{drive:["q","r","s"][i],dirs:13+i,fanout:3,retained:0,analyzed:0,
            coverage:if i==2{CoverageInput::Unknown}else{CoverageInput::KnownZero}};
        snapshot(i,plan)
    }).collect();
    let reference:Vec<_>=snapshots.iter().map(prepare).collect();
    for mode in [false,true] {
        let b=batch(&snapshots,mode);
        assert_batch(&reference,&b,false);
        assert!(!b.all_coverage_known);
        assert_eq!(b.first_useful_ns,None);
    }
    println!("BATCH_EMPTY_CONTROL scopes=3 serial_and_two_worker=true first_useful=null unknown_never_complete=true exact=true no_real_io=true");
}

fn stats(mut values:Vec<u128>)->(u128,u128,u128,u128) {
    values.sort_unstable();
    let n=values.len();
    (values[0],values[(n*50).div_ceil(100)-1],values[(n*95).div_ceil(100)-1],values[n-1])
}
struct Samples {
    first_any:Vec<u128>,first_useful:Vec<u128>,terminal:Vec<u128>,
    per_report:[Vec<u128>;3],per_summary:[Vec<u128>;3],per_consume:[Vec<u128>;3],
    first_any_scope:[usize;3],
}
impl Samples {
    fn new()->Self {
        Self{first_any:Vec::new(),first_useful:Vec::new(),terminal:Vec::new(),
            per_report:std::array::from_fn(|_|Vec::new()),per_summary:std::array::from_fn(|_|Vec::new()),
            per_consume:std::array::from_fn(|_|Vec::new()),first_any_scope:[0;3]}
    }
    fn push(&mut self,b:&Batch) {
        self.first_any.push(b.first_any_ns.unwrap());self.first_useful.push(b.first_useful_ns.unwrap());
        self.terminal.push(b.terminal_ns);self.first_any_scope[b.completion_order[0]]+=1;
        for i in 0..3 {self.per_report[i].push(b.results[i].report_ns);self.per_summary[i].push(b.results[i].summary_ns);self.per_consume[i].push(b.consumes[i]);}
    }
    fn print(self,mode:&str)->(u128,u128) {
        let a=stats(self.first_any);let u=stats(self.first_useful);let t=stats(self.terminal);
        println!("BATCH_TIMING mode={mode} first_any_min_ns={} first_any_p50_ns={} first_any_p95_ns={} first_any_max_ns={} first_useful_min_ns={} first_useful_p50_ns={} first_useful_p95_ns={} first_useful_max_ns={} terminal_min_ns={} terminal_p50_ns={} terminal_p95_ns={} terminal_max_ns={} first_any_scope_counts={:?} unknown_never_complete=true",a.0,a.1,a.2,a.3,u.0,u.1,u.2,u.3,t.0,t.1,t.2,t.3,self.first_any_scope);
        for (i,((r,s),c)) in self.per_report.into_iter().zip(self.per_summary).zip(self.per_consume).enumerate() {
            let r=stats(r);let s=stats(s);let c=stats(c);
            println!("BATCH_SCOPE mode={mode} admission={i} report_p50_ns={} report_p95_ns={} summary_p50_ns={} summary_p95_ns={} consumed_p50_ns={} consumed_p95_ns={}",r.1,r.2,s.1,s.2,c.1,c.2);
        }
        (u.2,t.2)
    }
}

#[test]
#[ignore="release-only synthetic post-acquisition paired timing"]
fn release_multi_volume_preparation() {
    assert!(!cfg!(debug_assertions),"release required");
    const ROUNDS:usize=31;
    let snapshots:Vec<_>=PLANS.into_iter().enumerate().map(|(i,p)|snapshot(i,p)).collect();
    let reference:Vec<_>=snapshots.iter().map(prepare).collect();
    verify_fixture(&snapshots,&reference);
    for i in 0..3 {
        println!("BATCH_INPUT admission={i} dirs={} supplied_analyzed={} observed_file_candidate_coverage={:?} largest={} findings={} useful={}",snapshots[i].index.nodes.len(),snapshots[i].analyzed.len(),reference[i].report.file_candidate_coverage,reference[i].report.largest_files.len(),reference[i].report.smart_findings.len(),useful(&reference[i].report));
    }
    for mode in [false,true] {
        let b=batch(&snapshots,mode);
        assert_batch(&reference,&b,true);assert!(!b.all_coverage_known);
    }
    let mut serial=Samples::new();let mut parallel=Samples::new();
    for round in 0..ROUNDS {
        let (a,b)=if round%2==0 {
            let b=batch(&snapshots,true);(batch(&snapshots,false),b)
        }else{(batch(&snapshots,false),batch(&snapshots,true))};
        assert_batch(&reference,&a,true);assert_batch(&reference,&b,true);
        assert!(!a.all_coverage_known&&!b.all_coverage_known);
        serial.push(&a);parallel.push(&b);
    }
    let (sf,st)=serial.print("serial");
    let (pf,pt)=parallel.print("two_worker");
    // Frozen decision gate: >=10% full terminal p95 gain; no meaningful
    // first-useful p95 regression (>5% and >0.1 ms absolute).
    let terminal_win=pt*100<=st*90;
    let first_penalty=pf*100>sf*105&&pf.saturating_sub(sf)>100_000;
    println!("BATCH_GATE terminal_win={terminal_win} first_useful_penalty={first_penalty} evaluate={}",terminal_win&&!first_penalty);
    println!("BATCH_DONE scopes=3 paired_samples=31 workers=2 nearest_rank_p50_p95=true exact_reports_summary_order_coverage=true setup_outside=true supplied_inputs_no_proof_ai_authority=true no_io_no_scan_no_ui_visible_claim=true");
}
