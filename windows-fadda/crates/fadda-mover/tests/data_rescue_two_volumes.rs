//! Tests direct Data Rescue only on two nonce-bound synthetic hosted volumes.
#![cfg(windows)]

use fadda_mover::{rescue_offline_entry, scan_offline_windows_drive};
use std::fs;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

const DEV_REF: &str = "refs/heads/dot/fadda-quality-overhaul";
const REPARSE_POINT: u32 = 0x400;
const USER: &str = "RescueFixture";
const DOCUMENT: &str = "مستند.txt";
const SELECTED: &[u8] = b"fadda-data-rescue\r\n";
const EXCLUDED: &[u8] = b"unselected-download\r\n";

fn verify_fixture_owner(letter: char, nonce: &str) {
    let marker = PathBuf::from(format!(r"{letter}:\fadda-owner.txt"));
    let metadata = fs::symlink_metadata(&marker).expect("hosted fixture volume marker missing");
    assert!(metadata.is_file() && metadata.file_attributes() & REPARSE_POINT == 0);
    assert_eq!(
        fs::read_to_string(marker).expect("read fixture volume marker"),
        nonce,
        "hosted fixture ownership changed"
    );
}

fn absent(path: &Path) {
    assert!(matches!(
        fs::symlink_metadata(path),
        Err(err) if err.kind() == io::ErrorKind::NotFound
    ));
}

fn expected_children(root: &Path, expected: &[&str]) {
    let mut names = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, expected);
}

#[test]
#[ignore = "requires the pre-authorized synthetic X: and G: hosted Windows fixtures"]
fn data_rescue_copies_only_selected_documents_between_owned_volumes() {
    assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    assert_eq!(
        std::env::var("RUNNER_ENVIRONMENT").as_deref(),
        Ok("github-hosted")
    );
    assert_eq!(std::env::var("RUNNER_OS").as_deref(), Ok("Windows"));
    assert_eq!(std::env::var("RUNNER_ARCH").as_deref(), Ok("X64"));
    assert_eq!(std::env::var("GITHUB_REF").as_deref(), Ok(DEV_REF));
    let nonce = std::env::var("FADDA_CI_DATA_RESCUE_NONCE")
        .expect("hosted Data Rescue fixture nonce required");
    assert!(
        nonce.len() == 32
            && nonce
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "invalid hosted Data Rescue fixture nonce"
    );
    // PowerShell checks the exact owned VHD image IDs and nonce for both mounts
    // before and after invoking this test. Neither root is caller supplied.
    verify_fixture_owner('X', &nonce);
    verify_fixture_owner('G', &nonce);
    let source = PathBuf::from(format!(r"X:\FaddaDataRescueCi-{nonce}"));
    let destination = PathBuf::from(format!(r"G:\FaddaDataRescueCi-{nonce}"));
    absent(&source);
    absent(&destination);
    fs::create_dir(&source).expect("exclusively own the synthetic source child");
    let profile = source.join("Users").join(USER);
    let documents = profile.join("Documents");
    let downloads = profile.join("Downloads");
    fs::create_dir_all(&documents).unwrap();
    fs::create_dir(&downloads).unwrap();
    let source_file = documents.join(DOCUMENT);
    let excluded_file = downloads.join("keep.bin");
    fs::write(&source_file, SELECTED).unwrap();
    fs::write(&excluded_file, EXCLUDED).unwrap();

    let found = scan_offline_windows_drive("X", &source);
    assert_eq!(
        found.len(),
        2,
        "only the two fixture folders should be observed"
    );
    let picked = found
        .iter()
        .find(|entry| entry.source_path == documents)
        .expect("Documents row");
    assert_eq!(picked.drive_letter, "X");
    assert_eq!(picked.username, USER);
    assert_eq!(
        (picked.file_count, picked.size_bytes),
        (1, SELECTED.len() as u64)
    );
    assert!(found
        .iter()
        .any(|entry| entry.source_path == downloads && entry.file_count == 1));

    let result = rescue_offline_entry(picked, &destination).expect("cross-volume public rescue");
    let target = destination.join(USER).join("Documents");
    assert_eq!(result.dest_path, target);
    assert_eq!(
        (result.copied_files, result.copied_bytes),
        (1, SELECTED.len() as u64)
    );

    let error = rescue_offline_entry(picked, &destination)
        .expect_err("existing rescue must not be replaced");
    assert!(error.contains("موجود بالفعل"));
    expected_children(&source, &["Users"]);
    expected_children(&source.join("Users"), &[USER]);
    expected_children(&profile, &["Documents", "Downloads"]);
    expected_children(&documents, &[DOCUMENT]);
    expected_children(&downloads, &["keep.bin"]);
    expected_children(&destination, &[USER]);
    expected_children(&destination.join(USER), &["Documents"]);
    expected_children(&target, &[DOCUMENT]);
    assert_eq!(fs::read(target.join(DOCUMENT)).unwrap(), SELECTED);
    assert_eq!(fs::read(source_file).unwrap(), SELECTED);
    assert_eq!(fs::read(excluded_file).unwrap(), EXCLUDED);
    verify_fixture_owner('X', &nonce);
    verify_fixture_owner('G', &nonce);
    // The containing disposable VHDs are dismounted by their exact image
    // paths by the harness, not recursively removed here via drive letters.
}
