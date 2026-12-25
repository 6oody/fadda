// QA-only synthetic exact state format compatibility. Never included in production crate source.
#![cfg(windows)]
use std::path::{Path, PathBuf};
use std::os::windows::fs::MetadataExt;
use std::fs;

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
fn read_exact_file(path: &Path, max: u64) -> Vec<u8> {
    ordinary_file(path);
    let m = fs::metadata(path).unwrap();
    assert!(m.len() <= max);
    let bytes = fs::read(path).unwrap();
    assert_eq!(bytes.len() as u64, m.len());
    bytes
}
fn sha(b: &[u8]) -> String { fadda_core::sha256_hex(b) }

use fadda_core::FaddaSettings;

fn cases() -> [(&'static str, FaddaSettings); 4] {
    [
        ("DEFAULT", FaddaSettings::default()),
        ("MINIMUM", FaddaSettings { refpack_enabled:false, live_query_opt_in:true, shadow_mode:true, quarantine_days:1, language_ar:false, critical_free_mb:64, dark_mode:true }),
        ("MAXIMUM", FaddaSettings { refpack_enabled:true, live_query_opt_in:false, shadow_mode:true, quarantine_days:365, language_ar:false, critical_free_mb:65536, dark_mode:true }),
        ("MIXED", FaddaSettings { refpack_enabled:false, live_query_opt_in:false, shadow_mode:true, quarantine_days:17, language_ar:true, critical_free_mb:768, dark_mode:true })
    ]
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(s: &str) -> Vec<u8> {
    assert!(!s.is_empty() && s.len() <= 4096 && s.len()%2==0);
    assert!(s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i+2],16).unwrap()).collect()
}

#[test]
fn older_settings_four_typed_cases_and_fresh_save() {
    let root = owned_root("older");
    for (label, state) in cases() {
        let canonical = state.to_json();
        assert_eq!(FaddaSettings::from_json(&canonical), state);
        println!("FADDA_STATE_OLD_SETTINGS_{label}_HEX={}",hex(canonical.as_bytes()));
    }
    let mixed = cases()[3].1.clone();
    let storage = fadda_core::StorageRoot { root:root.join("store") };
    let path = storage.settings_path();
    assert_eq!(path, root.join(r"store\settings.json"));
    ordinary_dir(path.parent().unwrap());
    assert!(!path.exists() && !path.with_extension("json.tmp").exists());
    mixed.save_to(&path).unwrap();
    let bytes = read_exact_file(&path,2048);
    assert_eq!(bytes.as_slice(),mixed.to_json().as_bytes());
    assert!(!path.with_extension("json.tmp").exists());
    assert_eq!(FaddaSettings::load_from(&path),mixed);
    println!("FADDA_STATE_OLD_SETTINGS_FILE_SHA={}",sha(&bytes));
    println!("FADDA_STATE_OLD_SETTINGS_CASES=4");
}

#[test]
fn newer_settings_reads_older_canonical_and_saved_bytes() {
    let root=owned_root("newer");
    for (label,state) in cases() {
        let encoded=std::env::var(format!("FADDA_QA_SETTINGS_{label}_HEX")).expect("old typed hex receipt");
        let bytes=unhex(&encoded);
        let text=std::str::from_utf8(&bytes).unwrap();
        let read=FaddaSettings::from_json(text);
        assert_eq!(read,state);
        assert_eq!(read.to_json().as_bytes(),bytes.as_slice());
    }
    let storage=fadda_core::StorageRoot{root:root.join("store")};
    let path=storage.settings_path();
    let before=read_exact_file(&path,2048);
    assert_eq!(sha(&before),std::env::var("FADDA_QA_SETTINGS_FILE_SHA").unwrap());
    assert_eq!(before,unhex(&std::env::var("FADDA_QA_SETTINGS_MIXED_HEX").unwrap()));
    let state=FaddaSettings::load_from(&path);
    assert_eq!(state,cases()[3].1);
    assert_eq!(state.to_json().as_bytes(),before.as_slice());
    assert_eq!(read_exact_file(&path,2048),before);
    assert!(!path.with_extension("json.tmp").exists());
    println!("FADDA_STATE_NEW_SETTINGS_CASES=4;PERSISTED=1;UNCHANGED=1");
}
