//! Multi-drive discovery and volume statistics for Windows (all fixed & removable drives A:..Z:).
use std::path::Path;

#[derive(Debug, Clone)]
pub struct NativeDriveInfo {
    pub letter: String,
    pub label: String,
    pub filesystem: String,
    pub drive_type: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub is_system_drive: bool,
}

pub fn system_drive_letter() -> char {
    std::env::var("SystemDrive")
        .ok()
        .and_then(|s| s.chars().next())
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('C')
}

#[cfg(any(windows, test))]
fn logical_drive_letters(mask: u32, roots: &[u16]) -> impl Iterator<Item = char> {
    let mask = roots.split(|&ch| ch == 0).fold(mask, |mask, root| {
        let [letter, 58, 92] = root else {
            return mask;
        };
        match u8::try_from(*letter) {
            Ok(letter) if letter.is_ascii_alphabetic() => {
                mask | (1 << (letter.to_ascii_uppercase() - b'A'))
            }
            _ => mask,
        }
    });
    (0..26).filter_map(move |i| (mask & (1 << i) != 0).then_some(char::from(b'A' + i)))
}

#[cfg(windows)]
pub fn enumerate_drives() -> Vec<NativeDriveInfo> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetLogicalDriveStringsW(size: u32, buffer: *mut u16) -> u32;
        fn GetDriveTypeW(lpRootPathName: *const u16) -> u32;
        fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;
        fn GetVolumeInformationW(
            lpRootPathName: *const u16,
            lpVolumeNameBuffer: *mut u16,
            nVolumeNameSize: u32,
            lpVolumeSerialNumber: *mut u32,
            lpMaximumComponentLength: *mut u32,
            lpFileSystemFlags: *mut u32,
            lpFileSystemNameBuffer: *mut u16,
            nFileSystemNameSize: u32,
        ) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(Some(0))
            .collect()
    }

    fn from_wide_buf(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        OsString::from_wide(&buf[..len])
            .to_string_lossy()
            .into_owned()
    }

    let sys = system_drive_letter();
    let mask = unsafe { GetLogicalDrives() };
    let mut roots = [0u16; 26 * 4 + 1];
    let roots_len = unsafe { GetLogicalDriveStringsW(roots.len() as u32, roots.as_mut_ptr()) };
    let roots = roots.get(..roots_len as usize).unwrap_or_default();
    let mut out = Vec::new();

    for letter_ch in logical_drive_letters(mask, roots) {
        let root_str = format!("{}:\\", letter_ch);
        let root_w = wide(&root_str);

        let dtype = unsafe { GetDriveTypeW(root_w.as_ptr()) };
        if !matches!(dtype, 0 | 1 | DRIVE_FIXED | DRIVE_REMOVABLE) {
            continue;
        }

        let mut avail = 0u64;
        let mut total = 0u64;
        let mut free = 0u64;
        let ok = unsafe { GetDiskFreeSpaceExW(root_w.as_ptr(), &mut avail, &mut total, &mut free) };
        if ok == 0 || total == 0 {
            // A discovered drive remains visible even if metadata is unavailable.
            total = 0;
            free = 0;
        }

        let mut vol_name = [0u16; 260];
        let mut fs_name = [0u16; 64];
        let mut serial = 0u32;
        let mut max_comp = 0u32;
        let mut flags = 0u32;
        let _ = unsafe {
            GetVolumeInformationW(
                root_w.as_ptr(),
                vol_name.as_mut_ptr(),
                vol_name.len() as u32,
                &mut serial,
                &mut max_comp,
                &mut flags,
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            )
        };

        let label_raw = from_wide_buf(&vol_name);
        let label = if label_raw.trim().is_empty() {
            if letter_ch == sys {
                "Windows".to_string()
            } else {
                format!("Local Disk ({}:)", letter_ch)
            }
        } else {
            label_raw
        };
        let fs_raw = from_wide_buf(&fs_name);
        let filesystem = if fs_raw.trim().is_empty() {
            "Unknown".to_string()
        } else {
            fs_raw
        };

        let drive_type = match dtype {
            DRIVE_REMOVABLE => "Removable",
            DRIVE_FIXED => "Fixed",
            _ => "Unknown",
        }
        .into();

        let used = total.saturating_sub(free);
        out.push(NativeDriveInfo {
            letter: letter_ch.to_string(),
            label,
            filesystem,
            drive_type,
            total_bytes: total,
            used_bytes: used,
            free_bytes: free,
            is_system_drive: letter_ch == sys,
        });
    }

    out
}

#[cfg(not(windows))]
pub fn enumerate_drives() -> Vec<NativeDriveInfo> {
    vec![NativeDriveInfo {
        letter: "C".into(),
        label: "Linux Host Test".into(),
        filesystem: "EXT4".into(),
        drive_type: "SSD".into(),
        total_bytes: 256 * 1024 * 1024 * 1024,
        used_bytes: 120 * 1024 * 1024 * 1024,
        free_bytes: 136 * 1024 * 1024 * 1024,
        is_system_drive: true,
    }]
}

pub fn get_free_bytes_for_path(path: &Path) -> u64 {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        extern "system" {
            fn GetDiskFreeSpaceExW(
                lpDirectoryName: *const u16,
                lpFreeBytesAvailableToCaller: *mut u64,
                lpTotalNumberOfBytes: *mut u64,
                lpTotalNumberOfFreeBytes: *mut u64,
            ) -> i32;
        }
        let s = path.to_string_lossy();
        let root = if s.len() >= 2 && s.as_bytes()[1] == b':' {
            format!(
                "{}:\\",
                s.chars().next().unwrap_or('C').to_ascii_uppercase()
            )
        } else {
            "C:\\".to_string()
        };
        let w: Vec<u16> = std::ffi::OsStr::new(&root)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let mut avail = 0u64;
        let mut total = 0u64;
        let mut free = 0u64;
        if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) } != 0 {
            return avail;
        }
        0
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        500 * 1024 * 1024 * 1024
    }
}

#[cfg(test)]
mod drive_discovery_tests {
    use super::logical_drive_letters;

    #[cfg(windows)]
    #[test]
    fn discovers_the_provisioned_windows_ci_volume() {
        let Ok(expected) = std::env::var("FADDA_CI_EXPECT_DRIVE") else {
            return;
        };
        let drives = super::enumerate_drives();
        assert!(
            drives
                .iter()
                .any(|d| d.letter.eq_ignore_ascii_case(&expected)),
            "Windows drive discovery missed {expected}: {drives:?}"
        );
    }

    #[test]
    fn combines_mask_and_root_strings_without_duplicates() {
        let roots: Vec<u16> = "g:\\\0C:\\\0nope\0G:\\\0Z:\\\0\0".encode_utf16().collect();
        assert_eq!(
            logical_drive_letters((1 << 2) | (1 << 4), &roots).collect::<String>(),
            "CEGZ"
        );
        assert_eq!(logical_drive_letters(0, &roots).collect::<String>(), "CGZ");
    }
}

#[cfg(test)]
#[path = "disk_space_sample_contract.rs"]
mod disk_space_sample_contract;
