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
