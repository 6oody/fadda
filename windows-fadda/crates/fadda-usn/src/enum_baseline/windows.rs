//! Windows adapter for a caller-selected, read-only local NTFS volume.
use super::{
    enumerate, native_error, Budget, Limits, NativeStage, Record, Reply, SelectedVolume,
    Unavailable,
};
use std::ffi::c_void;
use std::fs::File;
use std::os::windows::io::{AsRawHandle, FromRawHandle};

const FSCTL_ENUM_USN_DATA: u32 = 0x0009_00b3;
const GENERIC_READ: u32 = 0x8000_0000;
const FILE_SHARE_ALL: u32 = 1 | 2 | 4;
const OPEN_EXISTING: u32 = 3;
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const FILE_TYPE_DISK: u32 = 1;
const ERROR_HANDLE_EOF: u32 = 38;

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
    fn GetVolumePathNamesForVolumeNameW(
        guid: *const u16,
        mounts: *mut u16,
        mounts_len: u32,
        returned: *mut u32,
    ) -> i32;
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

fn utf16_z(buf: &[u16]) -> Result<String, Unavailable> {
    let end = buf
        .iter()
        .position(|&unit| unit == 0)
        .ok_or(Unavailable::Malformed)?;
    String::from_utf16(&buf[..end]).map_err(|_| Unavailable::Malformed)
}

fn verify_mount(selection: &SelectedVolume) -> Result<(), Unavailable> {
    let letter = selection.drive_letter();
    let mount = [u16::from(letter), 58, 92, 0];
    if !matches!(
        unsafe { GetDriveTypeW(mount.as_ptr()) },
        DRIVE_FIXED | DRIVE_REMOVABLE
    ) {
        return Err(Unavailable::NotLocalNtfs);
    }
    let mut actual_guid = [0u16; 64];
    if unsafe {
        GetVolumeNameForVolumeMountPointW(
            mount.as_ptr(),
            actual_guid.as_mut_ptr(),
            actual_guid.len() as u32,
        )
    } == 0
    {
        return Err(native_error(NativeStage::VerifyMount, unsafe {
            GetLastError()
        }));
    }
    if !utf16_z(&actual_guid)?.eq_ignore_ascii_case(selection.guid_root()) {
        return Err(Unavailable::IdentityChanged);
    }

    // Require the selected drive root to be a Mount Manager entry for this GUID,
    // not merely a DOS-device alias/Subst pointing into a volume.
    let guid = wide_z(selection.guid_root());
    let mut names = vec![0u16; 32768];
    let mut returned = 0;
    if unsafe {
        GetVolumePathNamesForVolumeNameW(
            guid.as_ptr(),
            names.as_mut_ptr(),
            names.len() as u32,
            &mut returned,
        )
    } == 0
    {
        return Err(native_error(NativeStage::VerifyMount, unsafe {
            GetLastError()
        }));
    }
    let names = names
        .get(..returned as usize)
        .ok_or(Unavailable::Malformed)?;
    if !names.ends_with(&[0, 0]) {
        return Err(Unavailable::Malformed);
    }
    let lower_mount = [u16::from(letter.to_ascii_lowercase()), 58, 92];
    if !names
        .split(|&unit| unit == 0)
        .any(|entry| entry == &mount[..3] || entry == &lower_mount[..])
    {
        return Err(Unavailable::IdentityChanged);
    }

    let mut serial = 0;
    let mut filesystem = [0u16; 64];
    if unsafe {
        GetVolumeInformationW(
            guid.as_ptr(),
            std::ptr::null_mut(),
            0,
            &mut serial,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            filesystem.as_mut_ptr(),
            filesystem.len() as u32,
        )
    } == 0
    {
        return Err(native_error(NativeStage::VerifyMount, unsafe {
            GetLastError()
        }));
    }
    if utf16_z(&filesystem)? != "NTFS" {
        return Err(Unavailable::NotLocalNtfs);
    }
    if serial != selection.expected_serial() {
        return Err(Unavailable::IdentityChanged);
    }
    Ok(())
}

fn open_readonly(selection: &SelectedVolume) -> Result<File, Unavailable> {
    // No trailing slash: this is the already-verified volume, not a directory handle.
    let guid = selection
        .guid_root()
        .strip_suffix('\\')
        .ok_or(Unavailable::InvalidSelection)?;
    let path = wide_z(guid);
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
        return Err(native_error(NativeStage::OpenVolume, unsafe {
            GetLastError()
        }));
    }
    // SAFETY: CreateFileW returned a valid owned HANDLE.
    let volume = unsafe { File::from_raw_handle(handle as _) };
    if unsafe { GetFileType(handle) } != FILE_TYPE_DISK {
        return Err(Unavailable::NotLocalNtfs);
    }
    Ok(volume)
}

fn read_page(volume: &File, cursor: u64, capacity: usize) -> Result<Reply, Unavailable> {
    let mut request = MftEnumDataV0 {
        start_file_reference: cursor,
        low_usn: 0,
        high_usn: i64::MAX,
    };
    let mut returned = 0;
    let mut bytes = vec![0u8; capacity];
    let ok = unsafe {
        DeviceIoControl(
            volume.as_raw_handle() as isize,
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
        return if code == ERROR_HANDLE_EOF && returned == 0 {
            Ok(Reply::End)
        } else {
            Err(native_error(NativeStage::Enumerate, code))
        };
    }
    if returned as usize > bytes.len() {
        return Err(Unavailable::Malformed);
    }
    bytes.truncate(returned as usize);
    Ok(Reply::Page(bytes))
}

pub(super) fn scan(
    selection: &SelectedVolume,
    limits: Limits,
    mut cancelled: impl FnMut() -> bool,
) -> Result<Vec<Record>, Unavailable> {
    verify_mount(selection)?;
    if cancelled() {
        return Err(Unavailable::Cancelled);
    }
    let volume = open_readonly(selection)?;
    verify_mount(selection)?;
    let records = enumerate(
        |cursor| read_page(&volume, cursor, limits.page_bytes),
        &mut cancelled,
        Budget {
            calls: limits.max_calls,
            bytes: limits.max_bytes,
            records: limits.max_records,
        },
    )?;
    verify_mount(selection)?;
    if cancelled() {
        return Err(Unavailable::Cancelled);
    }
    Ok(records)
}
