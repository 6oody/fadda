//! Windows hosted QA only: one own fixed synthetic SQLite init file, not
//! executable migration. Both jobs independently provision the exact vendor
//! package; no vendor code/notice bytes in the carrier, no user profile.
#![cfg(windows)]
use fadda_core::crypto::sha256_hex;
use fadda_mover::{create_backup_archive, inspect_backup_archive, restore_backup_archive};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
const REPARSE_POINT: u32 = 0x400;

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

fn write_new_fixture_file(path: &Path, bytes: &[u8]) {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path).unwrap();
    file.write_all(bytes).unwrap();
}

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




const TWO_REF: &str = "refs/heads/dot/fadda-sqlite-settings-two-job-review-20261225";
const ARCHIVE: &str = "sqlite-settings.faddabak";
const MANIFEST: &str = "manifest.txt";
const LABEL: &str = "إعداد SQLite تجريبي فقط";
const HOME_LEAF: &str = "PortableSqliteSettings";
const CONFIG: &str = "fixture-sqlite-init";
const CONFIG_BYTES: &[u8] = b".safe\n.headers on\n.mode csv\n";
const CONFIG_SHA: &str = "8d2d694d7200a05e0ea63d9ce099d7e63248128dd6367529f2f6186f997a1819";
const ZIP: &str = "sqlite-tools-win-x64-3550000.zip";
const ZIP_SIZE: u64 = 4_676_892;
const ZIP_SHA3: &str = "44f171f4e6a60b71f07863c30047862cf0a0d0dc980e9db2c11bb14ed447d890";
const ZIP_SHA: &str = "dc37d68b0009281e489531dbd76b078161e5d002a08056ec4f79e6e31542ebfe";
const EXE: &str = "sqlite3.exe";
const EXE_SIZE: u64 = 4_392_960;
const EXE_SHA: &str = "12fcfacba589ec810d824688074c7b5065e0f117378fc5a50a3816a9dc158b18";
const SOURCE_ID: &str = "2026-12-07 14:18:39 c63252be05c68d554991a6c822b67595ea358916c16f2c27d1c611000e56a985";
const LIMIT: u64 = 4096;
const QUERY: &str = "SELECT 42 AS fadda_value;";

#[test]
fn sqlite_settings_only_exact_declaration() {
    assert_eq!(CONFIG_BYTES.len(), 28);
    assert_eq!(sha256_hex(CONFIG_BYTES), CONFIG_SHA);
    assert!(CONFIG_BYTES.starts_with(b".safe\n"));
    assert_eq!(sha256_hex(QUERY.as_bytes()), "a65e6bc6f6a2b3cd6582441c6c4160f6c97ea80f96ad3e63b9226cdfb30fc771");
    assert_eq!(sha256_hex(b"42\n"), "084c799cd551dd1d8d5c5f9a5d593b2e931f5e36122ee5c793c1d08a19839cc0");
    assert_eq!(sha256_hex(b"fadda_value\n42\n"), "e8bc559d0712850931df7c77d83dd6bac291bb13b113d5e84fdb4a2cb6b9cecd");
    let mut wrong = CONFIG_BYTES.to_vec();
    wrong[0] ^= 1;
    assert_ne!(sha256_hex(&wrong), CONFIG_SHA);
    assert!(is_hex_digest(ZIP_SHA,64) && is_hex_digest(ZIP_SHA3,64) && is_hex_digest(EXE_SHA,64));
    assert_ne!(ZIP_SHA, EXE_SHA);
    assert_eq!(parse_manifest(b"schema=x\nschema=y\n"), None);
    assert_eq!(parse_manifest(b"not-a-field\n"), None);
    assert_eq!(parse_manifest(b"schema=x"), None);
}

fn ordinary_child(parent: &Path, canonical_parent: &Path, name: &str) -> (PathBuf, PathBuf) {
    let path = parent.join(name);
    ordinary_dir(&path);
    let canonical = fs::canonicalize(&path).unwrap();
    assert_eq!(canonical.parent(), Some(canonical_parent));
    (path, canonical)
}

struct VerifiedSqlite {
    exe: PathBuf, canonical_app: PathBuf, vendor: PathBuf, canonical_vendor: PathBuf,
    app_modified: SystemTime, zip_modified: SystemTime,
}

fn verify_independent_vendor() -> VerifiedSqlite {
    assert_eq!(required_env("FADDA_SQLITE_LOCAL_ADMITTED"), "exact-vendor-3.55.0-local-only");
    // The exact branch's preceding bounded PowerShell gate separately checked
    // PATH/public absence, publisher SHA3+SHA256, member, PE and source version.
    // Re-admit only that newly owned path; vendor files cannot enter carrier.
    let temp = PathBuf::from(required_env("RUNNER_TEMP"));
    let vendor = PathBuf::from(required_env("FADDA_SQLITE_LOCAL_ROOT"));
    assert_eq!(vendor.parent(), Some(temp.as_path()));
    let prefix = format!("fadda-sqlite-settings-vendor-{}-{}-",
        required_env("GITHUB_RUN_ID"),required_env("GITHUB_RUN_ATTEMPT"));
    let leaf = vendor.file_name().unwrap().to_str().unwrap();
    assert!(leaf.strip_prefix(&prefix).is_some_and(|s| is_hex_digest(s,32)));
    let canonical_temp = fs::canonicalize(&temp).unwrap();
    let (checked_vendor, canonical_vendor) = ordinary_child(&temp, &canonical_temp, leaf);
    assert_eq!(checked_vendor, vendor);
    assert_entries(&vendor, &[ZIP,"app","home","scratch"]);
    let (app, canonical_app) = ordinary_child(&vendor, &canonical_vendor, "app");
    let (version_home, _) = ordinary_child(&vendor, &canonical_vendor, "home");
    let (version_scratch, _) = ordinary_child(&vendor, &canonical_vendor, "scratch");
    assert_entries(&app, &[EXE]);
    assert_entries(&version_home, &[]);
    assert_entries(&version_scratch, &[]);
    let exe = app.join(EXE);
    let bytes = read_bounded_regular(&exe, &canonical_app, EXE_SIZE);
    assert_eq!(bytes.len() as u64, EXE_SIZE);
    assert_eq!(sha256_hex(&bytes), EXE_SHA);
    let zip_path = vendor.join(ZIP);
    let zip = read_bounded_regular(&zip_path, &canonical_vendor, ZIP_SIZE);
    assert_eq!(zip.len() as u64, ZIP_SIZE);
    assert_eq!(sha256_hex(&zip), ZIP_SHA);
    VerifiedSqlite {
        exe, canonical_app, vendor, canonical_vendor,
        app_modified: fs::metadata(app.join(EXE)).unwrap().modified().unwrap(),
        zip_modified: fs::metadata(zip_path).unwrap().modified().unwrap(),
    }
}

fn require_vendor_unchanged(sqlite: &VerifiedSqlite) {
    let app = read_bounded_regular(&sqlite.exe, &sqlite.canonical_app, EXE_SIZE);
    let zip_path = sqlite.vendor.join(ZIP);
    let zip = read_bounded_regular(&zip_path, &sqlite.canonical_vendor, ZIP_SIZE);
    assert_eq!((app.len() as u64,sha256_hex(&app)),(EXE_SIZE,EXE_SHA.to_owned()));
    assert_eq!((zip.len() as u64,sha256_hex(&zip)),(ZIP_SIZE,ZIP_SHA.to_owned()));
    assert_eq!(fs::metadata(&sqlite.exe).unwrap().modified().unwrap(),sqlite.app_modified);
    assert_eq!(fs::metadata(&zip_path).unwrap().modified().unwrap(),sqlite.zip_modified);
    assert_entries(&sqlite.vendor,&[ZIP,"app","home","scratch"]);
    assert_entries(sqlite.exe.parent().unwrap(),&[EXE]);
    assert_entries(&sqlite.vendor.join("home"),&[]);
    assert_entries(&sqlite.vendor.join("scratch"),&[]);
}

fn bounded_read(pipe: impl Read) -> Vec<u8> {
    let mut output = Vec::new();
    pipe.take(4097).read_to_end(&mut output).unwrap();
    assert!(output.len() <= 4096, "fixed local SQLite output exceeded budget");
    output
}

fn invoke_fixed_sqlite(sqlite: &VerifiedSqlite, root: &Path, canonical_root: &Path,
    config: Option<(&Path,&Path)>) {
    let (runtime, canonical_runtime) = fresh_child(root, canonical_root, "runtime");
    let (home, _) = fresh_child(&runtime,&canonical_runtime,"home");
    let (scratch, _) = fresh_child(&runtime,&canonical_runtime,"scratch");
    let sys = PathBuf::from(required_env("SystemRoot"));
    assert!(sys.to_str().unwrap().eq_ignore_ascii_case(r"C:\Windows"));
    let mut cmd = Command::new(&sqlite.exe);
    cmd.env_clear().env("SystemRoot",&sys).env("WINDIR",&sys).env("PATH",sys.join("System32"))
        .env("HOME",&home).env("USERPROFILE",&home).env("APPDATA",&home)
        .env("LOCALAPPDATA",&home).env("XDG_CONFIG_HOME",&home)
        .env("TEMP",&scratch).env("TMP",&scratch).current_dir(&home)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let expected = if let Some((path,canonical_parent)) = config {
        assert_eq!(path.file_name().unwrap(), CONFIG);
        let config_bytes = read_bounded_regular(path,canonical_parent,64);
        assert_eq!(config_bytes, CONFIG_BYTES);
        assert_eq!(sha256_hex(&config_bytes),CONFIG_SHA);
        // -safe CLI disables -init. This exact own init starts with .safe
        // before the two preference settings; explicit -init avoids defaults.
        cmd.args(["-batch","-bail","-init"]).arg(path);
        "fadda_value\n42\n"
    } else {
        // No init at all; -safe disables even the default profile lookup.
        cmd.args(["-safe","-batch","-bail"]);
        "42\n"
    };
    cmd.args([":memory:",QUERY]);
    let mut child = cmd.spawn().expect("exact owned SQLite fixed SELECT launch");
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let out_thread = std::thread::spawn(move || bounded_read(stdout));
    let err_thread = std::thread::spawn(move || bounded_read(stderr));
    let deadline = Instant::now()+Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() { break status; }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("fixed local SQLite query exceeded 10 seconds");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let out = out_thread.join().unwrap();
    let err = err_thread.join().unwrap();
    assert!(status.success() && err.is_empty(),"fixed owned SQLite command failed");
    let out_text = String::from_utf8(out).unwrap().replace("\r\n","\n");
    assert_eq!(out_text,expected);
    assert_entries(&runtime,&["home","scratch"]);
    assert_entries(&home,&[]);
    assert_entries(&scratch,&[]);
    require_vendor_unchanged(sqlite);
}

fn two_child(owned_root: &Path, canonical_root: &Path, run: &str, attempt: &str,
    kind: &str, create: bool) -> (PathBuf,PathBuf) {
    assert!(matches!(kind,"carrier"|"receiver"));
    let temp = owned_root.parent().unwrap();
    let canonical_temp = canonical_root.parent().unwrap();
    let name = format!("fadda-real-sqlite-settings-{kind}-{run}-{attempt}");
    if create { fresh_child(temp,canonical_temp,&name) }
    else { ordinary_child(temp,canonical_temp,&name) }
}

#[test]
#[ignore = "requires exact independently provisioned standard hosted Windows producer"]
fn windows_hosted_real_sqlite_settings_producer() {
    let (root, canonical_root) = owned_hosted_root(TWO_REF);
    let (head, run, attempt, witness) = hosted_job_identity("producer");
    let sqlite = verify_independent_vendor();
    let (sender, canonical_sender) = fresh_child(&root,&canonical_root,"producer-settings");
    let (carrier, canonical_carrier) = two_child(&root,&canonical_root,&run,&attempt,"carrier",true);
    assert_entries(&sender,&[]); assert_entries(&carrier,&[]);
    let setting = sender.join(CONFIG);
    write_new_fixture_file(&setting,CONFIG_BYTES);
    assert_entries(&sender,&[CONFIG]);
    let config = read_bounded_regular(&setting,&canonical_sender,64);
    assert_eq!(config,CONFIG_BYTES);
    assert_eq!(sha256_hex(&config),CONFIG_SHA);
    let modified = fs::metadata(&setting).unwrap().modified().unwrap();
    invoke_fixed_sqlite(&sqlite,&root,&canonical_root,Some((&setting,&canonical_sender)));
    assert_entries(&sender,&[CONFIG]);

    let archive = carrier.join(ARCHIVE);
    let created = create_backup_archive(&[(HOME_LEAF.into(),sender.clone())],&archive,LABEL).unwrap();
    assert_eq!((created.files_processed,created.total_bytes),(1,28));
    let summary = inspect_backup_archive(&archive).unwrap();
    assert_eq!((summary.entry_count,summary.label.as_str()),(1,LABEL));
    let archive_bytes = read_bounded_regular(&archive,&canonical_carrier,LIMIT);
    let archive_sha = sha256_hex(&archive_bytes);
    assert_entries(&carrier,&[ARCHIVE]);

    // A producer-side independently owned restore before upload proves that
    // the carrier contains precisely the declared synthetic file.
    let (verify_dir, canonical_verify_dir) = fresh_child(&root,&canonical_root,"verify-only");
    let check = restore_backup_archive(&archive,&verify_dir).unwrap();
    assert_eq!((check.files_processed,check.total_bytes),(1,28));
    assert_entries(&verify_dir,&[HOME_LEAF]);
    let (verified_home,canonical_verified_home) = ordinary_child(&verify_dir,&canonical_verify_dir,HOME_LEAF);
    assert_entries(&verified_home,&[CONFIG]);
    assert_eq!(read_bounded_regular(&verified_home.join(CONFIG),&canonical_verified_home,64),CONFIG_BYTES);
    assert_eq!(read_bounded_regular(&archive,&canonical_carrier,LIMIT),archive_bytes);

    let manifest = format!(concat!(
        "schema=fadda-real-sqlite-settings-only-v1\nhead={head}\nrun={run}\nattempt={attempt}\n",
        "producer_registration={registration}\nproducer_boot_sha256={boot}\nproducer_uuid_sha256={uuid}\n",
        "archive_sha256={archive_sha}\narchive_bytes={archive_len}\napp_version=3.55.0\n",
        "app_source_id={source}\napp_sha256={app_sha}\napp_bytes={app_bytes}\n",
        "zip_sha3_256={zip_sha3}\nzip_sha256={zip_sha}\nzip_bytes={zip_bytes}\n",
        "config_sha256={config_sha}\nconfig_bytes=28\n",
        "binary_carried=false\nindependent_vendor_needed=true\n"
    ), head=head,run=run,attempt=attempt,registration=witness.registration,
        boot=witness.boot_sha,uuid=witness.uuid_sha,archive_sha=archive_sha,archive_len=archive_bytes.len(),
        source=SOURCE_ID,app_sha=EXE_SHA,app_bytes=EXE_SIZE,zip_sha3=ZIP_SHA3,zip_sha=ZIP_SHA,zip_bytes=ZIP_SIZE,
        config_sha=CONFIG_SHA);
    assert!(manifest.len() as u64 <= LIMIT);
    assert!(parse_manifest(manifest.as_bytes()).is_some());
    let manifest_path = carrier.join(MANIFEST);
    write_new_fixture_file(&manifest_path,manifest.as_bytes());
    let exact_manifest = read_bounded_regular(&manifest_path,&canonical_carrier,LIMIT);
    assert_eq!(exact_manifest,manifest.as_bytes());
    let manifest_sha = sha256_hex(&exact_manifest);
    assert_entries(&carrier,&[ARCHIVE,MANIFEST]);
    assert_entries(&sender,&[CONFIG]);
    assert_eq!(read_bounded_regular(&setting,&canonical_sender,64),config);
    assert_eq!(fs::metadata(&setting).unwrap().modified().unwrap(),modified);
    require_vendor_unchanged(&sqlite);
    println!("REAL_SQLITE_SETTINGS_PRODUCER_PASS registration={} boot_sha256={} uuid_sha256={} archive_sha256={} archive_bytes={} manifest_sha256={} app_sha256={} config_sha256={} config_bytes=28 files=1 binary_carried=false source_unchanged=true local_carrier_roundtrip=true",
        witness.registration,witness.boot_sha,witness.uuid_sha,archive_sha,archive_bytes.len(),manifest_sha,EXE_SHA,CONFIG_SHA);
}

struct SettingsExpected {
    head:String,run:String,attempt:String,
    producer:HostedBootWitness,receiver:HostedBootWitness,
    archive_sha:String,archive_bytes:u64,manifest_sha:String,artifact_id:String,
}

fn settings_expected() -> SettingsExpected {
    let (head,run,attempt,receiver) = hosted_job_identity("consumer");
    assert_eq!(required_env("FADDA_PRODUCER_HEAD"),head);
    assert_eq!(required_env("FADDA_PRODUCER_RUN"),run);
    assert_eq!(required_env("FADDA_PRODUCER_ATTEMPT"),attempt);
    let producer = HostedBootWitness {
        registration:required_env("FADDA_PRODUCER_REGISTRATION").parse().unwrap(),
        boot_sha:required_env("FADDA_PRODUCER_BOOT_SHA"),uuid_sha:required_env("FADDA_PRODUCER_UUID_SHA"),
    };
    assert!(distinct_boot_witnesses(&producer,&receiver),"distinct registration AND boot AND UUID evidence required");
    let archive_sha = required_env("FADDA_PRODUCER_ARCHIVE_SHA");
    let manifest_sha = required_env("FADDA_PRODUCER_MANIFEST_SHA");
    for digest in [&archive_sha,&manifest_sha] { assert!(is_hex_digest(digest,64)); }
    let archive_bytes = required_env("FADDA_PRODUCER_ARCHIVE_BYTES").parse::<u64>().unwrap();
    assert!(archive_bytes>0 && archive_bytes<=LIMIT);
    let artifact_id = required_env("FADDA_PRODUCER_ARTIFACT");
    assert!(artifact_id.parse::<u64>().is_ok_and(|n|n>0));
    assert_eq!(required_env("FADDA_PRODUCER_APP_SHA"),EXE_SHA);
    assert_eq!(required_env("FADDA_PRODUCER_CONFIG_SHA"),CONFIG_SHA);
    SettingsExpected {head,run,attempt,producer,receiver,archive_sha,archive_bytes,manifest_sha,artifact_id}
}

#[test]
#[ignore = "requires exact hosted consumer before any settings artifact download"]
fn windows_hosted_real_sqlite_settings_prepare_consumer() {
    let (root,canonical_root) = owned_hosted_root(TWO_REF);
    let expected = settings_expected();
    let sqlite = verify_independent_vendor();
    let (carrier,_) = two_child(&root,&canonical_root,&expected.run,&expected.attempt,"carrier",true);
    let (receiver,canonical_receiver) = two_child(&root,&canonical_root,&expected.run,&expected.attempt,"receiver",true);
    let (home,_) = fresh_child(&receiver,&canonical_receiver,HOME_LEAF);
    assert_entries(&carrier,&[]); assert_entries(&receiver,&[HOME_LEAF]); assert_entries(&home,&[]);
    invoke_fixed_sqlite(&sqlite,&root,&canonical_root,None);
    assert_entries(&home,&[]);
    require_vendor_unchanged(&sqlite);
    println!("REAL_SQLITE_SETTINGS_CONSUMER_READY receiver_registration={} producer_registration={} receiver_boot_sha256={} producer_boot_sha256={} receiver_uuid_sha256={} producer_uuid_sha256={} app_sha256={} distinct_evidence=true empty_home_before_download=true independently_provisioned_vendor=true no_init_control_exact=true",
        expected.receiver.registration,expected.producer.registration,expected.receiver.boot_sha,expected.producer.boot_sha,
        expected.receiver.uuid_sha,expected.producer.uuid_sha,EXE_SHA);
}

fn parse_manifest(bytes: &[u8]) -> Option<std::collections::BTreeMap<&str,&str>> {
    let text = std::str::from_utf8(bytes).ok()?;
    if !text.is_ascii() || !text.ends_with('\n') { return None; }
    let mut f = std::collections::BTreeMap::new();
    for line in text.lines() {
        let (k,v) = line.split_once('=')?;
        if v.is_empty() || f.insert(k,v).is_some() { return None; }
    }
    let keys = ["schema","head","run","attempt","producer_registration","producer_boot_sha256","producer_uuid_sha256",
        "archive_sha256","archive_bytes","app_version","app_source_id","app_sha256","app_bytes",
        "zip_sha3_256","zip_sha256","zip_bytes","config_sha256","config_bytes","binary_carried","independent_vendor_needed"];
    if f.len()!=keys.len() || !keys.iter().all(|k|f.contains_key(k)) { return None; }
    Some(f)
}

#[test]
#[ignore = "requires exact same-run synthetic settings-only artifact on independent hosted consumer"]
fn windows_hosted_real_sqlite_settings_consumer_launch() {
    let (root,canonical_root) = owned_hosted_root(TWO_REF);
    let expected = settings_expected();
    let sqlite = verify_independent_vendor();
    let (carrier,canonical_carrier) = two_child(&root,&canonical_root,&expected.run,&expected.attempt,"carrier",false);
    let (receiver,canonical_receiver) = two_child(&root,&canonical_root,&expected.run,&expected.attempt,"receiver",false);
    let (home,canonical_home) = ordinary_child(&receiver,&canonical_receiver,HOME_LEAF);
    assert_entries(&receiver,&[HOME_LEAF]); assert_entries(&home,&[]); assert_entries(&carrier,&[ARCHIVE,MANIFEST]);
    let manifest = read_bounded_regular(&carrier.join(MANIFEST),&canonical_carrier,LIMIT);
    assert_eq!(sha256_hex(&manifest),expected.manifest_sha);
    let f = parse_manifest(&manifest).expect("exact strict settings-only manifest");
    assert_eq!(f["schema"],"fadda-real-sqlite-settings-only-v1");
    assert_eq!(f["head"],expected.head); assert_eq!(f["run"],expected.run); assert_eq!(f["attempt"],expected.attempt);
    assert_eq!(f["producer_registration"].parse::<u64>().unwrap(),expected.producer.registration);
    assert_eq!(f["producer_boot_sha256"],expected.producer.boot_sha); assert_eq!(f["producer_uuid_sha256"],expected.producer.uuid_sha);
    assert_eq!(f["archive_sha256"],expected.archive_sha); assert_eq!(f["archive_bytes"].parse::<u64>().unwrap(),expected.archive_bytes);
    assert_eq!(f["app_version"],"3.55.0"); assert_eq!(f["app_source_id"],SOURCE_ID);
    assert_eq!(f["app_sha256"],EXE_SHA); assert_eq!(f["app_bytes"].parse::<u64>().unwrap(),EXE_SIZE);
    assert_eq!(f["zip_sha3_256"],ZIP_SHA3); assert_eq!(f["zip_sha256"],ZIP_SHA); assert_eq!(f["zip_bytes"].parse::<u64>().unwrap(),ZIP_SIZE);
    assert_eq!(f["config_sha256"],CONFIG_SHA); assert_eq!(f["config_bytes"],"28");
    assert_eq!(f["binary_carried"],"false"); assert_eq!(f["independent_vendor_needed"],"true");
    let archive_path = carrier.join(ARCHIVE);
    let archive = read_bounded_regular(&archive_path,&canonical_carrier,LIMIT);
    assert_eq!(archive.len() as u64,expected.archive_bytes);
    assert_eq!(sha256_hex(&archive),expected.archive_sha);
    let header = inspect_backup_archive(&archive_path).unwrap();
    assert_eq!((header.entry_count,header.label.as_str()),(1,LABEL));
    assert_entries(&home,&[]);
    let restored = restore_backup_archive(&archive_path,&receiver).unwrap();
    assert_eq!((restored.files_processed,restored.total_bytes),(1,28));
    assert_entries(&receiver,&[HOME_LEAF]); assert_entries(&home,&[CONFIG]);
    let setting = home.join(CONFIG);
    let config = read_bounded_regular(&setting,&canonical_home,64);
    assert_eq!(config,CONFIG_BYTES); assert_eq!(sha256_hex(&config),CONFIG_SHA);
    let modified = fs::metadata(&setting).unwrap().modified().unwrap();
    invoke_fixed_sqlite(&sqlite,&root,&canonical_root,Some((&setting,&canonical_home)));
    require_vendor_unchanged(&sqlite);
    assert_entries(&home,&[CONFIG]);
    assert_eq!(read_bounded_regular(&setting,&canonical_home,64),config);
    assert_eq!(fs::metadata(&setting).unwrap().modified().unwrap(),modified);
    assert_eq!(read_bounded_regular(&archive_path,&canonical_carrier,LIMIT),archive);
    assert_eq!(read_bounded_regular(&carrier.join(MANIFEST),&canonical_carrier,LIMIT),manifest);
    assert_entries(&carrier,&[ARCHIVE,MANIFEST]);
    println!("REAL_SQLITE_SETTINGS_CONSUMER_PASS artifact_id={} receiver_registration={} producer_registration={} receiver_boot_sha256={} producer_boot_sha256={} receiver_uuid_sha256={} producer_uuid_sha256={} distinct_evidence=true archive_sha256={} files=1 logical_bytes=28 app_sha256={} config_sha256={} empty_home_before_restore=true receiver_digest_match=true receiver_launch=true expected_csv_header=true binary_carried=false independent_vendor_needed=true app_installation=not_performed activation=not_verified",
        expected.artifact_id,expected.receiver.registration,expected.producer.registration,expected.receiver.boot_sha,
        expected.producer.boot_sha,expected.receiver.uuid_sha,expected.producer.uuid_sha,expected.archive_sha,EXE_SHA,CONFIG_SHA);
}
