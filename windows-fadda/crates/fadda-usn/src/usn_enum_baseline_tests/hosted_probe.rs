//! Ignored capability test; never used by the application.
use super::{enumerate, Budget, FileId, Reply, Unavailable};
use fadda_core::storage::write_guard::handle_file_id;
use std::env;
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::Path;

const FSCTL_ENUM_USN_DATA: u32 = 0x0009_00b3;
const FILE_READ_ATTRIBUTES: u32 = 0x80;
const GENERIC_READ: u32 = 0x8000_0000;
const FILE_SHARE_ALL: u32 = 1 | 2 | 4;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const REPARSE_OR_RECALL: u32 = 0x400 | 0x1000 | 0x40000 | 0x0040_0000;
const DRIVE_FIXED: u32 = 3;
const FILE_TYPE_DISK: u32 = 1;
const VOLUME_NAME_GUID: u32 = 1;
const ERROR_HANDLE_EOF: u32 = 38;
const LEAF: &str = "فضّي-💾.seed";

#[repr(C)]
struct MftEnumDataV0 {
    start_file_reference: u64,
    low_usn: i64,
    high_usn: i64,
}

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
    fn GetFileType(handle: isize) -> u32;
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        security: *mut c_void,
        creation: u32,
        flags: u32,
        template: *mut c_void,
    ) -> isize;
    fn DeviceIoControl(
        handle: isize,
        code: u32,
        input: *mut c_void,
        input_len: u32,
        output: *mut c_void,
        output_len: u32,
        returned: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    fn GetLastError() -> u32;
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

    fn open_volume_readonly(&self) -> io::Result<File> {
        // Removing the trailing slash opens the volume, not its root directory.
        let path = wide_z(
            self.guid
                .strip_suffix('\\')
                .expect("validated GUID terminator"),
        );
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_ALL,
                std::ptr::null_mut(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == -1 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a successful CreateFileW returned this owned Windows handle.
        Ok(unsafe { File::from_raw_handle(handle as _) })
    }
}

fn raw(file: &File) -> isize {
    file.as_raw_handle() as isize
}

fn category(code: u32) -> &'static str {
    match code {
        5 | 1314 => "permission_denied",
        1 | 50 => "unsupported",
        87 => "request_rejected",
        122 | 234 => "buffer_limit",
        1178 | 1179 => "journal_unavailable",
        ERROR_HANDLE_EOF => "invalid_end",
        _ => "transport_error",
    }
}

fn read_page(volume: &File, cursor: u64) -> Result<Reply, u32> {
    let mut request = MftEnumDataV0 {
        start_file_reference: cursor,
        low_usn: 0,
        high_usn: i64::MAX,
    };
    let mut returned = 0;
    let mut bytes = vec![0u8; 16 * 1024];
    let ok = unsafe {
        DeviceIoControl(
            raw(volume),
            FSCTL_ENUM_USN_DATA,
            (&mut request as *mut MftEnumDataV0).cast(),
            std::mem::size_of::<MftEnumDataV0>() as u32,
            bytes.as_mut_ptr().cast(),
            bytes.len() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        let code = unsafe { GetLastError() };
        // The probe accepts only the explicit zero-byte end status. In particular,
        // ACCESS_DENIED, MORE_DATA, and an empty success cannot establish EOF.
        return if code == ERROR_HANDLE_EOF && returned == 0 {
            Ok(Reply::End)
        } else {
            Err(code)
        };
    }
    if returned as usize > bytes.len() {
        return Ok(Reply::Page(Vec::new())); // parser rejects missing/malformed header
    }
    bytes.truncate(returned as usize);
    Ok(Reply::Page(bytes))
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
    let volume = match fixture.open_volume_readonly() {
        Ok(volume) => volume,
        Err(error) => {
            let code = error.raw_os_error().unwrap_or(0) as u32;
            println!(
                "USN_ENUM_PROBE status=unavailable stage=volume_open reason={} win32={code}",
                category(code)
            );
            return;
        }
    };
    if unsafe { GetFileType(raw(&volume)) } != FILE_TYPE_DISK
        || fixture.verify_mount() != Some(serial)
    {
        println!("USN_ENUM_PROBE status=unavailable stage=volume_binding reason=identity");
        return;
    }

    let result = enumerate(
        |cursor| read_page(&volume, cursor),
        || false,
        Budget {
            calls: 64,
            bytes: 1024 * 1024,
            records: 4096,
        },
    );
    let records = match result {
        Ok(rows) => rows,
        Err(Unavailable::Transport(code)) => {
            println!(
                "USN_ENUM_PROBE status=unavailable stage=enumerate reason={} win32={code}",
                category(code)
            );
            return;
        }
        Err(error) => {
            // This enum contains no path, filename, file ID, or page bytes.
            println!("USN_ENUM_PROBE status=unavailable stage=enumerate reason={error:?}");
            return;
        }
    };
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
    println!(
        "USN_ENUM_PROBE status=available stage=verified_end end=handle_eof matched={matches} records={} no_content_reads=true",
        records.len()
    );
}
