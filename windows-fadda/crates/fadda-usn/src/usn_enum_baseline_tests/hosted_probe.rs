//! Ignored capability test; never used by the application.
use crate::enum_baseline::{enumerate_ntfs, FileId, Limits, Record, SelectedVolume};
use fadda_core::storage::write_guard::handle_file_id;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs::{File, OpenOptions};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::time::Instant;

const FILE_READ_ATTRIBUTES: u32 = 0x80;
const FILE_SHARE_ALL: u32 = 1 | 2 | 4;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const REPARSE_OR_RECALL: u32 = 0x400 | 0x1000 | 0x40000 | 0x0040_0000;
const DRIVE_FIXED: u32 = 3;
const VOLUME_NAME_GUID: u32 = 1;
const LEAF: &str = "فضّي-💾.seed";

#[link(name = "kernel32")]
extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetVolumeNameForVolumeMountPointW(root: *const u16, guid: *mut u16, len: u32) -> i32;
    fn GetVolumeInformationW(
        root: *const u16,
        label: *mut u16,
        label_len: u32,
        serial: *mut u32,
        max_component_len: *mut u32,
        flags: *mut u32,
        filesystem: *mut u16,
        filesystem_len: u32,
    ) -> i32;
    fn GetFinalPathNameByHandleW(handle: isize, path: *mut u16, len: u32, flags: u32) -> u32;
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn utf16_z(buf: &[u16]) -> Option<String> {
    let end = buf.iter().position(|&unit| unit == 0)?;
    String::from_utf16(&buf[..end]).ok()
}

fn valid_guid(guid: &str) -> bool {
    let lower = guid.to_ascii_lowercase();
    let Some(body) = lower
        .strip_prefix(r"\\?\volume{")
        .and_then(|s| s.strip_suffix("}\\"))
    else {
        return false;
    };
    body.len() == 36
        && body.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

struct Fixture {
    letter: u8,
    guid: String,
    nonce: String,
}

impl Fixture {
    fn from_env() -> Option<Self> {
        if env::var("GITHUB_ACTIONS").ok().as_deref() != Some("true")
            || env::var("FADDA_USN_PROBE_RUNNER").ok().as_deref() != Some("github-hosted")
        {
            return None;
        }
        let drive = env::var("FADDA_USN_PROBE_LETTER").ok()?;
        let [letter @ b'D'..=b'Z'] = drive.as_bytes() else {
            return None;
        };
        let system = env::var("SystemDrive").ok()?;
        let [system_letter, b':'] = system.as_bytes() else {
            return None;
        };
        if !system_letter.is_ascii_alphabetic() || system_letter.eq_ignore_ascii_case(letter) {
            return None;
        }
        let guid = env::var("FADDA_USN_PROBE_GUID").ok()?;
        let nonce = env::var("FADDA_USN_PROBE_NONCE").ok()?;
        if !valid_guid(&guid) || nonce.len() != 32 || !nonce.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        Some(Self {
            letter: *letter,
            guid,
            nonce,
        })
    }

    fn verify_mount(&self) -> Option<u32> {
        let mount = [u16::from(self.letter), 58, 92, 0];
        let mut actual_guid = [0u16; 64];
        if unsafe { GetDriveTypeW(mount.as_ptr()) } != DRIVE_FIXED
            || unsafe {
                GetVolumeNameForVolumeMountPointW(
                    mount.as_ptr(),
                    actual_guid.as_mut_ptr(),
                    actual_guid.len() as u32,
                )
            } == 0
            || !utf16_z(&actual_guid)?.eq_ignore_ascii_case(&self.guid)
        {
            return None;
        }
        let root = wide_z(&self.guid);
        let mut label = [0u16; 64];
        let mut filesystem = [0u16; 64];
        let mut serial = 0;
        if unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                &mut serial,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                filesystem.as_mut_ptr(),
                filesystem.len() as u32,
            )
        } == 0
            || !utf16_z(&label)?
                .eq_ignore_ascii_case(&format!("FaddaUsnProbe-{}", &self.nonce[..8]))
            || utf16_z(&filesystem)?.as_str() != "NTFS"
            || serial == 0
        {
            return None;
        }
        Some(serial)
    }

    fn own_id(&self, relative: &str, is_directory: bool, expected_serial: u32) -> Option<FileId> {
        let file = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_ALL)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(Path::new(&self.guid).join(relative))
            .ok()?;
        let metadata = file.metadata().ok()?;
        let (serial, high, low) = handle_file_id(&file).ok()?;
        let id = (u64::from(high) << 32) | u64::from(low);
        if metadata.is_dir() != is_directory
            || (!is_directory && (!metadata.is_file() || metadata.len() != 0))
            || metadata.file_attributes() & REPARSE_OR_RECALL != 0
            || serial != expected_serial
            || id == 0
        {
            return None;
        }
        let mut name = [0u16; 256];
        let len = unsafe {
            GetFinalPathNameByHandleW(
                raw(&file),
                name.as_mut_ptr(),
                name.len() as u32,
                VOLUME_NAME_GUID,
            )
        } as usize;
        if len == 0 || len >= name.len() {
            return None;
        }
        let actual = String::from_utf16(&name[..len]).ok()?;
        let prefix = actual.get(..self.guid.len())?;
        if !prefix.eq_ignore_ascii_case(&self.guid) || actual.get(self.guid.len()..)? != relative {
            return None;
        }
        Some(FileId::Ntfs64(id))
    }

    fn seeds(&self, serial: u32) -> Option<Vec<(FileId, FileId)>> {
        let root = format!("FaddaUsnProbe-{}", self.nonce);
        self.own_id(&root, true, serial)?;
        let mut seeds = Vec::new();
        for branch in ["alpha", "beta"] {
            let parent = format!("{root}\\{branch}");
            let name = format!("{parent}\\{LEAF}");
            let parent_id = self.own_id(&parent, true, serial)?;
            let file_id = self.own_id(&name, false, serial)?;
            seeds.push((file_id, parent_id));
        }
        (seeds[0].0 != seeds[1].0 && seeds[0].1 != seeds[1].1).then_some(seeds)
    }
}

fn raw(file: &File) -> isize {
    file.as_raw_handle() as isize
}

const GROUPS: usize = 125;
const FILES_PER_GROUP: usize = 800;
const LARGE_FILE_COUNT: usize = 100_000;

fn native_names(path: &Path, directories: bool) -> Result<HashSet<Vec<u16>>, &'static str> {
    let mut names = HashSet::new();
    for entry in std::fs::read_dir(path).map_err(|_| "native_reference_open")? {
        let entry = entry.map_err(|_| "native_reference_read")?;
        let kind = entry.file_type().map_err(|_| "native_reference_type")?;
        if (directories && !kind.is_dir()) || (!directories && !kind.is_file()) {
            return Err("native_reference_unexpected_type");
        }
        if !names.insert(entry.file_name().encode_wide().collect()) {
            return Err("native_reference_duplicate_name");
        }
    }
    Ok(names)
}

fn verify_large_corpus(
    fixture: &Fixture,
    serial: u32,
    records: &[Record],
    seeds: &[(FileId, FileId)],
) -> Result<(usize, usize), &'static str> {
    let root = format!("FaddaUsnProbe-{}", fixture.nonce);
    let relative_corpus = format!("{root}\\corpus");
    let absolute_corpus = Path::new(&fixture.guid).join(&relative_corpus);
    let root_id = fixture.own_id(&root, true, serial).ok_or("root_identity")?;
    let corpus_id = fixture
        .own_id(&relative_corpus, true, serial)
        .ok_or("corpus_identity")?;
    let corpus_name: Vec<u16> = "corpus".encode_utf16().collect();
    if !records.iter().any(|row| {
        row.id == corpus_id
            && row.parent == root_id
            && row.name == corpus_name
            && row.attributes & FILE_ATTRIBUTE_DIRECTORY != 0
    }) {
        return Err("enumerated_corpus_identity");
    }

    let mut by_parent: HashMap<FileId, Vec<&Record>> = HashMap::new();
    for row in records {
        by_parent.entry(row.parent).or_default().push(row);
    }
    let native_dirs = native_names(&absolute_corpus, true)?;
    let enum_dirs = by_parent
        .get(&corpus_id)
        .ok_or("enumerated_groups_missing")?;
    if native_dirs.len() != GROUPS || enum_dirs.len() != GROUPS {
        return Err("group_count");
    }

    let mut file_ids: HashSet<FileId> = seeds.iter().map(|(id, _)| *id).collect();
    let mut samples = file_ids.len();
    for group in 0..GROUPS {
        let group_leaf = format!("group-{group:03}");
        let group_name: Vec<u16> = group_leaf.encode_utf16().collect();
        let relative_group = format!("{relative_corpus}\\{group_leaf}");
        let group_id = fixture
            .own_id(&relative_group, true, serial)
            .ok_or("group_identity")?;
        if !native_dirs.contains(&group_name)
            || !enum_dirs.iter().any(|row| {
                row.id == group_id
                    && row.name == group_name
                    && row.attributes & FILE_ATTRIBUTE_DIRECTORY != 0
            })
        {
            return Err("enumerated_group_identity");
        }
        let native_files = native_names(&absolute_corpus.join(&group_leaf), false)?;
        let enum_files = by_parent.get(&group_id).ok_or("enumerated_files_missing")?;
        // The final group contributes two fewer files so the controls are included in 100k.
        let expected = FILES_PER_GROUP - if group + 1 == GROUPS { seeds.len() } else { 0 };
        if native_files.len() != expected || enum_files.len() != expected {
            return Err("group_file_count");
        }
        let mut enum_names = HashMap::with_capacity(expected);
        for row in enum_files {
            if row.attributes & FILE_ATTRIBUTE_DIRECTORY != 0
                || !file_ids.insert(row.id)
                || enum_names.insert(row.name.as_slice(), row.id).is_some()
            {
                return Err("enumerated_file_type_or_uniqueness");
            }
        }
        for n in 0..expected {
            let leaf = format!("item-{n:04}.seed");
            let name: Vec<u16> = leaf.encode_utf16().collect();
            if !native_files.contains(&name) {
                return Err("native_reference_unexpected_name");
            }
            let Some(observed_id) = enum_names.get(&name.as_slice()) else {
                return Err("enumerated_name_missing");
            };
            if n == 0 || n + 1 == expected {
                let relative_file = format!("{relative_group}\\{leaf}");
                if fixture.own_id(&relative_file, false, serial) != Some(*observed_id) {
                    return Err("sampled_file_identity");
                }
                samples += 1;
            }
        }
    }
    if file_ids.len() != LARGE_FILE_COUNT {
        return Err("synthetic_file_total");
    }
    Ok((file_ids.len(), samples))
}

#[test]
#[ignore = "requires a dedicated disposable GitHub-hosted NTFS fixture"]
fn hosted_usn_enum_metadata_only() {
    let fixture = Fixture::from_env().expect("guard: missing disposable hosted fixture proof");
    let serial = fixture
        .verify_mount()
        .expect("guard: mounted fixture identity failed");
    let seeds = fixture
        .seeds(serial)
        .expect("guard: independent seed metadata failed");
    let mount = format!("{}:\\", char::from(fixture.letter));
    let selection = SelectedVolume::new(&mount, &fixture.guid, serial)
        .expect("guard: fixture selection failed");
    let profile = env::var("FADDA_USN_PROBE_PROFILE").expect("guard: missing fixture profile");
    let limits = match profile.as_str() {
        "smoke" => Limits {
            page_bytes: 16 * 1024,
            max_calls: 64,
            max_bytes: 1024 * 1024,
            max_records: 4096,
        },
        "large" => Limits {
            page_bytes: 64 * 1024,
            max_calls: 2048,
            max_bytes: 32 * 1024 * 1024,
            max_records: 125_000,
        },
        _ => panic!("guard: unsupported fixture profile"),
    };
    let started = Instant::now();
    let result = enumerate_ntfs(&selection, limits, || false);
    let wall_ms = started.elapsed().as_millis();
    let inventory = match result {
        Ok(inventory) => inventory,
        Err(error) => {
            // This enum carries no path, filename, file ID, or page bytes.
            println!("USN_ENUM_PROBE status=unavailable stage=library profile={profile} reason={error:?}");
            return;
        }
    };
    let records = inventory.records();
    if fixture.verify_mount() != Some(serial)
        || fixture.seeds(serial).as_deref() != Some(seeds.as_slice())
    {
        println!("USN_ENUM_PROBE status=unavailable stage=postcheck reason=identity_changed");
        return;
    }
    let name: Vec<u16> = LEAF.encode_utf16().collect();
    if records
        .iter()
        .any(|row| matches!(row.id, FileId::Extended128(_)))
    {
        println!("USN_ENUM_PROBE status=unavailable stage=seed_compare reason=unexpected_ntfs_identity_width");
        return;
    }
    let matches = seeds
        .iter()
        .filter(|(id, parent)| {
            records.iter().any(|row| {
                row.id == *id
                    && row.parent == *parent
                    && row.name == name
                    && row.attributes & FILE_ATTRIBUTE_DIRECTORY == 0
            }) && records
                .iter()
                .any(|row| row.id == *parent && row.attributes & FILE_ATTRIBUTE_DIRECTORY != 0)
        })
        .count();
    if matches != seeds.len() {
        println!("USN_ENUM_PROBE status=unavailable stage=seed_compare reason=seed_identity_mismatch matched={matches}");
        return;
    }
    let (corpus_files, sampled_ids, corpus_groups) = if profile == "large" {
        let (count, samples) = match verify_large_corpus(&fixture, serial, records, &seeds) {
            Ok(evidence) => evidence,
            Err(reason) => {
                println!("USN_ENUM_PROBE status=unavailable stage=corpus_check profile=large reason={reason}");
                return;
            }
        };
        (count, samples, GROUPS)
    } else {
        (seeds.len(), matches, 0)
    };
    if fixture.verify_mount() != Some(serial) {
        println!("USN_ENUM_PROBE status=unavailable stage=postcheck reason=mount_changed_after_reference");
        return;
    }
    println!(
        "USN_ENUM_PROBE status=available stage=verified_end end=handle_eof profile={profile} \
         scope=disposable_ntfs_vhdx matched={matches} records={} synthetic_files={corpus_files} \
         corpus_groups={corpus_groups} sampled_file_ids={sampled_ids} inventory_wall_ms={wall_ms} \
         no_content_reads=true mode={}",
        records.len(),
        inventory.mode_label()
    );
}
