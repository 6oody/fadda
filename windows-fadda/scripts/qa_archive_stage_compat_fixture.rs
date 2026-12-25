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
    assert_eq!(std::env::var("GITHUB_REF").unwrap(), "refs/heads/dot/fadda-stage7-owned-archive-restore-20261225");
    assert_eq!(std::env::var("FADDA_QA_STATE_PHASE").unwrap(), phase);
    assert!(std::env::var_os("FADDA_DATA_DIR").is_none());
    let root = PathBuf::from(std::env::var_os("FADDA_QA_STATE_ROOT").expect("owned root env"));
    assert_eq!(root.parent(), Some(Path::new(r"G:\")));
    let leaf = root.file_name().and_then(|x| x.to_str()).unwrap();
    let suffix = leaf.strip_prefix("FaddaArchiveCompatQa-").expect("owned fixture name");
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


use fadda_mover::{create_backup_archive,inspect_backup_archive,restore_backup_archive,restore_backup_archive_with_write_prefix,ArchiveRestoreError,ArchiveRestoreWritePrefix};
const TAG:&str="Selected";
const LABEL:&str="نسخة اختبار";
const NAME:&str="ملف.txt";
const EMPTY:&str="empty.bin";
const DATA:&[u8]=b"Fadda QA bytes!";
const SENTINEL:&[u8]=b"occupied";

fn take<'a>(data:&'a [u8],cursor:&mut usize,n:usize)->&'a [u8]{
    let end=cursor.checked_add(n).unwrap();
    assert!(end<=data.len());
    let out=&data[*cursor..end];*cursor=end;out
}
fn le32(data:&[u8],c:&mut usize)->u32{u32::from_le_bytes(take(data,c,4).try_into().unwrap())}
fn le64(data:&[u8],c:&mut usize)->u64{u64::from_le_bytes(take(data,c,8).try_into().unwrap())}
fn dir_names(path:&Path)->std::collections::BTreeSet<std::ffi::OsString>{
    ordinary_dir(path);
    fs::read_dir(path).unwrap().map(|e|e.unwrap().file_name()).collect()
}
fn names(expected:&[&str])->std::collections::BTreeSet<std::ffi::OsString>{
    expected.iter().map(|s|std::ffi::OsString::from(*s)).collect()
}
fn assert_source(root:&Path){
    let source=root.join("source");ordinary_dir(&source);
    assert_eq!(dir_names(&source),names(&[NAME,EMPTY]));
    assert_eq!(read_exact_file(&source.join(NAME),15),DATA);
    assert!(read_exact_file(&source.join(EMPTY),0).is_empty());
}
fn assert_archive(root:&Path)->(PathBuf,Vec<u8>,Vec<String>){
    assert_source(root);
    let backups=root.join(r"store\backups");ordinary_dir(&backups);
    assert_eq!(dir_names(&backups),names(&["legacy.faddabak"]));
    let archive=backups.join("legacy.faddabak");
    assert!(!archive.with_extension("faddabak.tmp").exists());
    let bytes=read_exact_file(&archive,65536);
    let created=std::env::var("FADDA_QA_ARCHIVE_CREATED").unwrap().parse::<u64>().unwrap();
    let len=std::env::var("FADDA_QA_ARCHIVE_BYTES").unwrap().parse::<u64>().unwrap();
    assert_eq!(bytes.len() as u64,len);
    assert_eq!(sha(&bytes),std::env::var("FADDA_QA_ARCHIVE_SHA").unwrap());
    let header=inspect_backup_archive(&archive).unwrap();
    assert_eq!(header.archive_path,archive);
    assert_eq!(header.label,LABEL);
    assert_eq!((header.created_unix,header.entry_count,header.archive_bytes),(created,2,len));
    // Independent bounded pre-admission check for only these two generated known members; never arbitrary archive paths.
    let mut c=0;
    assert_eq!(take(&bytes,&mut c,8),b"FADDBAK1");
    assert_eq!(le32(&bytes,&mut c),1);assert_eq!(le64(&bytes,&mut c),created);
    let label_len=le32(&bytes,&mut c) as usize;assert!(label_len<=4096);
    assert_eq!(std::str::from_utf8(take(&bytes,&mut c,label_len)).unwrap(),LABEL);
    assert_eq!(le64(&bytes,&mut c),2);
    let body=format!("{TAG}/{NAME}");let empty=format!("{TAG}/{EMPTY}");
    let mut order:Vec<String>=Vec::new();
    for _ in 0..2{
        let path_len=le32(&bytes,&mut c) as usize;assert!((1..=4096).contains(&path_len));
        let path=std::str::from_utf8(take(&bytes,&mut c,path_len)).unwrap();
        assert!(!order.iter().any(|p|p==path));
        let expect=if path==body{DATA}else if path==empty{b""}else{panic!("unapproved fixture member")};
        let payload_len=le64(&bytes,&mut c);assert_eq!(payload_len,expect.len() as u64);
        let digest=std::str::from_utf8(take(&bytes,&mut c,64)).unwrap();
        assert!(digest.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)));
        let payload=take(&bytes,&mut c,payload_len as usize);
        assert_eq!(payload,expect);assert_eq!(digest,sha(payload));
        order.push(path.to_owned());
    }
    assert_eq!(order.len(),2);assert_eq!(c,bytes.len());
    (archive,bytes,order)
}
fn assert_fresh_outputs(dest:&Path){
    ordinary_dir(dest);
    assert_eq!(dir_names(dest),names(&[TAG]));
    let selected=dest.join(TAG);ordinary_dir(&selected);
    assert_eq!(dir_names(&selected),names(&[NAME,EMPTY]));
    let actual=read_exact_file(&selected.join(NAME),15);
    assert_eq!(actual,DATA);assert_eq!(sha(&actual),sha(DATA));
    let empty=read_exact_file(&selected.join(EMPTY),0);
    assert!(empty.is_empty());assert_eq!(sha(&empty),sha(b""));
}
#[test]
fn older_archive_creates_exact_two_file_restore_fixture(){
    let root=owned_root("older");let source=root.join("source");
    let backups=root.join(r"store\backups");
    assert!(!source.exists()&&!backups.exists());
    assert!(!root.join("restore-fresh").exists()&&!root.join("restore-collision").exists());
    fs::create_dir(&source).unwrap();fs::create_dir(&backups).unwrap();
    ordinary_dir(&source);ordinary_dir(&backups);
    write_fresh(&source.join(NAME),DATA);write_fresh(&source.join(EMPTY),b"");
    let archive=backups.join("legacy.faddabak");
    assert!(!archive.exists()&&!archive.with_extension("faddabak.tmp").exists());
    let out=create_backup_archive(&[(TAG.into(),source.clone())],&archive,LABEL).unwrap();
    assert_eq!(out.archive_path,archive);assert_eq!((out.files_processed,out.total_bytes),(2,15));
    assert_source(&root);assert!(!archive.with_extension("faddabak.tmp").exists());
    assert_eq!(dir_names(&backups),names(&["legacy.faddabak"]));
    let bytes=read_exact_file(&archive,65536);
    let header=inspect_backup_archive(&archive).unwrap();
    assert_eq!(header.archive_path,archive);assert_eq!(header.label,LABEL);
    assert_eq!((header.entry_count,header.archive_bytes),(2,bytes.len() as u64));
    println!("FADDA_ARCHIVE_OLDER_META={}:{}:{}",header.created_unix,header.archive_bytes,sha(&bytes));
    println!("FADDA_ARCHIVE_OLDER_CREATE=2;LOGICAL_BYTES=15;SOURCE_UNCHANGED=1");
}
#[test]
fn newer_archive_actual_restore_two_members_and_read_back(){
    let root=owned_root("newer");
    let (archive,before,order)=assert_archive(&root);assert_eq!(order.len(),2);
    let dest=root.join("restore-fresh");let collision=root.join("restore-collision");
    assert!(!dest.exists()&&!collision.exists());
    assert_eq!(dest.parent(),Some(root.as_path()));
    // Exactly one public product restore call on this absent owned destination.
    let out=restore_backup_archive(&archive,&dest).unwrap();
    assert_eq!(out.archive_path,dest);assert_eq!((out.files_processed,out.total_bytes),(2,15));
    assert_fresh_outputs(&dest);
    assert_eq!(assert_archive(&root).1,before);
    assert!(!collision.exists());
    println!("FADDA_ARCHIVE_NEW_RESTORE=2;LOGICAL_BYTES=15;INDEPENDENT_OUTPUT_READBACK=2;ORIGINALS_UNCHANGED=1");
}
#[test]
fn newer_archive_first_member_occupied_refuses_without_replacement(){
    let root=owned_root("newer");
    let (archive,before,order)=assert_archive(&root);
    let success=root.join("restore-fresh");
    assert_fresh_outputs(&success);
    let collision=root.join("restore-collision");
    assert!(!collision.exists());assert_eq!(collision.parent(),Some(root.as_path()));
    assert_eq!(order.len(),2);
    let body=format!("{TAG}/{NAME}");let empty=format!("{TAG}/{EMPTY}");
    // The only candidate occupied leaf is the exact first independently checked fixture member.
    let(first,later)=if order[0]==body && order[1]==empty{(NAME,EMPTY)}
        else if order[0]==empty && order[1]==body{(EMPTY,NAME)}
        else{panic!("unexpected generated fixture order")};
    fs::create_dir(&collision).unwrap();
    let selected=collision.join(TAG);fs::create_dir(&selected).unwrap();
    ordinary_dir(&collision);ordinary_dir(&selected);
    let occupied=selected.join(first);let untouched=selected.join(later);
    assert!(!occupied.exists()&&!untouched.exists());
    write_fresh(&occupied,SENTINEL);
    assert_eq!(dir_names(&collision),names(&[TAG]));assert_eq!(dir_names(&selected),names(&[first]));
    let sentinel_before=read_exact_file(&occupied,8);
    assert_eq!(sentinel_before,SENTINEL);
    // Existing exact first target means no earlier output, and all parents already exist.
    let failure=restore_backup_archive_with_write_prefix(&archive,&collision).expect_err("occupied first member must refuse");
    let(error,prefix,stop)=failure.into_native_parts();
    assert!(matches!(error,ArchiveRestoreError::DestinationOccupied(_)));
    assert_eq!(prefix,Some(ArchiveRestoreWritePrefix{files_written:0,logical_bytes:0}));
    assert!(stop.is_none());
    assert_eq!(read_exact_file(&occupied,8),sentinel_before);
    assert!(!untouched.exists());assert_eq!(dir_names(&collision),names(&[TAG]));
    assert_eq!(dir_names(&selected),names(&[first]));
    assert_fresh_outputs(&success);assert_eq!(assert_archive(&root).1,before);
    println!("FADDA_ARCHIVE_COLLISION_FIRST={TAG}/{first}");
    println!("FADDA_ARCHIVE_COLLISION=DESTINATION_OCCUPIED;PREFIX_FILES=0;PREFIX_BYTES=0;SENTINEL_UNCHANGED=1;LATER_ABSENT=1");
}
