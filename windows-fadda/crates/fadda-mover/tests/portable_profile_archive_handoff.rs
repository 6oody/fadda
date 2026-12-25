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


// Distinct hosted job fixture: only the synthetic archive and its digest manifest
// travel through the same-run GitHub Actions artifact. Neither job accepts an
// arbitrary carrier path. No real app/user/profile or LAN is involved.
const TWO_JOB_REF: &str = "refs/heads/dot/fadda-portable-app-boot-witness-review-20261225";
const TWO_JOB_ARCHIVE: &str = "portable-app.faddabak";
const TWO_JOB_MANIFEST: &str = "manifest.txt";
const TWO_JOB_LABEL: &str = "برنامج محمول صناعي بين بيئتين";
const TWO_JOB_MANIFEST_LIMIT: u64 = 4096;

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

fn two_job_carrier(
    owned_root: &Path,
    canonical_root: &Path,
    run: &str,
    attempt: &str,
    create: bool,
) -> (PathBuf, PathBuf) {
    let temp = owned_root.parent().unwrap();
    let canonical_temp = canonical_root.parent().unwrap();
    let name = format!("fadda-portable-two-job-carrier-{run}-{attempt}");
    if create {
        fresh_child(temp, canonical_temp, &name)
    } else {
        let carrier = temp.join(name);
        ordinary_dir(&carrier);
        let canonical = fs::canonicalize(&carrier).unwrap();
        assert_eq!(canonical.parent(), Some(canonical_temp));
        (carrier, canonical)
    }
}

fn compile_two_job_synthetic_app(build: &Path, canonical_build: &Path) -> Vec<u8> {
    assert_eq!(required_env("RUSTUP_TOOLCHAIN"), "1.100.1-x86_64-pc-windows-msvc");
    assert_entries(build, &[]);
    write_new_fixture_file(&build.join("fixture-app.rs"), include_bytes!("fixtures/portable_fixture_app.rs"));
    let compile = std::process::Command::new("rustc")
        .current_dir(build)
        .args([
            "--edition=2021",
            "--crate-name", "fadda_portable_fixture_app",
            "--target", "x86_64-pc-windows-msvc",
            "-C", "opt-level=1",
            "-o", APP_EXE,
            "fixture-app.rs",
        ])
        .output()
        .expect("compile pinned synthetic app on producer only");
    assert!(compile.status.success(), "synthetic fixture compilation failed: {}", String::from_utf8_lossy(&compile.stderr));
    let exe = build.join(APP_EXE);
    let bytes = read_bounded_regular(&exe, canonical_build, APP_EXE_LIMIT);
    assert!(!bytes.is_empty());
    assert!(!build.join(APP_SETTINGS).exists());
    let control = run_owned_fixture_app(&exe, build);
    assert_eq!(control.status.code(), Some(2));
    assert!(control.stdout.is_empty());
    assert_eq!(
        String::from_utf8(control.stderr).unwrap().trim_end_matches(&['\r', '\n'][..]),
        "PORTABLE_FIXTURE_SETTINGS_UNAVAILABLE"
    );
    bytes
}

#[test]
#[ignore = "requires independent GitHub-hosted Windows producer job"]
fn windows_hosted_boot_witness_portable_app_producer() {
    let (root, canonical_root) = owned_hosted_root(TWO_JOB_REF);
    let (head, run, attempt, witness) = hosted_job_identity("producer");
    let (build, canonical_build) = fresh_child(&root, &canonical_root, "build");
    let (sender, canonical_sender) = fresh_child(&root, &canonical_root, "sender");
    let (carrier, canonical_carrier) = two_job_carrier(&root, &canonical_root, &run, &attempt, true);
    assert_entries(&carrier, &[]);

    let app = compile_two_job_synthetic_app(&build, &canonical_build);
    let sender_exe = sender.join(APP_EXE);
    let sender_setting = sender.join(APP_SETTINGS);
    write_new_fixture_file(&sender_exe, &app);
    write_new_fixture_file(&sender_setting, APP_SETTING_BYTES);
    assert_entries(&sender, &[APP_EXE, APP_SETTINGS]);
    let exe_before = read_bounded_regular(&sender_exe, &canonical_sender, APP_EXE_LIMIT);
    let setting_before = read_bounded_regular(&sender_setting, &canonical_sender, 64);
    assert_eq!(exe_before, app);
    assert_eq!(setting_before.as_slice(), APP_SETTING_BYTES);
    let exe_modified = fs::metadata(&sender_exe).unwrap().modified().unwrap();
    let setting_modified = fs::metadata(&sender_setting).unwrap().modified().unwrap();
    let exe_sha = sha256_hex(&exe_before);
    let setting_sha = sha256_hex(&setting_before);
    let logical_bytes = (exe_before.len() + setting_before.len()) as u64;

    let archive = carrier.join(TWO_JOB_ARCHIVE);
    let created = create_backup_archive(&[("PortableApp".into(), sender.clone())], &archive, TWO_JOB_LABEL).unwrap();
    assert_eq!((created.files_processed, created.total_bytes), (2, logical_bytes));
    let header = inspect_backup_archive(&archive).unwrap();
    assert_eq!(header.entry_count, 2);
    assert_eq!(header.label, TWO_JOB_LABEL);
    let archive_bytes = read_bounded_regular(&archive, &canonical_carrier, APP_ARCHIVE_LIMIT);
    let archive_sha = sha256_hex(&archive_bytes);
    assert_entries(&carrier, &[TWO_JOB_ARCHIVE]);

    let manifest = format!(
        concat!(
            "schema=fadda-synthetic-portable-app-boot-witness-v1\nhead={head}\nrun={run}\nattempt={attempt}\n",
            "producer_registration={registration}\nproducer_boot_sha256={boot_sha}\nproducer_uuid_sha256={uuid_sha}\narchive_sha256={archive_sha}\narchive_bytes={}\n",
            "exe_sha256={exe_sha}\nexe_bytes={}\nsettings_sha256={setting_sha}\nsettings_bytes={}\nlogical_bytes={logical_bytes}\n"
        ),
        archive_bytes.len(), exe_before.len(), setting_before.len(),
        head = head, run = run, attempt = attempt, registration = witness.registration,
        boot_sha = witness.boot_sha, uuid_sha = witness.uuid_sha,
        archive_sha = archive_sha, exe_sha = exe_sha, setting_sha = setting_sha,
        logical_bytes = logical_bytes,
    );
    assert!(manifest.len() as u64 <= TWO_JOB_MANIFEST_LIMIT);
    let manifest_path = carrier.join(TWO_JOB_MANIFEST);
    write_new_fixture_file(&manifest_path, manifest.as_bytes());
    let manifest_bytes = read_bounded_regular(&manifest_path, &canonical_carrier, TWO_JOB_MANIFEST_LIMIT);
    assert_eq!(manifest_bytes, manifest.as_bytes());
    let manifest_sha = sha256_hex(&manifest_bytes);
    assert_entries(&carrier, &[TWO_JOB_ARCHIVE, TWO_JOB_MANIFEST]);

    assert_entries(&sender, &[APP_EXE, APP_SETTINGS]);
    assert_eq!(read_bounded_regular(&sender_exe, &canonical_sender, APP_EXE_LIMIT), exe_before);
    assert_eq!(read_bounded_regular(&sender_setting, &canonical_sender, 64), setting_before);
    assert_eq!(fs::metadata(&sender_exe).unwrap().modified().unwrap(), exe_modified);
    assert_eq!(fs::metadata(&sender_setting).unwrap().modified().unwrap(), setting_modified);

    println!("PORTABLE_BOOT_WITNESS_PRODUCER_PASS registration={} boot_sha256={} uuid_sha256={} archive_sha256={archive_sha} archive_bytes={} manifest_sha256={manifest_sha} exe_sha256={exe_sha} settings_sha256={setting_sha} source_unchanged=true synthetic_only=true", witness.registration, witness.boot_sha, witness.uuid_sha, archive_bytes.len());
}

struct ProducerExpectations {
    head: String,
    run: String,
    attempt: String,
    producer_witness: HostedBootWitness,
    receiver_witness: HostedBootWitness,
    archive_sha: String,
    archive_bytes: u64,
    manifest_sha: String,
    artifact_id: String,
}

fn producer_expectations() -> ProducerExpectations {
    let (head, run, attempt, receiver_witness) = hosted_job_identity("consumer");
    assert_eq!(required_env("FADDA_PRODUCER_HEAD"), head);
    assert_eq!(required_env("FADDA_PRODUCER_RUN"), run);
    assert_eq!(required_env("FADDA_PRODUCER_ATTEMPT"), attempt);
    let producer_witness = HostedBootWitness {
        registration: required_env("FADDA_PRODUCER_REGISTRATION").parse::<u64>().unwrap(),
        boot_sha: required_env("FADDA_PRODUCER_BOOT_SHA"),
        uuid_sha: required_env("FADDA_PRODUCER_UUID_SHA"),
    };
    let archive_sha = required_env("FADDA_PRODUCER_ARCHIVE_SHA");
    let manifest_sha = required_env("FADDA_PRODUCER_MANIFEST_SHA");
    for digest in [&archive_sha, &manifest_sha] {
        assert!(is_hex_digest(digest, 64));
    }
    assert!(distinct_boot_witnesses(&producer_witness, &receiver_witness),
        "distinct platform registration AND independent boot AND UUID evidence required");
    let artifact_id = required_env("FADDA_PRODUCER_ARTIFACT");
    assert!(artifact_id.parse::<u64>().is_ok_and(|n| n > 0));
    let archive_bytes = required_env("FADDA_PRODUCER_ARCHIVE_BYTES").parse::<u64>().unwrap();
    assert!(archive_bytes > 0 && archive_bytes <= APP_ARCHIVE_LIMIT);
    ProducerExpectations {
        head, run, attempt, producer_witness, receiver_witness,
        archive_sha, archive_bytes, manifest_sha, artifact_id,
    }
}

#[test]
#[ignore = "requires independent GitHub-hosted Windows consumer job before download"]
fn windows_hosted_boot_witness_portable_app_prepare_consumer() {
    let (root, canonical_root) = owned_hosted_root(TWO_JOB_REF);
    let expected = producer_expectations();
    let (carrier, _) = two_job_carrier(&root, &canonical_root, &expected.run, &expected.attempt, true);
    assert_entries(&carrier, &[]);
    println!(
        "PORTABLE_BOOT_WITNESS_CONSUMER_CARRIER_READY receiver_registration={} producer_registration={} receiver_boot_sha256={} producer_boot_sha256={} receiver_uuid_sha256={} producer_uuid_sha256={} distinct_evidence=true",
        expected.receiver_witness.registration, expected.producer_witness.registration,
        expected.receiver_witness.boot_sha, expected.producer_witness.boot_sha,
        expected.receiver_witness.uuid_sha, expected.producer_witness.uuid_sha
    );
}

fn parse_two_job_manifest(bytes: &[u8]) -> std::collections::BTreeMap<&str, &str> {
    let text = std::str::from_utf8(bytes).unwrap();
    assert!(text.is_ascii() && text.ends_with('\n'));
    let mut fields = std::collections::BTreeMap::new();
    for line in text.lines() {
        let (key, value) = line.split_once('=').expect("strict manifest field");
        assert!(!value.is_empty());
        assert!(fields.insert(key, value).is_none());
    }
    let keys = [
        "schema", "head", "run", "attempt", "producer_registration",
        "producer_boot_sha256", "producer_uuid_sha256", "archive_sha256", "archive_bytes",
        "exe_sha256", "exe_bytes", "settings_sha256", "settings_bytes", "logical_bytes",
    ];
    assert_eq!(fields.len(), keys.len());
    assert!(keys.iter().all(|key| fields.contains_key(key)));
    fields
}

#[test]
#[ignore = "requires independent GitHub-hosted Windows consumer and exact same-run producer artifact"]
fn windows_hosted_boot_witness_portable_app_consumer_launch() {
    let (root, canonical_root) = owned_hosted_root(TWO_JOB_REF);
    let expected = producer_expectations();
    let (carrier, canonical_carrier) = two_job_carrier(&root, &canonical_root, &expected.run, &expected.attempt, false);
    assert_entries(&carrier, &[TWO_JOB_ARCHIVE, TWO_JOB_MANIFEST]);
    let manifest_bytes = read_bounded_regular(&carrier.join(TWO_JOB_MANIFEST), &canonical_carrier, TWO_JOB_MANIFEST_LIMIT);
    // The expected manifest and raw archive digests arrived via independent
    // producer job outputs, not from the downloaded manifest itself.
    assert_eq!(sha256_hex(&manifest_bytes), expected.manifest_sha);
    let fields = parse_two_job_manifest(&manifest_bytes);
    assert_eq!(fields["schema"], "fadda-synthetic-portable-app-boot-witness-v1");
    assert_eq!(fields["head"], expected.head);
    assert_eq!(fields["run"], expected.run);
    assert_eq!(fields["attempt"], expected.attempt);
    assert_eq!(fields["producer_registration"].parse::<u64>().unwrap(), expected.producer_witness.registration);
    assert_eq!(fields["producer_boot_sha256"], expected.producer_witness.boot_sha);
    assert_eq!(fields["producer_uuid_sha256"], expected.producer_witness.uuid_sha);
    assert_eq!(fields["archive_sha256"], expected.archive_sha);
    assert_eq!(fields["archive_bytes"].parse::<u64>().unwrap(), expected.archive_bytes);
    assert!(is_hex_digest(fields["exe_sha256"], 64) && is_hex_digest(fields["settings_sha256"], 64));
    let exe_len = fields["exe_bytes"].parse::<u64>().unwrap();
    let setting_len = fields["settings_bytes"].parse::<u64>().unwrap();
    assert!(exe_len > 0 && exe_len <= APP_EXE_LIMIT);
    assert_eq!(setting_len, APP_SETTING_BYTES.len() as u64);
    let logical_bytes = fields["logical_bytes"].parse::<u64>().unwrap();
    assert_eq!(logical_bytes, exe_len + setting_len);

    let archive = carrier.join(TWO_JOB_ARCHIVE);
    let archive_before = read_bounded_regular(&archive, &canonical_carrier, APP_ARCHIVE_LIMIT);
    assert_eq!(archive_before.len() as u64, expected.archive_bytes);
    assert_eq!(sha256_hex(&archive_before), expected.archive_sha);
    let header = inspect_backup_archive(&archive).unwrap();
    assert_eq!(header.entry_count, 2);
    assert_eq!(header.label, TWO_JOB_LABEL);

    // Newly created destination on independently identified receiver VM.
    // No app/setting was compiled, copied, or installed here before restoration.
    let (receiver, canonical_receiver) = fresh_child(&root, &canonical_root, "receiver");
    assert_entries(&receiver, &[]);
    let restored = restore_backup_archive(&archive, &receiver).unwrap();
    assert_eq!((restored.files_processed, restored.total_bytes), (2, logical_bytes));
    assert_entries(&receiver, &["PortableApp"]);
    let app_dir = receiver.join("PortableApp");
    ordinary_dir(&app_dir);
    let canonical_app_dir = fs::canonicalize(&app_dir).unwrap();
    assert_eq!(canonical_app_dir.parent(), Some(canonical_receiver.as_path()));
    assert_entries(&app_dir, &[APP_EXE, APP_SETTINGS]);
    let exe = app_dir.join(APP_EXE);
    let setting = app_dir.join(APP_SETTINGS);
    let exe_bytes = read_bounded_regular(&exe, &canonical_app_dir, APP_EXE_LIMIT);
    let settings_bytes = read_bounded_regular(&setting, &canonical_app_dir, 64);
    assert_eq!(exe_bytes.len() as u64, exe_len);
    assert_eq!(sha256_hex(&exe_bytes), fields["exe_sha256"]);
    assert_eq!(settings_bytes.as_slice(), APP_SETTING_BYTES);
    assert_eq!(sha256_hex(&settings_bytes), fields["settings_sha256"]);
    // Launch only independently digest-checked producer-built synthetic byte artifact.
    let launch = run_owned_fixture_app(&exe, &app_dir);
    assert!(launch.status.success() && launch.stderr.is_empty());
    assert_eq!(
        String::from_utf8(launch.stdout).unwrap().trim_end_matches(&['\r', '\n'][..]),
        APP_EXPECTED
    );
    assert_entries(&app_dir, &[APP_EXE, APP_SETTINGS]);
    assert_eq!(read_bounded_regular(&exe, &canonical_app_dir, APP_EXE_LIMIT), exe_bytes);
    assert_eq!(read_bounded_regular(&setting, &canonical_app_dir, 64), settings_bytes);
    assert_eq!(read_bounded_regular(&archive, &canonical_carrier, APP_ARCHIVE_LIMIT), archive_before);
    assert_eq!(read_bounded_regular(&carrier.join(TWO_JOB_MANIFEST), &canonical_carrier, TWO_JOB_MANIFEST_LIMIT), manifest_bytes);
    assert_entries(&carrier, &[TWO_JOB_ARCHIVE, TWO_JOB_MANIFEST]);
    println!("PORTABLE_BOOT_WITNESS_CONSUMER_PASS artifact_id={} receiver_registration={} producer_registration={} receiver_boot_sha256={} producer_boot_sha256={} receiver_uuid_sha256={} producer_uuid_sha256={} distinct_evidence=true archive_sha256={} files=2 logical_bytes={logical_bytes} exe_sha256={} settings_sha256={} receiver_empty_before=true receiver_digest_match=true receiver_launch=true expected_setting=uppercase_true synthetic_only=true app_installation=not_performed activation=not_verified",
        expected.artifact_id, expected.receiver_witness.registration, expected.producer_witness.registration,
        expected.receiver_witness.boot_sha, expected.producer_witness.boot_sha,
        expected.receiver_witness.uuid_sha, expected.producer_witness.uuid_sha,
        expected.archive_sha, fields["exe_sha256"], fields["settings_sha256"]);
}
