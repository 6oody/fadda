// QA-only synthetic exact state format compatibility. Never included in production crate source.
#![cfg(windows)]
use std::path::{Path, PathBuf};
use std::os::windows::fs::MetadataExt;
use std::fs;
use std::io::Write;

fn ordinary_dir(path: &Path) {
    let m = fs::symlink_metadata(path).expect("ordinary fixture dir");
    assert!(m.is_dir() && !m.file_type().is_symlink() && (m.file_attributes() & 0x400) == 0);
}
fn ordinary_file(path: &Path) {
    let m = fs::symlink_metadata(path).expect("ordinary fixture file");
    assert!(m.is_file() && !m.file_type().is_symlink() && (m.file_attributes() & 0x400) == 0);
}
fn owned_root(phase: &str) -> PathBuf {
    assert_eq!(std::env::var("GITHUB_ACTIONS").unwrap(), "true");
    assert_eq!(std::env::var("RUNNER_OS").unwrap(), "Windows");
    assert_eq!(std::env::var("RUNNER_ARCH").unwrap(), "X64");
    assert_eq!(std::env::var("QA_RUNNER_ENVIRONMENT").unwrap(), "github-hosted");
    assert_eq!(std::env::var("GITHUB_REPOSITORY").unwrap(), "6oody/fadda");
    assert_eq!(std::env::var("GITHUB_REF").unwrap(), "refs/heads/dot/fadda-stage7-owned-quarantine-undo-fresh-20261225");
    assert_eq!(std::env::var("FADDA_QA_STATE_PHASE").unwrap(), phase);
    assert!(std::env::var_os("FADDA_DATA_DIR").is_none());
    let root = PathBuf::from(std::env::var_os("FADDA_QA_STATE_ROOT").expect("owned root env"));
    assert_eq!(root.parent(), Some(Path::new(r"G:\")));
    let leaf = root.file_name().and_then(|x| x.to_str()).unwrap();
    let suffix = leaf.strip_prefix("FaddaQuarantineQa-").expect("owned fixture name");
    assert_eq!(suffix.len(), 32);
    assert!(suffix.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
    ordinary_dir(&root);
    root
}
fn read_exact_file(path: &Path, max: u64) -> Vec<u8> {
    ordinary_file(path);
    let m = fs::metadata(path).unwrap();
    assert!(m.len() <= max);
    let bytes = fs::read(path).unwrap();
    assert_eq!(bytes.len() as u64, m.len());
    bytes
}
fn sha(b: &[u8]) -> String { fadda_core::sha256_hex(b) }



use fadda_core::{StorageRoot,storage::write_guard};
use fadda_exec::SafeExecutor;
use fadda_guard::HardGuard;
const ORIGINAL:&str="qa-disposable.bin";
const DATA:&[u8]=b"Fadda QA reversible file";
const CONTROL:&[u8]=b"Fadda QA untouched control";
const OCCUPIED:&str="qa-occupied.bin";
const OCCUPIED_BYTES:&[u8]=b"occupied-origin";
const COLLISION_PAYLOAD:&[u8]=b"Fadda QA collision payload";
type Fid=(u32,u32,u32);

fn names(xs:&[&str])->std::collections::BTreeSet<std::ffi::OsString>{
    xs.iter().map(|s|std::ffi::OsString::from(*s)).collect()
}
fn dir_names(path:&Path)->std::collections::BTreeSet<std::ffi::OsString>{
    ordinary_dir(path);
    fs::read_dir(path).unwrap().map(|e|e.unwrap().file_name()).collect()
}
fn absent(path:&Path){
    let e=fs::symlink_metadata(path).expect_err("exact owned name must be absent");
    assert_eq!(e.kind(),std::io::ErrorKind::NotFound);
}
fn guarded_dir(path:&Path)->write_guard::GuardedDir{
    ordinary_dir(path.parent().unwrap());absent(path);
    let d=write_guard::create_dir_exclusive(path).unwrap();
    assert_eq!(d.path(),path);ordinary_dir(path);d
}
fn write_guarded_file(dir:&write_guard::GuardedDir,name:&str,data:&[u8]){
    let path=dir.path().join(name);absent(&path);
    let mut f=dir.create_file_exclusive(name).unwrap();f.write_all(data).unwrap();drop(f);
    ordinary_file(&path);
    assert_eq!(write_guard::read_small_regular_file(&path,1024).unwrap(),data);
}
fn evidence(path:&Path,max:usize)->(Vec<u8>,Fid){
    ordinary_file(path);ordinary_dir(path.parent().unwrap());
    let bounded=write_guard::read_small_regular_file(path,max).unwrap(); // actual G-only one-link/no-reparse policy
    let meta=fs::symlink_metadata(path).unwrap();
    assert_eq!(meta.len(),bounded.len() as u64);
    let f=fs::File::open(path).unwrap();
    let id=write_guard::handle_file_id(&f).unwrap(); // actual handle volume/index receipt
    drop(f);
    assert_eq!(read_exact_file(path,max as u64),bounded);
    (bounded,id)
}
fn fid(id:Fid)->String{format!("{}:{}:{}",id.0,id.1,id.2)}
fn parse_fid(value:&str)->Fid{
    let x=value.split(':').map(|x|x.parse::<u32>().unwrap()).collect::<Vec<_>>();
    assert_eq!(x.len(),3);(x[0],x[1],x[2])
}
fn saved_audit(path:&Path,source:&Path)->(Vec<u8>,Fid){
    let a=evidence(path,4096);
    let s=std::str::from_utf8(&a.0).unwrap();
    let prefix="{\"ts\":";
    let escaped=source.to_str().unwrap().replace('\\',"\\\\");
    let suffix=format!(",\"event\":\"smart_quarantine\",\"target\":\"{escaped}\",\"verdict\":\"QUARANTINED\",\"detail\":\"user_confirmed_smart\"}}\n");
    let middle=s.strip_prefix(prefix).and_then(|x|x.strip_suffix(&suffix)).expect("exact only known synthetic audit row");
    assert!(middle.parse::<u64>().unwrap()>0);
    assert_eq!(s.lines().count(),1);
    a
}
fn verify_only_success_root(root:&Path,slot:&Path)->(Vec<u8>,Fid,Fid,Fid,Fid){
    let work=root.join("work_cache");
    let source=work.join(ORIGINAL);
    let control=root.join("control").join("qa-control.txt");
    let store=root.join("store-success");
    let qroot=store.join("quarantine");
    assert_eq!(dir_names(&work),names(&[ORIGINAL]));
    assert_eq!(dir_names(&root.join("control")),names(&["qa-control.txt"]));
    assert_eq!(dir_names(&store),names(&["audit.jsonl","quarantine"]));
    assert_eq!(slot.parent(),Some(qroot.as_path()));
    assert_eq!(dir_names(&qroot),names(&[slot.file_name().unwrap().to_str().unwrap()]));
    assert_eq!(dir_names(slot),names(&["origin.txt"]));
    let origin=evidence(&slot.join("origin.txt"),1024);
    assert_eq!(origin.0,source.to_str().unwrap().as_bytes());
    let restored=evidence(&source,24);assert_eq!(restored.0,DATA);
    let c=evidence(&control,26);assert_eq!(c.0,CONTROL);
    let audit=saved_audit(&store.join("audit.jsonl"),&source);
    assert!(!SafeExecutor::new(StorageRoot{root:store},512).has_quarantine_slots());
    (audit.0,restored.1,c.1,origin.1,audit.1)
}
#[test]
fn stage7_manual_one_file_quarantine_then_undo_exact_bytes_identity(){
    let root=owned_root("newer");
    assert!(dir_names(&root).is_empty());
    let work=guarded_dir(&root.join("work_cache"));
    let control_dir=guarded_dir(&root.join("control"));
    let store_path=root.join("store-success");
    let store=guarded_dir(&store_path);
    write_guarded_file(&work,ORIGINAL,DATA);
    write_guarded_file(&control_dir,"qa-control.txt",CONTROL);
    let source=work.path().join(ORIGINAL);
    let control=control_dir.path().join("qa-control.txt");
    drop(work);drop(control_dir);drop(store);
    let storage=StorageRoot{root:store_path.clone()};
    let qroot=storage.quarantine_dir();
    let auditpath=storage.audit_log_path();
    absent(&qroot);absent(&auditpath);
    let original=evidence(&source,24);assert_eq!(original.0,DATA);
    let untouched=evidence(&control,26);assert_eq!(untouched.0,CONTROL);
    assert_eq!(original.1.0,untouched.1.0);
    assert_ne!(original.1,untouched.1);
    assert_eq!(dir_names(&root.join("work_cache")),names(&[ORIGINAL]));
    assert_eq!(dir_names(&root.join("control")),names(&["qa-control.txt"]));
    assert!(dir_names(&store_path).is_empty());
    assert!(HardGuard::check(&source).is_allowed());
    let exec=SafeExecutor::new(storage,512);
    assert!(!exec.has_quarantine_slots());
    // Only permitted source removal: one exact generated ordinary known file in actual public manual quarantine path.
    let report=exec.quarantine_selected_paths(&[source.clone()],Path::new(r"G:\"));
    assert!(!report.dry_run && !report.bypassed_quarantine_low_disk);
    assert_eq!(report.deleted_items,1);assert_eq!(report.skipped_items,0);
    assert_eq!(report.estimated_bytes,24);assert!(report.skipped_reasons.is_empty());
    absent(&source);
    assert!(dir_names(&root.join("work_cache")).is_empty());
    let slot_names=dir_names(&qroot);
    assert_eq!(slot_names.len(),1);
    let slot_leaf=slot_names.iter().next().unwrap().to_str().unwrap().to_owned();
    let ticks=slot_leaf.strip_prefix("q_").unwrap();
    assert!(!ticks.is_empty()&&ticks.len()<=40&&ticks.bytes().all(|b|b.is_ascii_digit()));
    let slot=qroot.join(&slot_leaf);ordinary_dir(&slot);
    assert_eq!(dir_names(&slot),names(&["origin.txt",ORIGINAL]));
    let manifest=slot.join("origin.txt");let payload=slot.join(ORIGINAL);
    let origin=evidence(&manifest,1024);assert_eq!(origin.0,source.to_str().unwrap().as_bytes());
    let moved=evidence(&payload,24);assert_eq!(moved.0,DATA);
    assert_eq!(moved.1.0,original.1.0);assert_ne!(moved.1,original.1);
    assert_eq!(evidence(&control,26),untouched);
    let audit=saved_audit(&auditpath,&source);
    assert_eq!(dir_names(&store_path),names(&["audit.jsonl","quarantine"]));
    assert!(exec.has_quarantine_slots());
    // Full fresh exact pre-Undo inventory, absent original, no earlier/other slot or source, closed all handles.
    absent(&source);ordinary_dir(source.parent().unwrap());
    assert!(HardGuard::check_path_rules(&source).is_allowed());
    assert_eq!(dir_names(&qroot),names(&[slot_leaf.as_str()]));
    assert_eq!(dir_names(&slot),names(&["origin.txt",ORIGINAL]));
    assert_eq!(evidence(&manifest,1024),origin);
    assert_eq!(evidence(&payload,24),moved);
    assert_eq!(saved_audit(&auditpath,&source),audit);assert_eq!(evidence(&control,26),untouched);
    let restored_count=exec.restore_latest_quarantine().unwrap();
    assert_eq!(restored_count,1);
    absent(&payload);
    let after=verify_only_success_root(&root,&slot);
    assert_eq!(after.0,audit.0);assert_eq!(after.1,moved.1);
    assert_eq!(after.2,untouched.1);assert_eq!(after.3,origin.1);assert_eq!(after.4,audit.1);
    assert_eq!(evidence(&source,24).0,original.0);
    println!("FADDA_QUARANTINE_G_FREE_OBSERVATIONS={}:{}",report.volume_free_before.is_some(),report.volume_free_after.is_some());
    println!("FADDA_QUARANTINE_SLOT={slot_leaf}");
    println!("FADDA_QUARANTINE_SOURCE_ID={}",fid(original.1));
    println!("FADDA_QUARANTINE_PAYLOAD_ID={}",fid(moved.1));
    println!("FADDA_QUARANTINE_RESTORED_ID={}",fid(after.1));
    println!("FADDA_QUARANTINE_CONTROL_ID={}",fid(untouched.1));
    println!("FADDA_QUARANTINE_ORIGIN_ID={}",fid(origin.1));
    println!("FADDA_QUARANTINE_AUDIT_ID={}",fid(audit.1));
    println!("FADDA_QUARANTINE_SOURCE_SHA={}",sha(&original.0));
    println!("FADDA_QUARANTINE_CONTROL_SHA={}",sha(&untouched.0));
    println!("FADDA_QUARANTINE_ORIGIN_SHA={}",sha(&origin.0));
    println!("FADDA_QUARANTINE_AUDIT_SHA={}",sha(&audit.0));
    println!("FADDA_QUARANTINE_MANUAL=1;LOGICAL_BYTES=24;SOURCE_ABSENT_BEFORE_UNDO=1;UNDO=1;PAYLOAD_ID_RETAINED=1;CONTROL_AUDIT_UNCHANGED=1");
}
#[test]
fn stage7_undo_occupied_original_refuses_without_replacement(){
    let root=owned_root("newer");
    assert_eq!(dir_names(&root),names(&["work_cache","control","store-success"]));
    let leaf=std::env::var("FADDA_QA_SUCCESS_SLOT").unwrap();
    let ticks=leaf.strip_prefix("q_").unwrap();
    assert!(!ticks.is_empty()&&ticks.len()<=40&&ticks.bytes().all(|b|b.is_ascii_digit()));
    let success_slot=root.join("store-success").join("quarantine").join(&leaf);
    let success=verify_only_success_root(&root,&success_slot);
    assert_eq!(sha(&success.0),std::env::var("FADDA_QA_SUCCESS_AUDIT_SHA").unwrap());
    assert_eq!(success.1,parse_fid(&std::env::var("FADDA_QA_SUCCESS_RESTORED_ID").unwrap()));
    assert_eq!(success.2,parse_fid(&std::env::var("FADDA_QA_SUCCESS_CONTROL_ID").unwrap()));
    assert_eq!(success.3,parse_fid(&std::env::var("FADDA_QA_SUCCESS_ORIGIN_ID").unwrap()));
    assert_eq!(success.4,parse_fid(&std::env::var("FADDA_QA_SUCCESS_AUDIT_ID").unwrap()));
    // Separate canonical manually generated collision slot; no second manual quarantine/source deletion.
    let work=guarded_dir(&root.join("work_collision"));
    let store_path=root.join("store-collision");
    let store=guarded_dir(&store_path);
    let qroot=store_path.join("quarantine");
    let q=guarded_dir(&qroot);
    let slot_path=qroot.join("q_1");
    let slot=guarded_dir(&slot_path);
    let original=work.path().join(OCCUPIED);
    write_guarded_file(&work,OCCUPIED,OCCUPIED_BYTES);
    write_guarded_file(&slot,OCCUPIED,COLLISION_PAYLOAD);
    write_guarded_file(&slot,"origin.txt",original.to_str().unwrap().as_bytes());
    drop(work);drop(store);drop(q);drop(slot);
    let storage=StorageRoot{root:store_path.clone()};
    let payload=slot_path.join(OCCUPIED);let manifest=slot_path.join("origin.txt");
    absent(&storage.audit_log_path());
    let existing=evidence(&original,15);assert_eq!(existing.0,OCCUPIED_BYTES);
    let preserved=evidence(&payload,26);assert_eq!(preserved.0,COLLISION_PAYLOAD);
    let orig=evidence(&manifest,1024);assert_eq!(orig.0,original.to_str().unwrap().as_bytes());
    assert_ne!(existing.1,preserved.1);assert_eq!(existing.1.0,preserved.1.0);
    assert!(HardGuard::check(&original).is_allowed());
    assert_eq!(original.file_name(),payload.file_name());
    assert_eq!(dir_names(&store_path),names(&["quarantine"]));
    assert_eq!(dir_names(&qroot),names(&["q_1"]));
    assert_eq!(dir_names(&slot_path),names(&["origin.txt",OCCUPIED]));
    assert_eq!(dir_names(&root.join("work_collision")),names(&[OCCUPIED]));
    let exec=SafeExecutor::new(storage,512);assert!(exec.has_quarantine_slots());
    let err=exec.restore_latest_quarantine().expect_err("exact occupied original must refuse");
    assert_eq!(err.kind(),std::io::ErrorKind::AlreadyExists);
    assert!(err.to_string().starts_with("Cannot restore to original path; payload retained:"));
    assert_eq!(evidence(&original,15),existing);
    assert_eq!(evidence(&payload,26),preserved);
    assert_eq!(evidence(&manifest,1024),orig);
    assert!(exec.has_quarantine_slots());
    assert!(!store_path.join("audit.jsonl").exists());
    assert_eq!(dir_names(&store_path),names(&["quarantine"]));
    assert_eq!(dir_names(&qroot),names(&["q_1"]));
    assert_eq!(dir_names(&slot_path),names(&["origin.txt",OCCUPIED]));
    assert_eq!(dir_names(&root.join("work_collision")),names(&[OCCUPIED]));
    assert_eq!(verify_only_success_root(&root,&success_slot),success);
    println!("FADDA_COLLISION_EXISTING_SHA={}",sha(&existing.0));
    println!("FADDA_COLLISION_PAYLOAD_SHA={}",sha(&preserved.0));
    println!("FADDA_COLLISION_ORIGIN_SHA={}",sha(&orig.0));
    println!("FADDA_COLLISION_EXISTING_ID={}",fid(existing.1));
    println!("FADDA_COLLISION_PAYLOAD_ID={}",fid(preserved.1));
    println!("FADDA_COLLISION_ORIGIN_ID={}",fid(orig.1));
    println!("FADDA_QUARANTINE_OCCUPIED=ALREADY_EXISTS;EXISTING_UNCHANGED=1;PAYLOAD_RETAINED=1;SUCCESS_UNCHANGED=1;SECOND_MOVE=0");
}
