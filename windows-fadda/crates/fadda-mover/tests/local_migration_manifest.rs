//! Local archive qualification for newly created, synthetic files only.
//! This is not a device-to-device, LAN, or application migration test.

use fadda_mover::{create_backup_archive, inspect_backup_archive, restore_backup_archive};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const LABEL: &str = "دفعة اختبار محلية";

struct Fixture(PathBuf);

impl Fixture {
    fn create() -> Self {
        let cargo_tmp = Path::new(env!("CARGO_TARGET_TMPDIR"));
        assert!(cargo_tmp.is_absolute());
        #[cfg(windows)]
        {
            use std::path::{Component, Prefix};
            assert!(
                matches!(
                    cargo_tmp.components().next(),
                    Some(Component::Prefix(prefix))
                        if matches!(prefix.kind(), Prefix::Disk(letter)
                            if !letter.eq_ignore_ascii_case(&b'C'))
                ),
                "configure the Cargo target directory on owned non-C local fixture storage"
            );
        }
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let dir = cargo_tmp.join(format!(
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
    ignore = "requires an explicitly owned non-C Cargo target directory"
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
