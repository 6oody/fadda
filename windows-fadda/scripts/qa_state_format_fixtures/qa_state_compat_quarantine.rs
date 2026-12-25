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
    assert_eq!(std::env::var("GITHUB_REF").unwrap(), "refs/heads/dot/fadda-stage6-owned-state-format-20261225");
    assert_eq!(std::env::var("FADDA_QA_STATE_PHASE").unwrap(), phase);
    assert!(std::env::var_os("FADDA_DATA_DIR").is_none());
    let root = PathBuf::from(std::env::var_os("FADDA_QA_STATE_ROOT").expect("owned root env"));
    assert_eq!(root.parent(), Some(Path::new(r"G:\")));
    let leaf = root.file_name().and_then(|x| x.to_str()).unwrap();
    let suffix = leaf.strip_prefix("FaddaStateCompatQa-").expect("owned fixture name");
    assert_eq!(suffix.len(), 32);
    assert!(suffix.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
    ordinary_dir(&root);
    ordinary_dir(&root.join("store"));
    root
}
fn write_fresh(path: &Path, bytes: &[u8]) {
    ordinary_dir(path.parent().expect("fixture parent"));
    assert!(!path.exists());
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(path).unwrap();
    f.write_all(bytes).unwrap();
    drop(f);
    ordinary_file(path);
    assert_eq!(fs::read(path).unwrap().as_slice(), bytes);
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

use fadda_exec::SafeExecutor;
const PAYLOAD_NAME:&str="qa-cache.bin";
const PAYLOAD:&[u8]=b"Fadda QA quarantine bytes";
fn fixture_paths(root:&Path)->(fadda_core::StorageRoot,PathBuf,PathBuf,PathBuf){
    let storage=fadda_core::StorageRoot{root:root.join("store")};
    let q=storage.quarantine_dir();assert_eq!(q,root.join(r"store\quarantine"));
    let slot=q.join("q_1");let origin=root.join("origin").join(PAYLOAD_NAME);
    assert_eq!(origin.file_name().unwrap(),slot.join(PAYLOAD_NAME).file_name().unwrap());
    (storage,q,slot,origin)
}
fn check_layout(storage:&fadda_core::StorageRoot,slot:&Path,origin:&Path)->(Vec<u8>,Vec<u8>){
    ordinary_dir(slot);
    ordinary_dir(origin.parent().unwrap());
    assert!(!origin.exists() && !storage.audit_log_path().exists());
    let manifest=read_exact_file(&slot.join("origin.txt"),2048);
    assert_eq!(manifest.as_slice(),origin.to_str().unwrap().as_bytes());
    assert_eq!(std::str::from_utf8(&manifest).unwrap(),origin.to_str().unwrap());
    let payload=read_exact_file(&slot.join(PAYLOAD_NAME),1024);
    assert_eq!(payload.as_slice(),PAYLOAD);
    let rows=fs::read_dir(slot).unwrap().map(|e|e.unwrap().file_name()).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(rows,std::collections::BTreeSet::from([std::ffi::OsString::from("origin.txt"),std::ffi::OsString::from(PAYLOAD_NAME)]));
    (manifest,payload)
}
#[test]
fn older_quarantine_canonical_manual_slot_read_visibility() {
    let root=owned_root("older");
    let(storage,q,slot,origin)=fixture_paths(&root);
    assert!(!q.exists() && !root.join("origin").exists());
    assert!(!storage.audit_log_path().exists());
    // Manual valid legacy format shape, explicitly not the destructive quarantine_move writer.
    fs::create_dir(&q).unwrap();fs::create_dir(&slot).unwrap();fs::create_dir(root.join("origin")).unwrap();
    ordinary_dir(&q);ordinary_dir(&slot);ordinary_dir(origin.parent().unwrap());assert!(!origin.exists());
    write_fresh(&slot.join("origin.txt"),origin.to_str().unwrap().as_bytes());
    write_fresh(&slot.join(PAYLOAD_NAME),PAYLOAD);
    let before=check_layout(&storage,&slot,&origin);
    assert!(SafeExecutor::new(storage.clone(),512).has_quarantine_slots());
    assert_eq!(check_layout(&storage,&slot,&origin),before);
    println!("FADDA_STATE_OLD_QUARANTINE_ORIGIN_SHA={}",sha(&before.0));
    println!("FADDA_STATE_OLD_QUARANTINE_PAYLOAD_SHA={}",sha(&before.1));
    println!("FADDA_STATE_OLD_QUARANTINE_VISIBLE=1;MANUAL_SLOT=1;MOVE=0");
}
#[test]
fn newer_quarantine_reads_older_manual_slot_without_writes() {
    let root=owned_root("newer");
    let(storage,_q,slot,origin)=fixture_paths(&root);
    let before=check_layout(&storage,&slot,&origin);
    assert_eq!(sha(&before.0),std::env::var("FADDA_QA_QUARANTINE_ORIGIN_SHA").unwrap());
    assert_eq!(sha(&before.1),std::env::var("FADDA_QA_QUARANTINE_PAYLOAD_SHA").unwrap());
    assert!(SafeExecutor::new(storage.clone(),512).has_quarantine_slots());
    assert_eq!(check_layout(&storage,&slot,&origin),before);
    println!("FADDA_STATE_NEW_QUARANTINE_VISIBLE=1;UNCHANGED=1;UNDO=0;PURGE=0");
}
