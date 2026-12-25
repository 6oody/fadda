#![cfg(windows)]
// Owned disposable hosted QA only: one actual expected preflight refusal.
// The harness creates exactly the two benign fixture files before this test.
use fadda_core::{sha256_hex, storage::write_guard::handle_file_id};
use fadda_mover::create_backup_archive;
use std::env;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

const ROOT_PREFIX: &str = r"G:\FaddaArchiveMissingSourceQa-";
const SOURCE: &[u8] = b"FADDA-QA-SOURCE-ONLY\n";
const CONTROL: &[u8] = b"QA-KEEP-1234567";

fn require_owned_root() -> PathBuf {
    assert_eq!(env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    assert_eq!(env::var("RUNNER_OS").as_deref(), Ok("Windows"));
    assert_eq!(env::var("RUNNER_ARCH").as_deref(), Ok("X64"));
    assert_eq!(env::var("QA_RUNNER_ENVIRONMENT").as_deref(), Ok("github-hosted"));
    assert_eq!(env::var("GITHUB_REPOSITORY").as_deref(), Ok("6oody/fadda"));
    assert_eq!(
        env::var("GITHUB_REF").as_deref(),
        Ok("refs/heads/dot/fadda-stage13-archive-missing-selected-source-20261226")
    );
    assert_eq!(env::var("GITHUB_RUN_ATTEMPT").as_deref(), Ok("1"));
    assert_eq!(env::var("FADDA_QA_ARCHIVE_PHASE").as_deref(), Ok("missing-selected"));
    assert!(env::var_os("FADDA_DATA_DIR").is_none());
    let root = env::var("FADDA_QA_ARCHIVE_ROOT").expect("exact owned root");
    let id = root.strip_prefix(ROOT_PREFIX).expect("owned G scope");
    assert_eq!(id.len(), 32);
    assert!(id.bytes().all(|x| x.is_ascii_digit() || (b'a'..=b'f').contains(&x)));
    let root = PathBuf::from(root);
    assert_plain_dir(&root);
    root
}
fn assert_plain_dir(path: &Path) {
    for dir in path.ancestors() {
        let meta = fs::symlink_metadata(dir).expect("owned ordinary directory");
        assert!(meta.is_dir());
        assert_eq!(meta.file_attributes() & 0x400, 0);
    }
}
fn assert_names(dir: &Path, expected: &[&str]) {
    assert_plain_dir(dir);
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).expect("owned bounded directory listing") {
        let name = entry.expect("owned directory entry").file_name();
        names.push(name.into_string().expect("exact fixture filename"));
        assert!(names.len() <= expected.len(), "unexpected extra fixture entry");
    }
    names.sort();
    let mut want: Vec<String> = expected.iter().map(|s| (*s).to_owned()).collect();
    want.sort();
    assert_eq!(names, want);
}
fn assert_absent(path: &Path) {
    assert_eq!(
        fs::symlink_metadata(path).expect_err("expected exact absent fixture path").kind(),
        io::ErrorKind::NotFound
    );
}
fn read_known(path: &Path, expected: &[u8]) -> ((u32, u32, u32), String) {
    assert_plain_dir(path.parent().expect("owned parent"));
    let lexical = fs::symlink_metadata(path).expect("owned regular file");
    assert!(lexical.is_file());
    assert_eq!(lexical.file_attributes() & 0x400, 0);
    assert_eq!(lexical.len(), expected.len() as u64);
    let file = File::open(path).expect("read exact generated file only");
    let meta = file.metadata().expect("ordinary opened file");
    assert!(meta.is_file());
    assert_eq!(meta.file_attributes() & 0x400, 0);
    assert_eq!(meta.len(), expected.len() as u64);
    let id = handle_file_id(&file).expect("exact generated file identity");
    let mut bytes = Vec::new();
    file.take((expected.len() + 1) as u64)
        .read_to_end(&mut bytes)
        .expect("bounded fixture read");
    assert_eq!(bytes, expected);
    (id, sha256_hex(&bytes))
}
fn check_manifest(root: &Path) {
    assert_names(root, &["source", "control.bin"]);
    assert_names(&root.join("source"), &["available"]);
    assert_names(&root.join("source").join("available"), &["plain.bin"]);
    assert_absent(&root.join("source").join("missing-selected"));
    assert_absent(&root.join("output"));
    assert_absent(&root.join("output").join("backups"));
    assert_absent(&root.join("output").join("backups").join("refused.faddabak"));
    assert_absent(&root.join("output").join("backups").join("refused.faddabak.tmp"));
}
fn id_text(id: (u32, u32, u32)) -> String {
    format!("{}:{}:{}", id.0, id.1, id.2)
}

#[test]
fn stage13_archive_missing_selected_source_refuses_before_stage() {
    let root = require_owned_root();
    assert_eq!(SOURCE.len(), 21);
    assert_eq!(CONTROL.len(), 15);
    check_manifest(&root);
    let available = root.join("source").join("available");
    let absent = root.join("source").join("missing-selected");
    let plain = available.join("plain.bin");
    let control = root.join("control.bin");
    let output = root.join("output").join("backups").join("refused.faddabak");
    let source_before = read_known(&plain, SOURCE);
    let control_before = read_known(&control, CONTROL);
    assert_eq!(source_before.0.0, control_before.0.0);
    assert_ne!(source_before.0, control_before.0);

    // Only this one approved public operation is attempted. There is no
    // fallback, retry, restore, positive writer control, or manual cleanup.
    let err = create_backup_archive(
        &[("documents".into(), available), ("pictures".into(), absent)],
        &output,
        "synthetic source refusal QA",
    )
    .expect_err("missing selected source must refuse before stage");
    assert_eq!(
        err,
        "حصر ملفات الصور (المصدر رقم 2) ما اكتملش.\nتعذّرت قراءة بيانات ملف أو مجلد: المسار مش موجود وقت الحصر.\nإنشاء النسخة ما بدأش."
    );
    check_manifest(&root);
    assert_eq!(read_known(&plain, SOURCE), source_before);
    assert_eq!(read_known(&control, CONTROL), control_before);
    println!("FADDA_ARCHIVE_PREFLIGHT_REFUSAL=metadata-not-found-source-2-no-start");
    println!("FADDA_ARCHIVE_SOURCE_ID={}", id_text(source_before.0));
    println!("FADDA_ARCHIVE_CONTROL_ID={}", id_text(control_before.0));
    println!("FADDA_ARCHIVE_SOURCE_SHA={}", source_before.1);
    println!("FADDA_ARCHIVE_CONTROL_SHA={}", control_before.1);
    println!("FADDA_ARCHIVE_MANIFEST_UNCHANGED=source-and-control-only");
}
