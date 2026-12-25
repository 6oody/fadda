//! Hosted-only owned synthetic profile handoff through the existing local Archive API.
//! This is not an actual VS Code profile export/import, application install, PC-to-PC transport,
//! or a guard bypass. It creates one fresh runner-temp child on a non-system ordinary drive.
//! Local/default test runs do not execute this fixture.

#![cfg(windows)]

use fadda_core::crypto::sha256_hex;
use fadda_mover::{
    create_backup_archive, inspect_backup_archive, restore_backup_archive,
    profile_handoff::{
        PortableProfilePackage, ProfileContentEvidence, ProfileImportDisposition,
        ProfileProvenance, ProgramActivationEvidence, ProgramInstallationEvidence,
    },
};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::{SystemTime, UNIX_EPOCH};

const REPARSE_POINT: u32 = 0x400;
const FILE_NAME: &str = "fixture.code-profile";
const RAW: &[u8] = b"\xef\xbb\xbf{\"synthetic\":true}\r\n\xff";
const ARCHIVE_LIMIT: u64 = 64 * 1024;
const LABEL: &str = "ملف إعدادات تجريبي فقط";

fn disk_letter(path: &Path, allow_verbatim: bool) -> u8 {
    match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(drive) => drive.to_ascii_uppercase(),
            Prefix::VerbatimDisk(drive) if allow_verbatim => drive.to_ascii_uppercase(),
            _ => panic!("fixture requires an ordinary drive-letter path"),
        },
        _ => panic!("fixture path has no disk prefix"),
    }
}

fn ordinary_dir(path: &Path) {
    let metadata = fs::symlink_metadata(path).expect("owned fixture directory metadata");
    assert!(metadata.is_dir());
    assert_eq!(metadata.file_attributes() & REPARSE_POINT, 0);
}

fn fresh_child(parent: &Path, canonical_parent: &Path, name: &str) -> (PathBuf, PathBuf) {
    let path = parent.join(name);
    // Must not exist; no mkdir-all over unknown names, no fallback or recursive cleanup.
    fs::create_dir(&path).expect("exclusively create fresh owned fixture directory");
    ordinary_dir(&path);
    let canonical = fs::canonicalize(&path).expect("canonical owned fixture child");
    assert_eq!(canonical.parent(), Some(canonical_parent));
    (path, canonical)
}

fn owned_hosted_root(expected_branch: &str) -> (PathBuf, PathBuf) {
    // Refuse any ordinary/local/self-hosted invocation before using a filesystem path.
    assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    assert_eq!(std::env::var("RUNNER_OS").as_deref(), Ok("Windows"));
    assert_eq!(std::env::var("FADDA_PROFILE_RUNNER_ENVIRONMENT").as_deref(), Ok("github-hosted"));
    assert_eq!(
        std::env::var("GITHUB_REF").as_deref(),
        Ok(expected_branch)
    );
    let run = std::env::var("GITHUB_RUN_ID").expect("hosted run id");
    let attempt = std::env::var("GITHUB_RUN_ATTEMPT").expect("hosted attempt");
    for part in [&run, &attempt] {
        assert!(!part.is_empty() && part.len() <= 32 && part.bytes().all(|b| b.is_ascii_digit()));
    }
    let system = std::env::var("SystemDrive").expect("system drive");
    let system = system.as_bytes();
    assert!(system.len() == 2 && system[0].is_ascii_alphabetic() && system[1] == b':');
    let system_drive = system[0].to_ascii_uppercase();
    let temp = PathBuf::from(std::env::var_os("RUNNER_TEMP").expect("hosted runner temp"));
    assert!(temp.is_absolute());
    let drive = disk_letter(&temp, false);
    // Do not circumvent the library's C: refusal or rely on spelling alone.
    assert!(drive != b'C' && drive != system_drive, "non-system runner temp required");
    let mut components = temp.components();
    assert!(matches!(components.next(), Some(Component::Prefix(_))));
    assert!(matches!(components.next(), Some(Component::RootDir)));
    let mut normal_parts = 0;
    for component in components {
        assert!(matches!(component, Component::Normal(_)));
        normal_parts += 1;
    }
    assert!(normal_parts > 0, "never write at a volume root");
    for ancestor in temp.ancestors() {
        assert!(ancestor.is_absolute());
        ordinary_dir(ancestor);
    }
    let canonical_temp = fs::canonicalize(&temp).expect("canonical hosted runner temp");
    assert_eq!(disk_letter(&canonical_temp, true), drive);
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let name = format!("fadda-profile-archive-{run}-{attempt}-{}-{nonce}", std::process::id());
    let (root, canonical_root) = fresh_child(&temp, &canonical_temp, &name);
    assert_eq!(disk_letter(&canonical_root, true), drive);
    (root, canonical_root)
}

fn assert_entries(directory: &Path, expected: &[&str]) {
    let mut actual: Vec<String> = fs::read_dir(directory).unwrap().map(|entry| {
        entry.unwrap().file_name().into_string().unwrap()
    }).collect();
    actual.sort();
    let mut wanted: Vec<String> = expected.iter().map(|s| (*s).to_owned()).collect();
    wanted.sort();
    assert_eq!(actual, wanted);
}

fn read_bounded_regular(path: &Path, canonical_parent: &Path, limit: u64) -> Vec<u8> {
    let metadata = fs::symlink_metadata(path).expect("owned fixture regular file metadata");
    assert!(metadata.is_file());
    assert_eq!(metadata.file_attributes() & REPARSE_POINT, 0);
    assert!(metadata.len() <= limit, "fixture exceeded its read budget");
    let canonical = fs::canonicalize(path).expect("canonical fixture file");
    assert_eq!(canonical.parent(), Some(canonical_parent));
    let mut bytes = Vec::new();
    File::open(path).unwrap().take(limit + 1).read_to_end(&mut bytes).unwrap();
    assert!(bytes.len() as u64 <= limit);
    bytes
}

#[test]
#[ignore = "requires exclusively created non-system GitHub-hosted Windows runner-temp fixture"]
fn windows_hosted_owned_profile_archive_handoff_preserves_bytes_and_receipt() {
    let (root, canonical_root) = owned_hosted_root("refs/heads/dot/fadda-vscode-profile-archive-handoff-20261225");
    let (sender, canonical_sender) = fresh_child(&root, &canonical_root, "sender");
    let (media, canonical_media) = fresh_child(&root, &canonical_root, "media");
    let (receiver, canonical_receiver) = fresh_child(&root, &canonical_root, "receiver");
    assert_ne!(canonical_sender, canonical_receiver);
    assert_ne!(canonical_media, canonical_receiver);
    assert_entries(&sender, &[]);
    assert_entries(&media, &[]);
    assert_entries(&receiver, &[]);

    // The only initial source write is this fixture's own new artificial artifact.
    // Its invalid UTF-8 marker intentionally precludes claiming a genuine VS Code export.
    let source_file = sender.join(FILE_NAME);
    let mut output = OpenOptions::new().write(true).create_new(true).open(&source_file).unwrap();
    output.write_all(RAW).unwrap();
    drop(output);
    let source_before = read_bounded_regular(&source_file, &canonical_sender, RAW.len() as u64);
    let modified_before = fs::metadata(&source_file).unwrap().modified().unwrap();
    assert_eq!(source_before.as_slice(), RAW);
    let source_digest = sha256_hex(&source_before);
    let package = PortableProfilePackage::from_opaque_bytes(
        FILE_NAME,
        source_before.clone(),
        ProfileProvenance::SyntheticFixture,
    ).unwrap();
    let (receipt, payload) = package.into_parts();
    assert_eq!(payload, source_before);
    assert_eq!(receipt.sha256(), source_digest.as_str());

    // Only the freshly created sender dir is selected; archive/staging path is in
    // a separate owned empty directory. Use the existing destination guards unchanged.
    let archive = media.join("handoff.faddabak");
    let created = create_backup_archive(&[("Profile".into(), sender.clone())], &archive, LABEL).unwrap();
    assert_eq!(created.files_processed, 1);
    assert_eq!(created.total_bytes, RAW.len() as u64);
    assert_entries(&media, &["handoff.faddabak"]);
    let archive_before = read_bounded_regular(&archive, &canonical_media, ARCHIVE_LIMIT);
    let archive_digest = sha256_hex(&archive_before);
    let header = inspect_backup_archive(&archive).unwrap();
    assert_eq!(header.entry_count, 1);
    assert_eq!(header.label, LABEL);
    assert_entries(&receiver, &[]);

    // Restore to separate empty owned receiver, then independently reread its file.
    let restored = restore_backup_archive(&archive, &receiver).unwrap();
    assert_eq!(restored.files_processed, 1);
    assert_eq!(restored.total_bytes, RAW.len() as u64);
    assert_entries(&receiver, &["Profile"]);
    let restored_dir = receiver.join("Profile");
    ordinary_dir(&restored_dir);
    let canonical_restored_dir = fs::canonicalize(&restored_dir).unwrap();
    assert_eq!(canonical_restored_dir.parent(), Some(canonical_receiver.as_path()));
    assert_entries(&restored_dir, &[FILE_NAME]);
    let restored_file = restored_dir.join(FILE_NAME);
    let receiver_bytes = read_bounded_regular(&restored_file, &canonical_restored_dir, RAW.len() as u64);
    assert_eq!(receiver_bytes, source_before);
    assert_eq!(sha256_hex(&receiver_bytes), source_digest);
    assert_eq!(receipt.verify_candidate(&receiver_bytes), Ok(()));

    // Repeating the restore against the same owned existing destination must
    // refuse the existing file rather than replace it.
    let refusal = restore_backup_archive(&archive, &receiver).unwrap_err();
    assert!(refusal.contains("لم يُستبدل"));
    assert_eq!(read_bounded_regular(&restored_file, &canonical_restored_dir, RAW.len() as u64), receiver_bytes);
    assert_entries(&receiver, &["Profile"]);
    assert_entries(&restored_dir, &[FILE_NAME]);
    assert_entries(&sender, &[FILE_NAME]);
    assert_eq!(read_bounded_regular(&source_file, &canonical_sender, RAW.len() as u64), source_before);
    assert_eq!(fs::metadata(&source_file).unwrap().modified().unwrap(), modified_before);
    let archive_after = read_bounded_regular(&archive, &canonical_media, ARCHIVE_LIMIT);
    assert_eq!(sha256_hex(&archive_after), archive_digest);
    assert_eq!(archive_after, archive_before);

    // Synthetic artifact is not a real import recommendation. Real declared
    // exports would require external user review/import, never app installation
    // or activation from this Archive handoff. Simulate only the declaration.
    assert_eq!(receipt.import_disposition(), ProfileImportDisposition::SyntheticOnlyNoImport);
    assert!(!receipt.requires_user_import());
    assert_eq!(receipt.program_installation_evidence(), ProgramInstallationEvidence::NotPerformed);
    assert_eq!(receipt.program_activation_evidence(), ProgramActivationEvidence::NotVerified);
    assert_eq!(receipt.content_evidence(), ProfileContentEvidence::OpaqueNotInspected);
    let declared_model = PortableProfilePackage::from_opaque_bytes(
        FILE_NAME, receiver_bytes, ProfileProvenance::CallerDeclaredVsCodeLocalExport,
    ).unwrap();
    assert!(declared_model.manifest().requires_user_import());
    assert!(declared_model.manifest().requires_content_review());
    assert_eq!(declared_model.manifest().sha256(), source_digest.as_str());
    assert_eq!(declared_model.manifest().program_installation_evidence(), ProgramInstallationEvidence::NotPerformed);
    assert_eq!(declared_model.manifest().program_activation_evidence(), ProgramActivationEvidence::NotVerified);

    // No raw payload, local fixture pathname, app invocation, or artifact upload.
    // Runner disposes its own temporary hierarchy; do not recursively delete paths.
    println!("PROFILE_ARCHIVE_HANDOFF_PASS files=1 logical_bytes={} sha256={} source_unchanged=true receiver_digest_match=true existing_destination_refused=true synthetic_only=true declared_model_requires_user_import=true app_installation=not_performed activation=not_verified", RAW.len(), source_digest);
}


// A distinct named gate on the portable-app branch. No product app installer/launcher
// or VS Code settings importer is wired up. This is an owned synthetic app payload
// using the existing Archive file primitive and a manually invoked test executable.
const APP_EXE: &str = "portable-fixture.exe";
const APP_SETTINGS: &str = "fixture-settings.txt";
const APP_SETTING_BYTES: &[u8] = b"uppercase=true\r\n";
const APP_EXE_LIMIT: u64 = 8 * 1024 * 1024;
const APP_ARCHIVE_LIMIT: u64 = APP_EXE_LIMIT + 64 * 1024;
const APP_EXPECTED: &str = "PORTABLE_FIXTURE_UPPERCASE=FADDA PORTABLE FIXTURE";

fn write_new_fixture_file(path: &Path, bytes: &[u8]) {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path).unwrap();
    file.write_all(bytes).unwrap();
}

fn run_owned_fixture_app(exe: &Path, directory: &Path) -> std::process::Output {
    // The caller already checked exact owned parent, no reparse, and payload bytes.
    // No settings search outside the executable's own adjacent fixture file,
    // no argument/credentials inheriting from the user.
    std::process::Command::new(exe)
        .current_dir(directory)
        .env_clear()
        .output()
        .expect("execute own synthetic portable fixture app only")
}

#[test]
#[ignore = "requires exclusively created non-system GitHub-hosted portable-app fixture"]
fn windows_hosted_owned_portable_app_launches_with_restored_setting() {
    let (root, canonical_root) = owned_hosted_root("refs/heads/dot/fadda-portable-app-fixture-review-20261225");
    assert_eq!(
        std::env::var("RUSTUP_TOOLCHAIN").as_deref(),
        Ok("1.100.1-x86_64-pc-windows-msvc")
    );
    let (build, canonical_build) = fresh_child(&root, &canonical_root, "build");
    let (sender, canonical_sender) = fresh_child(&root, &canonical_root, "sender");
    let (media, canonical_media) = fresh_child(&root, &canonical_root, "media");
    let (receiver, canonical_receiver) = fresh_child(&root, &canonical_root, "receiver");
    assert_ne!(canonical_sender, canonical_receiver);
    assert_ne!(canonical_build, canonical_receiver);
    assert_entries(&build, &[]);
    assert_entries(&sender, &[]);
    assert_entries(&media, &[]);
    assert_entries(&receiver, &[]);

    // Compile only the pinned inert std-only fixture source with the installed
    // hosted Rust toolchain. No external executable/package is downloaded.
    let fixture_source = include_bytes!("fixtures/portable_fixture_app.rs");
    write_new_fixture_file(&build.join("fixture-app.rs"), fixture_source);
    let compile = std::process::Command::new("rustc")
        .current_dir(&build)
        .args([
            "--edition=2021",
            "--crate-name", "fadda_portable_fixture_app",
            "--target", "x86_64-pc-windows-msvc",
            "-C", "opt-level=1",
            "-o", APP_EXE,
            "fixture-app.rs",
        ])
        .output()
        .expect("compile pinned synthetic app using hosted rustc");
    assert!(compile.status.success(), "synthetic app compilation failed: {}", String::from_utf8_lossy(&compile.stderr));
    let built_exe = build.join(APP_EXE);
    let app_bytes = read_bounded_regular(&built_exe, &canonical_build, APP_EXE_LIMIT);
    assert!(!app_bytes.is_empty());
    let exe_digest = sha256_hex(&app_bytes);
    assert!(!build.join(APP_SETTINGS).exists());

    // Negative control: the identical built fixture cannot announce its mode
    // without the adjacent declared settings file. No real app is invoked.
    let control = run_owned_fixture_app(&built_exe, &build);
    assert_eq!(control.status.code(), Some(2));
    assert!(control.stdout.is_empty());
    assert_eq!(
        String::from_utf8(control.stderr).unwrap().trim_end_matches(&['\r', '\n'][..]),
        "PORTABLE_FIXTURE_SETTINGS_UNAVAILABLE"
    );

    let sender_exe = sender.join(APP_EXE);
    let sender_setting = sender.join(APP_SETTINGS);
    write_new_fixture_file(&sender_exe, &app_bytes);
    write_new_fixture_file(&sender_setting, APP_SETTING_BYTES);
    assert_entries(&sender, &[APP_EXE, APP_SETTINGS]);
    let source_exe_before = read_bounded_regular(&sender_exe, &canonical_sender, APP_EXE_LIMIT);
    let source_setting_before = read_bounded_regular(&sender_setting, &canonical_sender, 64);
    assert_eq!(source_exe_before, app_bytes);
    assert_eq!(source_setting_before.as_slice(), APP_SETTING_BYTES);
    let setting_digest = sha256_hex(&source_setting_before);
    let exe_modified = fs::metadata(&sender_exe).unwrap().modified().unwrap();
    let settings_modified = fs::metadata(&sender_setting).unwrap().modified().unwrap();

    // Receiver was completely empty before restore; both files travel via one
    // existing local Archive artifact. No install or app-specific migration API.
    let archive = media.join("portable-app.faddabak");
    let label = "برنامج محمول صناعي فقط";
    let expected_bytes = (source_exe_before.len() + source_setting_before.len()) as u64;
    let created = create_backup_archive(&[("PortableApp".into(), sender.clone())], &archive, label).unwrap();
    assert_eq!((created.files_processed, created.total_bytes), (2, expected_bytes));
    assert_entries(&media, &["portable-app.faddabak"]);
    let archive_before = read_bounded_regular(&archive, &canonical_media, APP_ARCHIVE_LIMIT);
    let archive_digest = sha256_hex(&archive_before);
    let header = inspect_backup_archive(&archive).unwrap();
    assert_eq!(header.entry_count, 2);
    assert_eq!(header.label, label);
    assert_entries(&receiver, &[]);
    let restored = restore_backup_archive(&archive, &receiver).unwrap();
    assert_eq!((restored.files_processed, restored.total_bytes), (2, expected_bytes));

    let receiver_app = receiver.join("PortableApp");
    assert_entries(&receiver, &["PortableApp"]);
    ordinary_dir(&receiver_app);
    let canonical_receiver_app = fs::canonicalize(&receiver_app).unwrap();
    assert_eq!(canonical_receiver_app.parent(), Some(canonical_receiver.as_path()));
    assert_entries(&receiver_app, &[APP_EXE, APP_SETTINGS]);
    let received_exe = receiver_app.join(APP_EXE);
    let received_setting = receiver_app.join(APP_SETTINGS);
    let verified_exe = read_bounded_regular(&received_exe, &canonical_receiver_app, APP_EXE_LIMIT);
    let verified_setting = read_bounded_regular(&received_setting, &canonical_receiver_app, 64);
    assert_eq!(verified_exe, source_exe_before);
    assert_eq!(verified_setting, source_setting_before);
    assert_eq!(sha256_hex(&verified_exe), exe_digest);
    assert_eq!(sha256_hex(&verified_setting), setting_digest);

    // Launch the independently reread exact executable from the receiver root,
    // with only its adjacent restored settings file; the result must depend on
    // that declared setting (control above failed without it).
    let launch = run_owned_fixture_app(&received_exe, &receiver_app);
    assert!(launch.status.success(), "owned portable fixture failed to launch");
    assert!(launch.stderr.is_empty());
    assert_eq!(
        String::from_utf8(launch.stdout).unwrap().trim_end_matches(&['\r', '\n'][..]),
        APP_EXPECTED
    );
    assert_eq!(read_bounded_regular(&received_exe, &canonical_receiver_app, APP_EXE_LIMIT), verified_exe);
    assert_eq!(read_bounded_regular(&received_setting, &canonical_receiver_app, 64), verified_setting);
    assert_entries(&receiver_app, &[APP_EXE, APP_SETTINGS]);

    assert_entries(&sender, &[APP_EXE, APP_SETTINGS]);
    assert_eq!(read_bounded_regular(&sender_exe, &canonical_sender, APP_EXE_LIMIT), source_exe_before);
    assert_eq!(read_bounded_regular(&sender_setting, &canonical_sender, 64), source_setting_before);
    assert_eq!(fs::metadata(&sender_exe).unwrap().modified().unwrap(), exe_modified);
    assert_eq!(fs::metadata(&sender_setting).unwrap().modified().unwrap(), settings_modified);
    let archive_after = read_bounded_regular(&archive, &canonical_media, APP_ARCHIVE_LIMIT);
    assert_eq!(sha256_hex(&archive_after), archive_digest);
    assert_eq!(archive_after, archive_before);

    // No real program or settings transfer. Only this fixture's executable and
    // setting were transferred/launched on the same hosted runner, in distinct dirs.
    println!("PORTABLE_SYNTHETIC_APP_PASS files=2 logical_bytes={} exe_sha256={} settings_sha256={} receiver_empty_before=true exact_receiver_bytes=true negative_control_missing_setting=true receiver_launch=true expected_setting=uppercase_true source_unchanged=true synthetic_only=true app_installation=not_performed activation=not_verified", expected_bytes, exe_digest, setting_digest);
}


// Real upstream jq fixture, limited to the *already present* official Windows AMD64
// release bytes and a synthetic, declared startup library. No setup download, real
// profile, PATH-based program execution, account, installed-app migration or artifact.
const JQ_RELEASE: &str = "jq-1.8.2";
const JQ_EXE: &str = "jq.exe";
const JQ_SIZE: u64 = 1_035_264;
const JQ_SHA256: &str = "a6fc67fedaf9128a3309a1e2ebb8b986aeccf70122ee46d2cb4849e423f0c627";
const JQ_CONFIG: &str = ".jq";
const JQ_CONFIG_BYTES: &[u8] = b"def fadda_lab_pref: ascii_upcase;\n";
const JQ_FILTER: &str = r#""Fadda portable fixture" | fadda_lab_pref"#;
const JQ_EXPECTED: &str = "FADDA PORTABLE FIXTURE";
const JQ_COPYING_NAME: &str = "jq-COPYING.txt";
const JQ_ONIG_COPYING_NAME: &str = "oniguruma-COPYING.txt";
const JQ_COPYING_BYTES: &[u8] = include_bytes!("fixtures/jq-1.8.2-COPYING.txt");
const JQ_ONIG_COPYING_BYTES: &[u8] = include_bytes!("fixtures/jq-1.8.2-oniguruma-COPYING.txt");
const JQ_ARCHIVE_LIMIT: u64 = JQ_SIZE + 64 * 1024;

fn admits_pinned_jq_release(bytes: &[u8]) -> bool {
    bytes.len() as u64 == JQ_SIZE && sha256_hex(bytes) == JQ_SHA256
}

#[test]
fn real_jq_release_admission_rejects_bad_size_and_digest() {
    assert!(!admits_pinned_jq_release(b""));
    assert!(!admits_pinned_jq_release(&vec![0; JQ_SIZE as usize - 1]));
    assert!(!admits_pinned_jq_release(&vec![0; JQ_SIZE as usize]));
    assert!(!admits_pinned_jq_release(&vec![0; JQ_SIZE as usize + 1]));
}

fn run_owned_jq(exe: &Path, home: &Path, version_only: bool) -> std::process::Output {
    // Exact verified exe, never an inherited PATH command. HOME and USERPROFILE
    // are both controlled owned fixture dirs; jq 1.8.2 source gives HOME priority.
    // Clear *all* inherited environment (including account/token/config values),
    // explicitly constrain module search, use no input files, no external command.
    let mut command = std::process::Command::new(exe);
    command.current_dir(home)
        .env_clear()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("APPDATA", home)
        .env("LOCALAPPDATA", home)
        .env("TEMP", home)
        .env("TMP", home);
    if version_only {
        command.arg("--version");
    } else {
        command.args(["-n", "-r", "-L"]).arg(home).arg(JQ_FILTER);
    }
    command.output().expect("run only the verified jq release and fixed fixture invocation")
}

fn require_jq_output(output: std::process::Output, expected: &str) {
    assert!(output.status.success(), "verified jq fixture invocation failed");
    assert!(output.stderr.is_empty(), "unexpected jq fixture diagnostic");
    let actual = std::str::from_utf8(&output.stdout).expect("jq fixture stdout UTF-8");
    assert_eq!(actual.trim_end_matches(&['\r', '\n'][..]), expected);
}

#[test]
#[ignore = "requires exact already-present upstream jq on a non-system owned hosted runner fixture"]
fn windows_hosted_real_jq_launches_with_restored_startup_library() {
    // Existing hosted/non-system/ordinary exclusive root guard is unmodified.
    let (root, canonical_root) = owned_hosted_root("refs/heads/dot/fadda-jq-portable-app-review-20261225");
    let (sender, canonical_sender) = fresh_child(&root, &canonical_root, "sender");
    let (media, canonical_media) = fresh_child(&root, &canonical_root, "media");
    let (receiver, canonical_receiver) = fresh_child(&root, &canonical_root, "receiver");
    let (empty_home, _) = fresh_child(&root, &canonical_root, "negative-control-home");
    assert_ne!(canonical_sender, canonical_receiver);
    for dir in [&sender, &media, &receiver, &empty_home] { assert_entries(dir, &[]); }

    // GitHub's pinned Windows image toolset includes the jq Chocolatey package.
    // The package script uses the official exe directly at tools/jq.exe.
    // Read only this explicit public installed payload, not shims or other paths.
    // Its exact upstream size and SHA-256 must match *before* any copy or launch.
    let public_parent = PathBuf::from(r"C:\ProgramData\chocolatey\lib\jq\tools");
    assert!(
        std::env::var("ChocolateyInstall").is_ok_and(|p| p.eq_ignore_ascii_case(r"C:\ProgramData\chocolatey")),
        "BLOCKED_JQ: standard hosted package root not established"
    );
    for ancestor in public_parent.ancestors() { ordinary_dir(ancestor); }
    let public_canonical_parent = fs::canonicalize(&public_parent).expect("BLOCKED_JQ: pinned public package path missing");
    assert_eq!(disk_letter(&public_canonical_parent, true), b'C');
    let public_exe = public_parent.join(JQ_EXE);
    let metadata = fs::symlink_metadata(&public_exe).expect("BLOCKED_JQ: preinstalled executable unavailable");
    assert!(metadata.is_file() && metadata.file_attributes() & REPARSE_POINT == 0);
    assert_eq!(metadata.len(), JQ_SIZE, "BLOCKED_JQ: exact release size does not match");
    let public_modified = metadata.modified().unwrap();
    let binary = read_bounded_regular(&public_exe, &public_canonical_parent, JQ_SIZE);
    assert!(admits_pinned_jq_release(&binary), "BLOCKED_JQ: exact upstream executable digest did not match; no copy or invocation");
    println!("JQ_PUBLIC_PAYLOAD_PIN_MATCH version={} size={} exe_sha256={} no_download=true", JQ_RELEASE, binary.len(), JQ_SHA256);

    // Transfer only these fixed four leaves. Preserve the upstream jq and built-in
    // Oniguruma notices with the copied binary, including the declared synthetic
    // startup library. No installed tree, license/activation state or real profile.
    let payloads: [(&str, &[u8]); 4] = [
        (JQ_EXE, &binary),
        (JQ_CONFIG, JQ_CONFIG_BYTES),
        (JQ_COPYING_NAME, JQ_COPYING_BYTES),
        (JQ_ONIG_COPYING_NAME, JQ_ONIG_COPYING_BYTES),
    ];
    let names: [&str; 4] = payloads.map(|(name, _)| name);
    let mut source_modified = Vec::new();
    let mut logical_bytes = 0_u64;
    for (name, bytes) in payloads {
        let leaf = sender.join(name);
        write_new_fixture_file(&leaf, bytes);
        assert!(read_bounded_regular(&leaf, &canonical_sender, bytes.len() as u64).as_slice() == bytes,
            "declared source payload mismatch");
        source_modified.push(fs::metadata(&leaf).unwrap().modified().unwrap());
        logical_bytes += bytes.len() as u64;
    }
    assert_entries(&sender, &names);
    require_jq_output(run_owned_jq(&sender.join(JQ_EXE), &sender, true), JQ_RELEASE);
    require_jq_output(run_owned_jq(&sender.join(JQ_EXE), &sender, false), JQ_EXPECTED);

    let archive = media.join("real-jq.faddabak");
    let label = "تجربة برنامج محمول حقيقي بإعدادات اصطناعية";
    let created = create_backup_archive(&[("PortableJq".into(), sender.clone())], &archive, label).unwrap();
    assert_eq!((created.files_processed, created.total_bytes), (4, logical_bytes));
    assert_entries(&media, &["real-jq.faddabak"]);
    let archive_before = read_bounded_regular(&archive, &canonical_media, JQ_ARCHIVE_LIMIT);
    let header = inspect_backup_archive(&archive).unwrap();
    assert_eq!(header.entry_count, 4);
    assert_eq!(header.label, label);
    assert_entries(&receiver, &[]);

    let restored = restore_backup_archive(&archive, &receiver).unwrap();
    assert_eq!((restored.files_processed, restored.total_bytes), (4, logical_bytes));
    assert_entries(&receiver, &["PortableJq"]);
    let app = receiver.join("PortableJq");
    ordinary_dir(&app);
    let canonical_app = fs::canonicalize(&app).unwrap();
    assert_eq!(canonical_app.parent(), Some(canonical_receiver.as_path()));
    assert_entries(&app, &names);
    for (name, bytes) in payloads {
        let leaf = app.join(name);
        let reread = read_bounded_regular(&leaf, &canonical_app, bytes.len() as u64);
        assert!(reread.as_slice() == bytes, "restored declared payload bytes differ");
        assert_eq!(sha256_hex(&reread), sha256_hex(bytes));
    }
    let restored_exe = app.join(JQ_EXE);
    assert!(admits_pinned_jq_release(&read_bounded_regular(&restored_exe, &canonical_app, JQ_SIZE)));

    // The same restored executable must fail to resolve our *declared* custom
    // function when the home/module search dir is independent and empty. This
    // is a non-destructive control, not deletion/modification of the receiver.
    assert_entries(&empty_home, &[]);
    let negative = run_owned_jq(&restored_exe, &empty_home, false);
    assert!(!negative.status.success(), "empty isolated home must not provide synthetic startup function");
    assert!(negative.stdout.is_empty());
    assert!(String::from_utf8_lossy(&negative.stderr).contains("fadda_lab_pref"));
    assert_entries(&empty_home, &[]);
    // Successful actual app invocation uses the restored home startup library,
    // independently checked executable, and explicit isolated runtime inputs.
    require_jq_output(run_owned_jq(&restored_exe, &app, true), JQ_RELEASE);
    require_jq_output(run_owned_jq(&restored_exe, &app, false), JQ_EXPECTED);
    assert_entries(&app, &names);
    assert_entries(&sender, &names);
    for (index, (name, bytes)) in payloads.into_iter().enumerate() {
        let source_leaf = sender.join(name);
        assert!(read_bounded_regular(&source_leaf, &canonical_sender, bytes.len() as u64).as_slice() == bytes,
            "owned source file changed");
        assert_eq!(fs::metadata(&source_leaf).unwrap().modified().unwrap(), source_modified[index]);
        assert!(read_bounded_regular(&app.join(name), &canonical_app, bytes.len() as u64).as_slice() == bytes,
            "receiver file changed during exact invocation");
    }
    assert!(read_bounded_regular(&public_exe, &public_canonical_parent, JQ_SIZE) == binary,
        "preinstalled public exe changed");
    assert_eq!(fs::metadata(&public_exe).unwrap().modified().unwrap(), public_modified);
    assert!(read_bounded_regular(&archive, &canonical_media, JQ_ARCHIVE_LIMIT) == archive_before,
        "archive changed");
    // No binary artifact production/public upload, actual profile use, installation,
    // activation, off-host migration or network is claimed by this local fixture.
    println!("REAL_JQ_PORTABLE_ARCHIVE_PASS files=4 logical_bytes={} exe_sha256={} startup_sha256={} jq_notice_sha256={} onig_notice_sha256={} archive_sha256={} exact_receiver_bytes=true empty_receiver_before=true same_exe_missing_library_control=true receiver_launch=true expected_startup_function=true installed_public_source_unchanged=true owned_source_unchanged=true app_installation=not_performed activation=not_verified same_host=true public_artifact=false", logical_bytes, JQ_SHA256, sha256_hex(JQ_CONFIG_BYTES), sha256_hex(JQ_COPYING_BYTES), sha256_hex(JQ_ONIG_COPYING_BYTES), sha256_hex(&archive_before));
}


// Reused strict prior boot/UUID/runner conjunction, matching the hosted witness script.
fn required_env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("required hosted fixture variable: {name}"))
}

fn is_hex_digest(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HostedBootWitness {
    registration: u64,
    boot_sha: String,
    uuid_sha: String,
}

fn distinct_boot_witnesses(producer: &HostedBootWitness, receiver: &HostedBootWitness) -> bool {
    producer.registration > 0
        && receiver.registration > 0
        && producer.registration != receiver.registration
        && is_hex_digest(&producer.boot_sha, 64)
        && is_hex_digest(&receiver.boot_sha, 64)
        && is_hex_digest(&producer.uuid_sha, 64)
        && is_hex_digest(&receiver.uuid_sha, 64)
        && producer.boot_sha != receiver.boot_sha
        && producer.uuid_sha != receiver.uuid_sha
}

#[test]
fn boot_witness_contract_requires_distinct_registration_boot_and_uuid() {
    // Synthetic digest-shaped strings, not machine identifiers.
    let a = HostedBootWitness { registration: 1, boot_sha: "a".repeat(64), uuid_sha: "b".repeat(64) };
    let b = HostedBootWitness { registration: 2, boot_sha: "c".repeat(64), uuid_sha: "d".repeat(64) };
    assert!(distinct_boot_witnesses(&a, &b));
    let mut bad = b.clone();
    bad.registration = a.registration;
    assert!(!distinct_boot_witnesses(&a, &bad));
    bad = b.clone();
    bad.boot_sha = a.boot_sha.clone();
    assert!(!distinct_boot_witnesses(&a, &bad));
    bad = b.clone();
    bad.uuid_sha = a.uuid_sha.clone();
    assert!(!distinct_boot_witnesses(&a, &bad));
    bad = b.clone();
    bad.boot_sha.clear();
    assert!(!distinct_boot_witnesses(&a, &bad));
    bad = b.clone();
    bad.uuid_sha = "not-a-digest".into();
    assert!(!distinct_boot_witnesses(&a, &bad));
    bad = b.clone();
    bad.registration = 0;
    assert!(!distinct_boot_witnesses(&a, &bad));
}

fn hosted_job_identity(expected_job: &str) -> (String, String, String, HostedBootWitness) {
    assert_eq!(required_env("GITHUB_JOB"), expected_job);
    let head = required_env("GITHUB_SHA");
    assert!(is_hex_digest(&head, 40));
    let run = required_env("GITHUB_RUN_ID");
    let attempt = required_env("GITHUB_RUN_ATTEMPT");
    for part in [&run, &attempt] {
        assert!(!part.is_empty() && part.len() <= 32 && part.bytes().all(|b| b.is_ascii_digit()));
    }
    // Hostname-only gate was blocked on the earlier branch. This explicitly
    // versioned gate receives independent boot and UUID hashes from the local
    // documented CIM probe, plus platform runner registration from runner.name.
    // The workflow must probe twice for stability and cross-check registrations
    // against platform run-job metadata. No raw machine identifier is carried.
    let witness = HostedBootWitness {
        registration: required_env("FADDA_LOCAL_RUNNER_REGISTRATION").parse::<u64>().unwrap(),
        boot_sha: required_env("FADDA_LOCAL_BOOT_SHA"),
        uuid_sha: required_env("FADDA_LOCAL_UUID_SHA"),
    };
    assert!(witness.registration > 0 && is_hex_digest(&witness.boot_sha, 64) && is_hex_digest(&witness.uuid_sha, 64));
    (head, run, attempt, witness)
}



// Settings-only real jq handoff between independent standard hosted environments.
// Independently verified preinstalled official binary in each job: NO binary,
// notices, account, installed tree, or actual user configuration in the artifact.
const JQ_TWO_JOB_REF: &str = "refs/heads/dot/fadda-jq-settings-two-job-review-20261225";
const JQ_TWO_ARCHIVE: &str = "jq-settings.faddabak";
const JQ_TWO_MANIFEST: &str = "manifest.txt";
const JQ_TWO_LABEL: &str = "إعداد تجريبي فقط لبرنامج محمول حقيقي";
const JQ_TWO_HOME: &str = "PortableJqHome";
const JQ_TWO_LIMIT: u64 = 4096;
const JQ_CONFIG_SHA: &str = "89b70d826113ee731975f1d13a55d44f1fed35d78faaf7a6cfa272cfa11cc06d";
const JQ_NOTICE_LF_SHA: &str = "ad2b4a266b2268939c1446979759706077421cf906a203aa188c6f396e8cfd74";
const JQ_NOTICE_CRLF_SHA: &str = "db628a43d1dd429c72fc3b6bf7be410a2009118559067ff92b4114ed13df5676";
const JQ_ONIG_LF_SHA: &str = "70ba5469ea0bab6e18a32d7009068f996503168d27be57747e08da34337ff26f";
const JQ_ONIG_CRLF_SHA: &str = "0dff717fb611b9c9bd9776a5df9c4e029030f8dbc023b77f3678cf495495b933";

fn exact_jq_notice_digests(jq: &str, onig: &str) -> bool {
    (jq == JQ_NOTICE_LF_SHA || jq == JQ_NOTICE_CRLF_SHA)
        && (onig == JQ_ONIG_LF_SHA || onig == JQ_ONIG_CRLF_SHA)
}

#[test]
fn jq_settings_only_contract_rejects_other_app_config_notice_digests() {
    for (jq, onig) in [(JQ_NOTICE_LF_SHA, JQ_ONIG_LF_SHA), (JQ_NOTICE_CRLF_SHA, JQ_ONIG_CRLF_SHA),
        (JQ_NOTICE_LF_SHA, JQ_ONIG_CRLF_SHA), (JQ_NOTICE_CRLF_SHA, JQ_ONIG_LF_SHA)] {
        assert!(exact_jq_notice_digests(jq, onig));
    }
    assert!(!exact_jq_notice_digests(JQ_SHA256, JQ_ONIG_LF_SHA));
    assert!(!exact_jq_notice_digests(JQ_NOTICE_LF_SHA, JQ_CONFIG_SHA));
    assert_eq!(sha256_hex(JQ_CONFIG_BYTES), JQ_CONFIG_SHA);
    let mut wrong = JQ_CONFIG_BYTES.to_vec();
    wrong[0] ^= 1;
    assert_ne!(sha256_hex(&wrong), JQ_CONFIG_SHA);
    assert!(!admits_pinned_jq_release(&vec![0; JQ_SIZE as usize]));
}

struct VerifiedHostedJq {
    exe: PathBuf,
    canonical_parent: PathBuf,
    bytes: Vec<u8>,
    modified: SystemTime,
    jq_notice_sha: String,
    onig_notice_sha: String,
}

fn verify_independently_preinstalled_jq() -> VerifiedHostedJq {
    // Same exact preinstalled executable scope as the successful local fixture.
    // This helper does not copy it anywhere, use a shim, read a real profile,
    // download, or run anything before exact provenance/notice checks.
    let public_parent = PathBuf::from(r"C:\ProgramData\chocolatey\lib\jq\tools");
    assert!(std::env::var("ChocolateyInstall").is_ok_and(|p| p.eq_ignore_ascii_case(r"C:\ProgramData\chocolatey")),
        "BLOCKED_JQ: standard hosted package root not established");
    for ancestor in public_parent.ancestors() { ordinary_dir(ancestor); }
    let canonical_parent = fs::canonicalize(&public_parent).expect("BLOCKED_JQ: exact public package path missing");
    assert_eq!(disk_letter(&canonical_parent, true), b'C');
    let exe = public_parent.join(JQ_EXE);
    let metadata = fs::symlink_metadata(&exe).expect("BLOCKED_JQ: independent preinstalled executable unavailable");
    assert!(metadata.is_file() && metadata.file_attributes() & REPARSE_POINT == 0);
    assert_eq!(metadata.len(), JQ_SIZE, "BLOCKED_JQ: official release size differs");
    let modified = metadata.modified().unwrap();
    let bytes = read_bounded_regular(&exe, &canonical_parent, JQ_SIZE);
    assert!(admits_pinned_jq_release(&bytes), "BLOCKED_JQ: independent public executable is not exact official release");
    let jq_notice_sha = sha256_hex(JQ_COPYING_BYTES);
    let onig_notice_sha = sha256_hex(JQ_ONIG_COPYING_BYTES);
    assert!(exact_jq_notice_digests(&jq_notice_sha, &onig_notice_sha),
        "BLOCKED_JQ: pinned upstream notice bytes not established");
    VerifiedHostedJq { exe, canonical_parent, bytes, modified, jq_notice_sha, onig_notice_sha }
}

fn require_public_jq_unchanged(jq: &VerifiedHostedJq) {
    assert!(read_bounded_regular(&jq.exe, &jq.canonical_parent, JQ_SIZE) == jq.bytes,
        "independent public executable changed");
    assert_eq!(fs::metadata(&jq.exe).unwrap().modified().unwrap(), jq.modified);
}

fn jq_two_child(
    owned_root: &Path, canonical_root: &Path, run: &str, attempt: &str,
    kind: &str, create: bool,
) -> (PathBuf, PathBuf) {
    assert!(matches!(kind, "carrier" | "receiver"));
    let temp = owned_root.parent().unwrap();
    let canonical_temp = canonical_root.parent().unwrap();
    let name = format!("fadda-real-jq-settings-{kind}-{run}-{attempt}");
    if create {
        fresh_child(temp, canonical_temp, &name)
    } else {
        let path = temp.join(name);
        ordinary_dir(&path);
        let canonical = fs::canonicalize(&path).unwrap();
        assert_eq!(canonical.parent(), Some(canonical_temp));
        (path, canonical)
    }
}

fn jq_exact_child(parent: &Path, canonical_parent: &Path, name: &str) -> (PathBuf, PathBuf) {
    assert_eq!(name, JQ_TWO_HOME);
    let path = parent.join(name);
    ordinary_dir(&path);
    let canonical = fs::canonicalize(&path).unwrap();
    assert_eq!(canonical.parent(), Some(canonical_parent));
    (path, canonical)
}

#[test]
#[ignore = "requires exact independent standard hosted Windows jq producer"]
fn windows_hosted_real_jq_settings_producer() {
    let (root, canonical_root) = owned_hosted_root(JQ_TWO_JOB_REF);
    let (head, run, attempt, witness) = hosted_job_identity("producer");
    let jq = verify_independently_preinstalled_jq();
    let (sender, canonical_sender) = fresh_child(&root, &canonical_root, "producer-synthetic-home");
    let (carrier, canonical_carrier) = jq_two_child(&root, &canonical_root, &run, &attempt, "carrier", true);
    assert_entries(&sender, &[]);
    assert_entries(&carrier, &[]);

    // Producer owns the only synthetic input file. App itself remains outside
    // sender and carrier, no application/package tree is traversed or copied.
    let setting = sender.join(JQ_CONFIG);
    write_new_fixture_file(&setting, JQ_CONFIG_BYTES);
    assert_entries(&sender, &[JQ_CONFIG]);
    let config = read_bounded_regular(&setting, &canonical_sender, 64);
    assert_eq!(config.as_slice(), JQ_CONFIG_BYTES);
    assert_eq!(sha256_hex(&config), JQ_CONFIG_SHA);
    let modified = fs::metadata(&setting).unwrap().modified().unwrap();
    require_jq_output(run_owned_jq(&jq.exe, &sender, true), JQ_RELEASE);
    require_jq_output(run_owned_jq(&jq.exe, &sender, false), JQ_EXPECTED);
    require_public_jq_unchanged(&jq);
    assert_entries(&sender, &[JQ_CONFIG]);

    let archive = carrier.join(JQ_TWO_ARCHIVE);
    let created = create_backup_archive(&[(JQ_TWO_HOME.into(), sender.clone())], &archive, JQ_TWO_LABEL).unwrap();
    assert_eq!((created.files_processed, created.total_bytes), (1, JQ_CONFIG_BYTES.len() as u64));
    let header = inspect_backup_archive(&archive).unwrap();
    assert_eq!(header.entry_count, 1);
    assert_eq!(header.label, JQ_TWO_LABEL);
    let archive_bytes = read_bounded_regular(&archive, &canonical_carrier, JQ_TWO_LIMIT);
    let archive_sha = sha256_hex(&archive_bytes);
    assert_entries(&carrier, &[JQ_TWO_ARCHIVE]);

    let manifest = format!(concat!(
        "schema=fadda-real-jq-settings-only-v1\nhead={head}\nrun={run}\nattempt={attempt}\n",
        "producer_registration={registration}\nproducer_boot_sha256={boot}\nproducer_uuid_sha256={uuid}\n",
        "archive_sha256={archive_sha}\narchive_bytes={archive_len}\napp_version={app_version}\n",
        "app_sha256={app_sha}\napp_bytes={app_bytes}\nconfig_sha256={settings_sha}\nconfig_bytes={settings_bytes}\n",
        "jq_notice_sha256={jq_notice}\nonig_notice_sha256={onig_notice}\nbinary_carried=false\n"
    ),
        head=head, run=run, attempt=attempt, registration=witness.registration,
        boot=witness.boot_sha, uuid=witness.uuid_sha, archive_sha=archive_sha, archive_len=archive_bytes.len(),
        app_version=JQ_RELEASE, app_sha=JQ_SHA256, app_bytes=JQ_SIZE,
        settings_sha=JQ_CONFIG_SHA, settings_bytes=JQ_CONFIG_BYTES.len(),
        jq_notice=jq.jq_notice_sha, onig_notice=jq.onig_notice_sha);
    assert!(manifest.len() as u64 <= JQ_TWO_LIMIT);
    let manifest_path = carrier.join(JQ_TWO_MANIFEST);
    write_new_fixture_file(&manifest_path, manifest.as_bytes());
    let manifest_bytes = read_bounded_regular(&manifest_path, &canonical_carrier, JQ_TWO_LIMIT);
    assert_eq!(manifest_bytes, manifest.as_bytes());
    let manifest_sha = sha256_hex(&manifest_bytes);
    assert_entries(&carrier, &[JQ_TWO_ARCHIVE, JQ_TWO_MANIFEST]);
    assert_entries(&sender, &[JQ_CONFIG]);
    assert_eq!(read_bounded_regular(&setting, &canonical_sender, 64), config);
    assert_eq!(fs::metadata(&setting).unwrap().modified().unwrap(), modified);
    require_public_jq_unchanged(&jq);
    println!("REAL_JQ_SETTINGS_PRODUCER_PASS registration={} boot_sha256={} uuid_sha256={} archive_sha256={} archive_bytes={} manifest_sha256={} app_sha256={} config_sha256={} jq_notice_sha256={} onig_notice_sha256={} config_bytes=34 files=1 binary_carried=false source_unchanged=true",
        witness.registration, witness.boot_sha, witness.uuid_sha, archive_sha, archive_bytes.len(), manifest_sha, JQ_SHA256, JQ_CONFIG_SHA, jq.jq_notice_sha, jq.onig_notice_sha);
}

struct JqSettingsExpected {
    head: String, run: String, attempt: String,
    producer: HostedBootWitness, receiver: HostedBootWitness,
    archive_sha: String, archive_bytes: u64, manifest_sha: String,
    artifact_id: String, producer_jq_notice_sha: String, producer_onig_notice_sha: String,
}

fn jq_settings_expected() -> JqSettingsExpected {
    let (head, run, attempt, receiver) = hosted_job_identity("consumer");
    assert_eq!(required_env("FADDA_PRODUCER_HEAD"), head);
    assert_eq!(required_env("FADDA_PRODUCER_RUN"), run);
    assert_eq!(required_env("FADDA_PRODUCER_ATTEMPT"), attempt);
    let producer = HostedBootWitness {
        registration: required_env("FADDA_PRODUCER_REGISTRATION").parse().unwrap(),
        boot_sha: required_env("FADDA_PRODUCER_BOOT_SHA"),
        uuid_sha: required_env("FADDA_PRODUCER_UUID_SHA"),
    };
    assert!(distinct_boot_witnesses(&producer, &receiver), "distinct platform registration AND independent boot AND UUID evidence required");
    let archive_sha = required_env("FADDA_PRODUCER_ARCHIVE_SHA");
    let manifest_sha = required_env("FADDA_PRODUCER_MANIFEST_SHA");
    for digest in [&archive_sha, &manifest_sha] { assert!(is_hex_digest(digest, 64)); }
    let archive_bytes = required_env("FADDA_PRODUCER_ARCHIVE_BYTES").parse::<u64>().unwrap();
    assert!(archive_bytes > 0 && archive_bytes <= JQ_TWO_LIMIT);
    let artifact_id = required_env("FADDA_PRODUCER_ARTIFACT");
    assert!(artifact_id.parse::<u64>().is_ok_and(|n| n > 0));
    assert_eq!(required_env("FADDA_PRODUCER_APP_SHA"), JQ_SHA256);
    assert_eq!(required_env("FADDA_PRODUCER_CONFIG_SHA"), JQ_CONFIG_SHA);
    let producer_jq_notice_sha = required_env("FADDA_PRODUCER_JQ_NOTICE_SHA");
    let producer_onig_notice_sha = required_env("FADDA_PRODUCER_ONIG_NOTICE_SHA");
    assert!(exact_jq_notice_digests(&producer_jq_notice_sha, &producer_onig_notice_sha));
    JqSettingsExpected { head, run, attempt, producer, receiver, archive_sha, archive_bytes, manifest_sha,
        artifact_id, producer_jq_notice_sha, producer_onig_notice_sha }
}

#[test]
#[ignore = "requires independent hosted Windows consumer before any artifact download"]
fn windows_hosted_real_jq_settings_prepare_consumer() {
    let (root, canonical_root) = owned_hosted_root(JQ_TWO_JOB_REF);
    let expected = jq_settings_expected();
    let jq = verify_independently_preinstalled_jq();
    let (carrier, _) = jq_two_child(&root, &canonical_root, &expected.run, &expected.attempt, "carrier", true);
    let (receiver, canonical_receiver) = jq_two_child(&root, &canonical_root, &expected.run, &expected.attempt, "receiver", true);
    let (home, _) = fresh_child(&receiver, &canonical_receiver, JQ_TWO_HOME);
    assert_entries(&carrier, &[]);
    assert_entries(&receiver, &[JQ_TWO_HOME]);
    assert_entries(&home, &[]);
    // Same receiver HOME path is empty before download; app is already exact
    // and must not provide the producer's synthetic startup function.
    require_jq_output(run_owned_jq(&jq.exe, &home, true), JQ_RELEASE);
    let missing = run_owned_jq(&jq.exe, &home, false);
    assert!(!missing.status.success() && missing.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("fadda_lab_pref"));
    assert_entries(&home, &[]);
    require_public_jq_unchanged(&jq);
    println!("REAL_JQ_SETTINGS_CONSUMER_READY receiver_registration={} producer_registration={} receiver_boot_sha256={} producer_boot_sha256={} receiver_uuid_sha256={} producer_uuid_sha256={} app_sha256={} jq_notice_sha256={} onig_notice_sha256={} distinct_evidence=true empty_home_before_download=true exact_app_preinstalled=true missing_function_control=true",
        expected.receiver.registration, expected.producer.registration,
        expected.receiver.boot_sha, expected.producer.boot_sha, expected.receiver.uuid_sha, expected.producer.uuid_sha,
        JQ_SHA256, jq.jq_notice_sha, jq.onig_notice_sha);
}

fn parse_jq_settings_manifest(bytes: &[u8]) -> std::collections::BTreeMap<&str, &str> {
    let text = std::str::from_utf8(bytes).unwrap();
    assert!(text.is_ascii() && text.ends_with('\n'));
    let mut fields = std::collections::BTreeMap::new();
    for line in text.lines() {
        let (key, value) = line.split_once('=').expect("strict settings manifest field");
        assert!(!value.is_empty() && fields.insert(key, value).is_none());
    }
    let keys = ["schema","head","run","attempt","producer_registration","producer_boot_sha256","producer_uuid_sha256",
        "archive_sha256","archive_bytes","app_version","app_sha256","app_bytes","config_sha256","config_bytes",
        "jq_notice_sha256","onig_notice_sha256","binary_carried"];
    assert_eq!(fields.len(), keys.len());
    assert!(keys.iter().all(|key| fields.contains_key(key)));
    fields
}

#[test]
#[ignore = "requires exact same-run settings-only artifact on independently verified hosted consumer"]
fn windows_hosted_real_jq_settings_consumer_launch() {
    let (root, canonical_root) = owned_hosted_root(JQ_TWO_JOB_REF);
    let expected = jq_settings_expected();
    // Re-admit exact independent public app after download, before any restore or launch.
    let jq = verify_independently_preinstalled_jq();
    let (carrier, canonical_carrier) = jq_two_child(&root, &canonical_root, &expected.run, &expected.attempt, "carrier", false);
    let (receiver, canonical_receiver) = jq_two_child(&root, &canonical_root, &expected.run, &expected.attempt, "receiver", false);
    let (home, canonical_home) = jq_exact_child(&receiver, &canonical_receiver, JQ_TWO_HOME);
    assert_entries(&receiver, &[JQ_TWO_HOME]);
    assert_entries(&home, &[]);
    assert_entries(&carrier, &[JQ_TWO_ARCHIVE, JQ_TWO_MANIFEST]);
    let manifest = read_bounded_regular(&carrier.join(JQ_TWO_MANIFEST), &canonical_carrier, JQ_TWO_LIMIT);
    assert_eq!(sha256_hex(&manifest), expected.manifest_sha);
    let f = parse_jq_settings_manifest(&manifest);
    assert_eq!(f["schema"], "fadda-real-jq-settings-only-v1");
    assert_eq!(f["head"], expected.head);
    assert_eq!(f["run"], expected.run);
    assert_eq!(f["attempt"], expected.attempt);
    assert_eq!(f["producer_registration"].parse::<u64>().unwrap(), expected.producer.registration);
    assert_eq!(f["producer_boot_sha256"], expected.producer.boot_sha);
    assert_eq!(f["producer_uuid_sha256"], expected.producer.uuid_sha);
    assert_eq!(f["archive_sha256"], expected.archive_sha);
    assert_eq!(f["archive_bytes"].parse::<u64>().unwrap(), expected.archive_bytes);
    assert_eq!(f["app_version"], JQ_RELEASE);
    assert_eq!(f["app_sha256"], JQ_SHA256);
    assert_eq!(f["app_bytes"].parse::<u64>().unwrap(), JQ_SIZE);
    assert_eq!(f["config_sha256"], JQ_CONFIG_SHA);
    assert_eq!(f["config_bytes"].parse::<u64>().unwrap(), JQ_CONFIG_BYTES.len() as u64);
    assert_eq!(f["jq_notice_sha256"], expected.producer_jq_notice_sha);
    assert_eq!(f["onig_notice_sha256"], expected.producer_onig_notice_sha);
    assert_eq!(f["binary_carried"], "false");

    let archive_path = carrier.join(JQ_TWO_ARCHIVE);
    let archive = read_bounded_regular(&archive_path, &canonical_carrier, JQ_TWO_LIMIT);
    assert_eq!(archive.len() as u64, expected.archive_bytes);
    assert_eq!(sha256_hex(&archive), expected.archive_sha);
    let header = inspect_backup_archive(&archive_path).unwrap();
    assert_eq!(header.entry_count, 1);
    assert_eq!(header.label, JQ_TWO_LABEL);
    assert_entries(&home, &[]);
    let restored = restore_backup_archive(&archive_path, &receiver).unwrap();
    assert_eq!((restored.files_processed, restored.total_bytes), (1, JQ_CONFIG_BYTES.len() as u64));
    assert_entries(&receiver, &[JQ_TWO_HOME]);
    assert_entries(&home, &[JQ_CONFIG]);
    let config = read_bounded_regular(&home.join(JQ_CONFIG), &canonical_home, 64);
    assert_eq!(config.as_slice(), JQ_CONFIG_BYTES);
    assert_eq!(sha256_hex(&config), JQ_CONFIG_SHA);
    require_jq_output(run_owned_jq(&jq.exe, &home, true), JQ_RELEASE);
    require_jq_output(run_owned_jq(&jq.exe, &home, false), JQ_EXPECTED);
    require_public_jq_unchanged(&jq);
    assert_entries(&home, &[JQ_CONFIG]);
    assert_eq!(read_bounded_regular(&home.join(JQ_CONFIG), &canonical_home, 64), config);
    assert_eq!(read_bounded_regular(&archive_path, &canonical_carrier, JQ_TWO_LIMIT), archive);
    assert_eq!(read_bounded_regular(&carrier.join(JQ_TWO_MANIFEST), &canonical_carrier, JQ_TWO_LIMIT), manifest);
    assert_entries(&carrier, &[JQ_TWO_ARCHIVE, JQ_TWO_MANIFEST]);
    println!("REAL_JQ_SETTINGS_CONSUMER_PASS artifact_id={} receiver_registration={} producer_registration={} receiver_boot_sha256={} producer_boot_sha256={} receiver_uuid_sha256={} producer_uuid_sha256={} distinct_evidence=true archive_sha256={} files=1 logical_bytes=34 app_sha256={} config_sha256={} jq_notice_sha256={} onig_notice_sha256={} empty_home_before_restore=true receiver_digest_match=true receiver_launch=true expected_startup_function=true binary_carried=false preinstalled_app_unchanged=true app_installation=not_performed activation=not_verified",
        expected.artifact_id, expected.receiver.registration, expected.producer.registration,
        expected.receiver.boot_sha, expected.producer.boot_sha, expected.receiver.uuid_sha, expected.producer.uuid_sha,
        expected.archive_sha, JQ_SHA256, JQ_CONFIG_SHA, jq.jq_notice_sha, jq.onig_notice_sha);
}
