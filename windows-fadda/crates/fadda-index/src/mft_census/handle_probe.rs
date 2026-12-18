//! Hosted-only feasibility probe. Never issue a raw or ordinary file read.
use super::retrieval::{collect_extents, PageStatus};
use fadda_core::storage::write_guard::handle_file_id;
use std::env;
use std::ffi::c_void;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Error, ErrorKind};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;

const FILE_SHARE_ALL: u32 = 1 | 2 | 4;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const REPARSE_OR_RECALL: u32 = 0x400 | 0x1000 | 0x40000 | 0x0040_0000;
const FSCTL_GET_RETRIEVAL_POINTERS: u32 = 0x0009_0073;
const FILE_TYPE_DISK: u32 = 1;
const DRIVE_FIXED: u32 = 3;
const VOLUME_NAME_GUID: u32 = 1;
const MFT_RECORD_INDEX_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;

#[link(name = "kernel32")]
extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetVolumeNameForVolumeMountPointW(mount: *const u16, name: *mut u16, len: u32) -> i32;
    fn GetFinalPathNameByHandleW(handle: isize, path: *mut u16, len: u32, flags: u32) -> u32;
    fn GetFileType(handle: isize) -> u32;
    fn GetVolumeInformationW(
        root: *const u16,
        volume_name: *mut u16,
        volume_name_len: u32,
        volume_serial: *mut u32,
        max_component_len: *mut u32,
        filesystem_flags: *mut u32,
        filesystem: *mut u16,
        filesystem_len: u32,
    ) -> i32;
    fn DeviceIoControl(
        handle: isize,
        code: u32,
        in_buffer: *mut c_void,
        in_size: u32,
        out_buffer: *mut c_void,
        out_size: u32,
        bytes_returned: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    fn GetLastError() -> u32;
}

fn raw(file: &File) -> isize {
    file.as_raw_handle() as isize
}

fn invalid(message: &'static str) -> io::Error {
    Error::new(ErrorKind::InvalidData, message)
}

fn utf16_z(buf: &[u16]) -> io::Result<String> {
    let end = buf
        .iter()
        .position(|&unit| unit == 0)
        .ok_or_else(|| invalid("metadata field was not terminated"))?;
    String::from_utf16(&buf[..end]).map_err(|_| invalid("metadata was not valid UTF-16"))
}

fn is_volume_guid(guid: &str) -> bool {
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

fn final_guid_name(file: &File) -> io::Result<String> {
    let mut units = [0u16; 96];
    let written = unsafe {
        GetFinalPathNameByHandleW(
            raw(file),
            units.as_mut_ptr(),
            units.len() as u32,
            VOLUME_NAME_GUID,
        )
    } as usize;
    if written == 0 {
        return Err(io::Error::last_os_error());
    }
    if written >= units.len() {
        return Err(invalid("kernel GUID path exceeded probe buffer"));
    }
    String::from_utf16(&units[..written]).map_err(|_| invalid("invalid kernel GUID path"))
}

struct Fixture {
    letter: u8,
    guid: String,
    nonce: String,
}

impl Fixture {
    fn from_environment() -> io::Result<Self> {
        if env::var("GITHUB_ACTIONS").ok().as_deref() != Some("true")
            || env::var("FADDA_MFT_PROBE_RUNNER").ok().as_deref() != Some("github-hosted")
        {
            return Err(invalid("probe requires the disposable hosted fixture"));
        }
        let get = |key| env::var(key).map_err(|_| invalid("missing fixture proof"));
        let mount = get("FADDA_MFT_PROBE_LETTER")?;
        let [letter @ b'D'..=b'Z'] = mount.as_bytes() else {
            return Err(invalid("invalid non-system fixture drive letter"));
        };
        let system = env::var("SystemDrive").map_err(|_| invalid("missing system drive"))?;
        if system
            .as_bytes()
            .first()
            .is_some_and(|b| b.eq_ignore_ascii_case(letter))
        {
            return Err(invalid("fixture would target the system drive"));
        }
        let guid = get("FADDA_MFT_PROBE_GUID")?;
        let nonce = get("FADDA_MFT_PROBE_NONCE")?;
        if !is_volume_guid(&guid)
            || nonce.len() != 32
            || !nonce.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(invalid("invalid fixture GUID or nonce"));
        }
        Ok(Self {
            letter: *letter,
            guid,
            nonce,
        })
    }

    fn verify(&self) -> io::Result<u32> {
        let mount = [u16::from(self.letter), u16::from(b':'), u16::from(b'\\'), 0];
        if unsafe { GetDriveTypeW(mount.as_ptr()) } != DRIVE_FIXED {
            return Err(invalid("fixture mount is not a fixed local drive"));
        }
        let mut current = [0u16; 64];
        if unsafe {
            GetVolumeNameForVolumeMountPointW(
                mount.as_ptr(),
                current.as_mut_ptr(),
                current.len() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if !utf16_z(&current)?.eq_ignore_ascii_case(&self.guid) {
            return Err(invalid(
                "fixture mount does not resolve to the expected GUID",
            ));
        }

        // Ask Windows for metadata about the exact verified GUID root. No raw
        // volume handle is ever opened in this probe.
        let root: Vec<u16> = self.guid.encode_utf16().chain(Some(0)).collect();
        let mut fs_name = [0u16; 64];
        let mut label = [0u16; 64];
        let mut serial = 0;
        let ok = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                &mut serial,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let expected_label = format!("FaddaMftProbe-{}", &self.nonce[..8]);
        if utf16_z(&fs_name)? != "NTFS"
            || !utf16_z(&label)?.eq_ignore_ascii_case(&expected_label)
            || serial == 0
        {
            return Err(invalid(
                "fixture label, NTFS type or serial was not verified",
            ));
        }
        // The unique empty marker is created only after the harness verifies its image.
        // Inspect its metadata, never its contents.
        let marker = Path::new(&self.guid).join(format!("FaddaMftProbe-{}.marker", self.nonce));
        let marker_metadata = fs::symlink_metadata(marker)?;
        if !marker_metadata.is_file()
            || marker_metadata.len() != 0
            || marker_metadata.file_attributes() & REPARSE_OR_RECALL != 0
        {
            return Err(invalid("fixture nonce marker was not verified"));
        }
        Ok(serial)
    }
}

/// Only this verified metadata-file wrapper can receive the file retrieval FSCTL.
struct MftHandle {
    file: File,
    name: String,
    serial: u32,
    file_id: u64,
}

impl MftHandle {
    fn open(fixture: &Fixture, serial: u32) -> io::Result<Self> {
        let name = format!("{}$MFT", fixture.guid);
        let file = OpenOptions::new()
            .read(true) // Feasibility of a future read-only file stream, not a read here.
            .share_mode(FILE_SHARE_ALL)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&name)?;
        let (actual_serial, high, low) = handle_file_id(&file)?;
        let file_id = (u64::from(high) << 32) | u64::from(low);
        if serial != actual_serial || file_id == 0 || (file_id & MFT_RECORD_INDEX_MASK) != 0 {
            return Err(invalid(
                "metadata file serial/record identity was not verified",
            ));
        }
        let handle = Self {
            file,
            name,
            serial,
            file_id,
        };
        handle.verify()?;
        Ok(handle)
    }

    fn verify(&self) -> io::Result<()> {
        let metadata = self.file.metadata()?;
        let (serial, high, low) = handle_file_id(&self.file)?;
        let file_id = (u64::from(high) << 32) | u64::from(low);
        if unsafe { GetFileType(raw(&self.file)) } != FILE_TYPE_DISK
            || !metadata.is_file()
            || metadata.file_attributes() & REPARSE_OR_RECALL != 0
            || serial != self.serial
            || file_id != self.file_id
            || !final_guid_name(&self.file)?.eq_ignore_ascii_case(&self.name)
        {
            return Err(invalid(
                "metadata file handle identity did not match the fixture",
            ));
        }
        Ok(())
    }

    fn query_page(&self, mut start_vcn: i64, out: &mut [u8]) -> io::Result<(PageStatus, usize)> {
        let mut actual = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                raw(&self.file),
                FSCTL_GET_RETRIEVAL_POINTERS,
                (&mut start_vcn as *mut i64).cast(),
                std::mem::size_of::<i64>() as u32,
                out.as_mut_ptr().cast(),
                out.len() as u32,
                &mut actual,
                std::ptr::null_mut(),
            )
        };
        let code = if ok == 0 {
            unsafe { GetLastError() }
        } else {
            0
        };
        PageStatus::from_win32(ok != 0, code).map(|status| (status, actual as usize))
    }
}

#[test]
#[ignore = "requires the dedicated disposable hosted NTFS fixture"]
fn hosted_mft_metadata_handle_only() {
    let fixture = Fixture::from_environment().expect("guard: missing disposable fixture proof");
    let serial = fixture
        .verify()
        .expect("guard: fixture identity failed before MFT open");
    let handle = match MftHandle::open(&fixture, serial) {
        Ok(handle) => handle,
        Err(error) => {
            println!("MFT_HANDLE_PROBE status=unavailable stage=metadata_handle detail={error}");
            return;
        }
    };
    println!("MFT_HANDLE_PROBE handle=verified type=disk filesystem=NTFS record=0");
    let extents = collect_extents(|start, buffer| handle.query_page(start, buffer), || false);
    let extents = match extents {
        Ok(extents) => extents,
        Err(error) => {
            println!(
                "MFT_HANDLE_PROBE status=unavailable stage=retrieval_metadata detail={error:?}"
            );
            return;
        }
    };
    if fixture.verify().ok() != Some(serial) || handle.verify().is_err() {
        println!("MFT_HANDLE_PROBE status=unavailable stage=postcheck");
        return;
    }
    let mapped_clusters = extents.iter().map(|extent| extent.clusters).sum::<u64>();
    println!(
        "MFT_HANDLE_PROBE status=available stage=metadata_only extent_count={} mapped_clusters={mapped_clusters} no_content_reads=true",
        extents.len(),
    );
}
