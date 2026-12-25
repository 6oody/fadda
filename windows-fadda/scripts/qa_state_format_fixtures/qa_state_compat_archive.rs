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

use fadda_mover::{create_backup_archive, inspect_backup_archive, list_backups};
const TAG: &str="Selected";
const LABEL: &str="نسخة اختبار";
const NAME: &str="ملف.txt";
const DATA: &[u8]=b"Fadda QA bytes!";
const EMPTY: &str="empty.bin";
fn take<'a>(data:&'a [u8],cursor:&mut usize,n:usize)->&'a [u8] {
    let end=cursor.checked_add(n).unwrap();
    assert!(end<=data.len());
    let out=&data[*cursor..end]; *cursor=end; out
}
fn le32(data:&[u8],c:&mut usize)->u32 { u32::from_le_bytes(take(data,c,4).try_into().unwrap()) }
fn le64(data:&[u8],c:&mut usize)->u64 { u64::from_le_bytes(take(data,c,8).try_into().unwrap()) }
fn assert_src(root:&Path){
    let source=root.join("source");
    ordinary_dir(&source);
    assert_eq!(read_exact_file(&source.join(NAME),15),DATA);
    assert!(read_exact_file(&source.join(EMPTY),0).is_empty());
}

#[test]
fn older_archive_creates_exact_two_file_v1() {
    let root=owned_root("older");let source=root.join("source");
    let backups=root.join(r"store\backups");
    assert!(!source.exists() && !backups.exists());
    fs::create_dir(&source).unwrap(); fs::create_dir(&backups).unwrap();
    ordinary_dir(&source);ordinary_dir(&backups);
    write_fresh(&source.join(NAME),DATA);write_fresh(&source.join(EMPTY),b"");
    let archive=backups.join("legacy.faddabak");
    assert!(!archive.exists() && !archive.with_extension("faddabak.tmp").exists());
    let out=create_backup_archive(&[(TAG.into(),source.clone())],&archive,LABEL).unwrap();
    assert_eq!(out.archive_path,archive);assert_eq!((out.files_processed,out.total_bytes),(2,15));
    assert_src(&root);
    assert!(!archive.with_extension("faddabak.tmp").exists());
    let bytes=read_exact_file(&archive,65536);
    let header=inspect_backup_archive(&archive).unwrap();
    assert_eq!(header.archive_path,archive);assert_eq!(header.label,LABEL);
    assert_eq!(header.entry_count,2);assert_eq!(header.archive_bytes,bytes.len() as u64);
    println!("FADDA_STATE_OLD_ARCHIVE_META={}:{}:{}",header.created_unix,header.archive_bytes,sha(&bytes));
    println!("FADDA_STATE_OLD_ARCHIVE_CREATED_FILES=2;LOGICAL_BYTES=15");
}
#[test]
fn newer_archive_reads_older_header_list_and_bounded_members() {
    let root=owned_root("newer");
    let storage=fadda_core::StorageRoot{root:root.join("store")};
    let backups=fadda_mover::backups_dir(&storage);assert_eq!(backups,root.join(r"store\backups"));
    ordinary_dir(&backups);
    let archive=backups.join("legacy.faddabak");
    let bytes=read_exact_file(&archive,65536);
    let created=std::env::var("FADDA_QA_ARCHIVE_CREATED").unwrap().parse::<u64>().unwrap();
    let len=std::env::var("FADDA_QA_ARCHIVE_BYTES").unwrap().parse::<u64>().unwrap();
    assert_eq!(bytes.len() as u64,len);assert_eq!(sha(&bytes),std::env::var("FADDA_QA_ARCHIVE_SHA").unwrap());
    let header=inspect_backup_archive(&archive).unwrap();let listed=list_backups(&storage);
    assert_eq!(listed.len(),1);
    for h in [&header,&listed[0]]{
        assert_eq!(h.archive_path,archive);assert_eq!(h.label,LABEL);assert_eq!((h.created_unix,h.entry_count,h.archive_bytes),(created,2,len));
    }
    // Independent bounded test-only v1 member check. This is not the product restore loop.
    let mut c=0;
    assert_eq!(take(&bytes,&mut c,8),b"FADDBAK1");
    assert_eq!(le32(&bytes,&mut c),1);assert_eq!(le64(&bytes,&mut c),created);
    let label_len=le32(&bytes,&mut c) as usize;assert!(label_len<=4096);
    assert_eq!(std::str::from_utf8(take(&bytes,&mut c,label_len)).unwrap(),LABEL);
    assert_eq!(le64(&bytes,&mut c),2);
    let ordinary=format!("{TAG}/{NAME}");let empty=format!("{TAG}/{EMPTY}");
    let mut seen=std::collections::BTreeSet::new();
    for _ in 0..2 {
        let path_len=le32(&bytes,&mut c) as usize;assert!((1..=4096).contains(&path_len));
        let path=std::str::from_utf8(take(&bytes,&mut c,path_len)).unwrap();
        assert!(seen.insert(path.to_owned()));
        let expect=if path==ordinary{DATA}else if path==empty{b""}else{panic!("unexpected fixture member")};
        let payload_len=le64(&bytes,&mut c);assert_eq!(payload_len,expect.len() as u64);
        let digest=std::str::from_utf8(take(&bytes,&mut c,64)).unwrap();
        assert!(digest.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)));
        let payload=take(&bytes,&mut c,payload_len as usize);
        assert_eq!(payload,expect);assert_eq!(digest,sha(payload));
    }
    assert_eq!(seen.len(),2);assert_eq!(c,bytes.len());
    assert_src(&root);assert_eq!(read_exact_file(&archive,65536),bytes);
    assert!(!archive.with_extension("faddabak.tmp").exists());
    println!("FADDA_STATE_NEW_ARCHIVE_HEADER_LIST=1;INDEPENDENT_MEMBERS=2;EOF=1;UNCHANGED=1;RESTORE=0");
}
