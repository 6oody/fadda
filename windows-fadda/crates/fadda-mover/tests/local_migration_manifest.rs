//! Local archive qualification for newly created, synthetic files only.
//! This is not a device-to-device, LAN, or application migration test.

use fadda_mover::{create_backup_archive, inspect_backup_archive, restore_backup_archive};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const LABEL: &str = "دفعة اختبار محلية";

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
        root.join("fadda-migration-owner.txt"),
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

// Independent tiny v1 archive oracle. The file is always this test's output;
// this is deliberately not a general archive parser. The production restore
// performs its own digest verification; the oracle checks the actual bytes.
fn archive_entries(mut bytes: &[u8]) -> BTreeMap<String, Entry> {
    assert_eq!(take(&mut bytes, 8), b"FADDBAK1");
    assert_eq!(take(&mut bytes, 4), 1u32.to_le_bytes());
    take(&mut bytes, 8); // Creation timestamp.
    assert_eq!(take(&mut bytes, 4), (LABEL.len() as u32).to_le_bytes());
    assert_eq!(take(&mut bytes, LABEL.len()), LABEL.as_bytes());
    assert_eq!(take(&mut bytes, 8), 3u64.to_le_bytes());

    let mut output = BTreeMap::new();
    for _ in 0..3 {
        let path_len = u32::from_le_bytes(take(&mut bytes, 4).try_into().unwrap()) as usize;
        let path = std::str::from_utf8(take(&mut bytes, path_len))
            .unwrap()
            .to_owned();
        let payload_len = u64::from_le_bytes(take(&mut bytes, 8).try_into().unwrap());
        let payload_len = usize::try_from(payload_len).unwrap();
        take(&mut bytes, 64); // Digest field.
        let payload = take(&mut bytes, payload_len).to_vec();
        assert!(output.insert(path, Entry::File(payload)).is_none());
    }
    assert!(bytes.is_empty(), "archive has unaccounted trailing bytes");
    output
}

#[test]
#[cfg_attr(
    windows,
    ignore = "requires the nonce-bound synthetic Windows CI fixture"
)]
fn selected_local_archive_restores_exact_manifest_without_changing_source() {
    let fixture = Fixture::create();
    let source = fixture.0.join("source");
    let archive = fixture.0.join("media").join("transfer.faddabak");
    let destination = fixture.0.join("destination");
    let picked = source.join("shared").join("report.txt");
    let project = source.join("project");
    fs::create_dir_all(source.join("shared")).unwrap();
    fs::create_dir_all(project.join("داخل")).unwrap();
    fs::create_dir_all(source.join("not-selected")).unwrap();
    let report_bytes = b"English report\n";
    let notes_bytes = "ملاحظات عربية\n".as_bytes();
    fs::write(&picked, report_bytes).unwrap();
    fs::write(project.join("داخل").join("ملاحظات.txt"), notes_bytes).unwrap();
    fs::write(project.join("داخل").join("empty.bin"), []).unwrap();
    fs::write(source.join("shared").join("not-picked.txt"), report_bytes).unwrap();
    fs::write(source.join("not-selected").join("other.txt"), notes_bytes).unwrap();
    let before = snapshot(&source);

    let selected = [
        ("Picked".to_owned(), picked),
        ("Project".to_owned(), project),
    ];
    let expected_bytes = (report_bytes.len() + notes_bytes.len()) as u64;
    let saved = create_backup_archive(&selected, &archive, LABEL).unwrap();
    assert_eq!(
        (saved.files_processed, saved.total_bytes),
        (3, expected_bytes)
    );
    let info = inspect_backup_archive(&archive).unwrap();
    assert_eq!(info.label, LABEL);
    assert_eq!(info.entry_count, 3);
    assert_eq!(snapshot(&source), before);

    let mut expected = BTreeMap::from([
        (
            "Picked/report.txt".into(),
            Entry::File(report_bytes.to_vec()),
        ),
        ("Project/داخل/empty.bin".into(), Entry::File(Vec::new())),
        (
            "Project/داخل/ملاحظات.txt".into(),
            Entry::File(notes_bytes.to_vec()),
        ),
    ]);
    let archive_bytes = fs::read(&archive).unwrap();
    assert_eq!(archive_entries(&archive_bytes), expected);

    let restored = restore_backup_archive(&archive, &destination).unwrap();
    assert_eq!(
        (restored.files_processed, restored.total_bytes),
        (3, expected_bytes)
    );
    for dir in ["Picked", "Project", "Project/داخل"] {
        expected.insert(dir.into(), Entry::Directory);
    }
    assert_eq!(snapshot(&destination), expected);
    assert_eq!(snapshot(&source), before);
    assert_eq!(fs::read(&archive).unwrap(), archive_bytes);
}
