//! Local archive qualification for newly created, synthetic files only.
//! The split roles qualify archive continuity only; they are not LAN or application migration.

use fadda_mover::{create_backup_archive, inspect_backup_archive, restore_backup_archive};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const LABEL: &str = "دفعة اختبار محلية";
const REPORT: &[u8] = b"English report\n";
const NOTES: &[u8] = "ملاحظات عربية\n".as_bytes();
const OWNER_MARKER: &str = "fadda-migration-owner.txt";
const HANDOFF_ARCHIVE: &str = "transfer.faddabak";

struct Fixture(PathBuf);

#[cfg(windows)]
fn hosted_fixture_root() -> PathBuf {
    use std::os::windows::fs::MetadataExt;

    // Normal Windows test runs ignore this test; a manual run may not fall back
    // to the current directory, Cargo output storage, or a caller-supplied path.
    assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    assert_eq!(std::env::var("RUNNER_OS").as_deref(), Ok("Windows"));
    assert_eq!(
        std::env::var("GITHUB_REF").as_deref(),
        Ok("refs/heads/dot/fadda-quality-overhaul")
    );
    let nonce = std::env::var("FADDA_CI_LOCAL_MIGRATION_NONCE")
        .expect("hosted local migration fixture nonce");
    assert!(
        nonce.len() == 32
            && nonce
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "invalid hosted local migration fixture nonce"
    );
    const REPARSE_POINT: u32 = 0x400;
    let root = PathBuf::from(format!(r"G:\FaddaLocalMigrationCi-{nonce}"));
    let metadata = fs::symlink_metadata(&root).expect("owned local migration fixture directory");
    assert!(metadata.is_dir() && metadata.file_attributes() & REPARSE_POINT == 0);
    for marker in [
        PathBuf::from(r"G:\fadda-owner.txt"),
        root.join(OWNER_MARKER),
    ] {
        let metadata = fs::symlink_metadata(&marker).expect("fixture ownership marker");
        assert!(metadata.is_file() && metadata.file_attributes() & REPARSE_POINT == 0);
        let actual = fs::read_to_string(marker).expect("read fixture ownership marker");
        assert!(actual == nonce, "fixture ownership marker changed");
    }
    root
}

impl Fixture {
    fn create() -> Self {
        #[cfg(windows)]
        let base = hosted_fixture_root();
        #[cfg(not(windows))]
        let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
        Self::create_in(base.as_ref())
    }

    fn create_in(base: &Path) -> Self {
        assert!(base.is_absolute());
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let dir = base.join(format!(
            "fadda-local-migration-{}-{}",
            std::process::id(),
            nonce.as_nanos()
        ));
        // Own this exact child before writing or later removing anything.
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Entry {
    Directory,
    File(Vec<u8>),
}

fn snapshot(root: &Path) -> BTreeMap<String, Entry> {
    fn walk(root: &Path, dir: &Path, output: &mut BTreeMap<String, Entry>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            let path = entry.path();
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .iter()
                .map(|part| part.to_str().unwrap())
                .collect::<Vec<_>>()
                .join("/");
            if kind.is_dir() {
                assert!(output.insert(relative, Entry::Directory).is_none());
                walk(root, &path, output);
            } else {
                assert!(kind.is_file(), "unexpected non-regular fixture entry");
                assert!(output
                    .insert(relative, Entry::File(fs::read(&path).unwrap()))
                    .is_none());
            }
        }
    }
    let mut output = BTreeMap::new();
    walk(root, root, &mut output);
    output
}

fn take<'a>(input: &mut &'a [u8], bytes: usize) -> &'a [u8] {
    let (field, rest) = input.split_at_checked(bytes).expect("truncated fixture");
    *input = rest;
    field
}

// Independent tiny v1 oracle for the fixed test fixture, never a general
// archive parser. The production restore performs its own digest verification;
// the oracle checks the actual path and payload bytes.
fn archive_entries(mut bytes: &[u8]) -> BTreeMap<String, Entry> {
    assert_eq!(take(&mut bytes, 8), b"FADDBAK1");
    assert_eq!(take(&mut bytes, 4), 1u32.to_le_bytes());
    take(&mut bytes, 8); // Creation timestamp.
    assert_eq!(take(&mut bytes, 4), (LABEL.len() as u32).to_le_bytes());
    assert_eq!(take(&mut bytes, LABEL.len()), LABEL.as_bytes());
    assert_eq!(take(&mut bytes, 8), 3u64.to_le_bytes());

    let mut output = BTreeMap::new();
    for index in 0..3 {
        let path_len = u32::from_le_bytes(take(&mut bytes, 4).try_into().unwrap()) as usize;
        let path = std::str::from_utf8(take(&mut bytes, path_len))
            .unwrap()
            .to_owned();
        if index == 0 {
            // Assert order from independent fixture bytes. A first-file
            // conflict is not a claim of transactional archive restore.
            assert_eq!(path, "Picked/report.txt");
        }
        let payload_len = u64::from_le_bytes(take(&mut bytes, 8).try_into().unwrap());
        let payload_len = usize::try_from(payload_len).unwrap();
        take(&mut bytes, 64); // Digest field.
        let payload = take(&mut bytes, payload_len).to_vec();
        assert!(output.insert(path, Entry::File(payload)).is_none());
    }
    assert!(bytes.is_empty(), "archive has unaccounted trailing bytes");
    output
}

fn expected_payload_files() -> BTreeMap<String, Entry> {
    BTreeMap::from([
        ("Picked/report.txt".into(), Entry::File(REPORT.to_vec())),
        ("Project/داخل/empty.bin".into(), Entry::File(Vec::new())),
        (
            "Project/داخل/ملاحظات.txt".into(),
            Entry::File(NOTES.to_vec()),
        ),
    ])
}

fn export_selected(source: &Path, archive: &Path) -> BTreeMap<String, Entry> {
    let picked = source.join("shared").join("report.txt");
    let project = source.join("project");
    fs::create_dir_all(source.join("shared")).unwrap();
    fs::create_dir_all(project.join("داخل")).unwrap();
    fs::create_dir_all(source.join("not-selected")).unwrap();
    fs::write(&picked, REPORT).unwrap();
    fs::write(project.join("داخل").join("ملاحظات.txt"), NOTES).unwrap();
    fs::write(project.join("داخل").join("empty.bin"), []).unwrap();
    fs::write(source.join("shared").join("not-picked.txt"), REPORT).unwrap();
    fs::write(source.join("not-selected").join("other.txt"), NOTES).unwrap();
    let before = snapshot(source);

    let selected = [
        ("Picked".to_owned(), picked),
        ("Project".to_owned(), project),
    ];
    let saved = create_backup_archive(&selected, archive, LABEL).unwrap();
    assert_eq!(
        (saved.files_processed, saved.total_bytes),
        (3, (REPORT.len() + NOTES.len()) as u64)
    );
    assert_eq!(snapshot(source), before);
    before
}

fn read_and_check_fixture_archive(archive: &Path) -> Vec<u8> {
    use std::io::Read;

    let expected = expected_payload_files();
    // Exact serialized size of these fixed, inert fixture bytes. No test-only
    // reader allocates based on an archive-supplied length.
    let record_bytes: usize = expected
        .iter()
        .map(|(path, entry)| match entry {
            Entry::File(bytes) => 4 + path.len() + 8 + 64 + bytes.len(),
            Entry::Directory => unreachable!("archive oracle only lists files"),
        })
        .sum();
    let expected_len = 8 + 4 + 8 + 4 + LABEL.len() + 8 + record_bytes;
    let meta = fs::symlink_metadata(archive).unwrap();
    assert!(meta.is_file(), "fixture archive must be an ordinary file");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        assert_eq!(
            meta.file_attributes() & 0x400,
            0,
            "fixture archive is a reparse point"
        );
    }
    assert_eq!(meta.len(), expected_len as u64);
    let mut bytes = Vec::with_capacity(expected_len);
    fs::File::open(archive)
        .unwrap()
        .take(expected_len as u64 + 1)
        .read_to_end(&mut bytes)
        .unwrap();
    assert_eq!(bytes.len(), expected_len);
    assert_eq!(archive_entries(&bytes), expected);
    let info = inspect_backup_archive(archive).unwrap();
    assert_eq!(info.label, LABEL);
    assert_eq!(info.entry_count, 3);
    bytes
}

fn restore_and_check(archive: &Path, destination: &Path, before: &[u8]) {
    let restored = restore_backup_archive(archive, destination).unwrap();
    assert_eq!(
        (restored.files_processed, restored.total_bytes),
        (3, (REPORT.len() + NOTES.len()) as u64)
    );
    let mut expected = expected_payload_files();
    for dir in ["Picked", "Project", "Project/داخل"] {
        expected.insert(dir.into(), Entry::Directory);
    }
    assert_eq!(snapshot(destination), expected);
    assert_eq!(read_and_check_fixture_archive(archive), before);
}

#[test]
#[cfg_attr(
    windows,
    ignore = "requires the nonce-bound synthetic Windows CI fixture"
)]
fn selected_local_archive_restores_exact_manifest_without_changing_source() {
    let fixture = Fixture::create();
    let source = fixture.0.join("source");
    let archive = fixture.0.join("media").join(HANDOFF_ARCHIVE);
    let destination = fixture.0.join("destination");
    let before = export_selected(&source, &archive);
    let archive_bytes = read_and_check_fixture_archive(&archive);
    restore_and_check(&archive, &destination, &archive_bytes);
    assert_eq!(snapshot(&source), before);
}

#[test]
#[cfg_attr(
    windows,
    ignore = "requires the nonce-bound synthetic Windows CI fixture"
)]
fn offline_receiver_refuses_first_file_conflict_then_restores_into_fresh_folder() {
    let receiver = Fixture::create();
    let archive = receiver.0.join(HANDOFF_ARCHIVE);
    {
        let sender = Fixture::create_in(&receiver.0);
        export_selected(&sender.0.join("source"), &archive);
    }
    let entries: Vec<_> = fs::read_dir(&receiver.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(entries, [HANDOFF_ARCHIVE]);
    let archive_bytes = read_and_check_fixture_archive(&archive);

    let occupied = receiver.0.join("occupied");
    let occupied_leaf = occupied.join("Picked/report.txt");
    fs::create_dir_all(occupied.join("Picked")).unwrap();
    fs::write(&occupied_leaf, b"receiver's original file").unwrap();
    let occupied_before = snapshot(&occupied);

    let error = restore_backup_archive(&archive, &occupied).unwrap_err();
    assert!(error.contains("Picked/report.txt") && error.contains("لم يُستبدل"));
    // For this verified first-entry conflict, no later selected file is written.
    assert_eq!(snapshot(&occupied), occupied_before);
    assert_eq!(read_and_check_fixture_archive(&archive), archive_bytes);

    let fresh = receiver.0.join("fresh");
    assert!(!fresh.exists());
    restore_and_check(&archive, &fresh, &archive_bytes);
    assert_eq!(snapshot(&occupied), occupied_before);
}

// A later hosted harness must first verify ownership of this job's own VHD,
// initialize the existing nonce markers, and integrity-check the single staged
// archive on the receiving job. Neither role accepts paths from the workflow.
fn assert_handoff_root(owned: &Path, has_archive: bool) {
    let mut entries: Vec<_> = fs::read_dir(owned)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    entries.sort();
    let mut expected = vec![OWNER_MARKER];
    if has_archive {
        expected.push(HANDOFF_ARCHIVE);
    }
    assert_eq!(
        entries, expected,
        "only the owner marker and expected archive are allowed"
    );
}

fn produce_handoff(owned: &Path) {
    assert_handoff_root(owned, false);
    let fixture = Fixture::create_in(owned);
    let archive = owned.join(HANDOFF_ARCHIVE);
    export_selected(&fixture.0.join("source"), &archive);
    read_and_check_fixture_archive(&archive);
    drop(fixture);
    assert_handoff_root(owned, true);
}

fn consume_handoff(owned: &Path) {
    assert_handoff_root(owned, true);
    let archive = owned.join(HANDOFF_ARCHIVE);
    let archive_bytes = read_and_check_fixture_archive(&archive);
    let fixture = Fixture::create_in(owned);
    restore_and_check(&archive, &fixture.0.join("destination"), &archive_bytes);
    drop(fixture);
    assert_handoff_root(owned, true);
}

#[cfg(windows)]
#[test]
#[ignore = "requires the nonce-bound synthetic Windows CI fixture"]
fn windows_hosted_local_migration_archive_producer() {
    produce_handoff(&hosted_fixture_root());
}

#[cfg(windows)]
#[test]
#[ignore = "requires the nonce-bound synthetic Windows CI fixture and independently verified archive"]
fn windows_hosted_local_migration_archive_consumer() {
    consume_handoff(&hosted_fixture_root());
}

#[cfg(not(windows))]
#[test]
fn split_archive_roles_have_no_shared_source_fixture() {
    // These are two isolated synthetic roots in one Linux test, not two devices.
    let producer = Fixture::create();
    let consumer = Fixture::create();
    for owned in [&producer.0, &consumer.0] {
        fs::write(owned.join(OWNER_MARKER), "test-owned").unwrap();
    }
    produce_handoff(&producer.0);
    fs::copy(
        producer.0.join(HANDOFF_ARCHIVE),
        consumer.0.join(HANDOFF_ARCHIVE),
    )
    .unwrap();
    // B starts after all of A's test-created files have been removed.
    let producer_root = producer.0.clone();
    drop(producer);
    assert!(!producer_root.exists());
    consume_handoff(&consumer.0);
}
