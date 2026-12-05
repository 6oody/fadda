//! Restrictive G:-only persistence primitives. Never reopen a validated DOS path to write.
use std::{fs::File, io, path::Path};

fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "G: write policy denied path",
    )
}

// Parse before normalization: do not silently discard traversal, stream or device syntax.
fn parts(path: &Path) -> io::Result<Vec<&str>> {
    let s = path.to_str().ok_or_else(denied)?;
    let b = s.as_bytes();
    if b.len() < 4
        || !b[0].eq_ignore_ascii_case(&b'G')
        || b[1] != b':'
        || !matches!(b[2], b'\\' | b'/')
    {
        return Err(denied());
    }
    s[3..]
        .split(['\\', '/'])
        .map(|part| {
            if part.is_empty()
                || part.ends_with([' ', '.'])
                || part
                    .chars()
                    .any(|c| c.is_control() || "<>:\"|?*".contains(c))
            {
                Err(denied())
            } else {
                Ok(part)
            }
        })
        .collect()
}

#[cfg(not(windows))]
fn unavailable(path: &Path) -> io::Error {
    let _ = parts(path);
    denied()
}

#[cfg(not(windows))]
pub fn validate_write_path(path: &Path) -> io::Result<()> {
    Err(unavailable(path))
}

#[cfg(not(windows))]
pub fn open_append(path: &Path) -> io::Result<File> {
    Err(unavailable(path))
}

#[cfg(not(windows))]
pub fn create_dirs(path: &Path) -> io::Result<()> {
    Err(unavailable(path))
}

#[cfg(windows)]
pub use win::validate_write_path;
#[cfg(windows)]
pub use win::{create_dirs, open_append};

#[cfg(windows)]
mod win {
    use super::*;
    use std::{ffi::c_void, mem::size_of, os::windows::io::FromRawHandle, ptr};

    type Handle = *mut c_void;

    #[repr(C)]
    struct UnicodeString {
        length: u16,
        maximum_length: u16,
        buffer: *mut u16,
    }

    #[repr(C)]
    struct ObjectAttributes {
        length: u32,
        root: Handle,
        name: *mut UnicodeString,
        attributes: u32,
        security: Handle,
        qos: Handle,
    }

    #[repr(C)]
    struct IoStatus {
        status_or_pointer: usize,
        information: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn QueryDosDeviceW(name: *const u16, target: *mut u16, size: u32) -> u32;
    }

    #[link(name = "ntdll")]
    extern "system" {
        fn NtCreateFile(
            handle: *mut Handle,
            access: u32,
            attrs: *mut ObjectAttributes,
            status: *mut IoStatus,
            allocation: *const i64,
            file_attrs: u32,
            share: u32,
            disposition: u32,
            options: u32,
            ea: Handle,
            ea_len: u32,
        ) -> i32;
        fn RtlNtStatusToDosError(status: i32) -> u32;
    }

    fn device(letter: u8) -> io::Result<String> {
        let name = [u16::from(letter), u16::from(b':'), 0];
        let mut buf = [0u16; 4096];
        let n = unsafe { QueryDosDeviceW(name.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        if n == 0 {
            return Err(io::Error::last_os_error());
        }
        let end = buf[..n as usize]
            .iter()
            .position(|&x| x == 0)
            .ok_or_else(denied)?;
        let name = String::from_utf16(&buf[..end]).map_err(|_| denied())?;
        let id = name
            .strip_prefix(r"\Device\HarddiskVolume")
            .ok_or_else(denied)?;
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(denied());
        }
        Ok(name)
    }

    fn volume() -> io::Result<String> {
        let g = device(b'G')?;
        if g == device(b'C')? {
            Err(denied())
        } else {
            Ok(g)
        }
    }

    const OPEN: u32 = 1;
    const OPEN_IF: u32 = 3;
    const DIR: u32 = 1;
    const NON_DIR: u32 = 0x40;
    const READ_ATTR: u32 = 0x80;
    const APPEND: u32 = 4;

    fn open(name: &str, access: u32, disposition: u32, options: u32) -> io::Result<File> {
        let mut wide: Vec<u16> = name.encode_utf16().collect();
        let length = u16::try_from(wide.len() * 2).map_err(|_| denied())?;
        let mut string = UnicodeString {
            length,
            maximum_length: length,
            buffer: wide.as_mut_ptr(),
        };
        let mut attrs = ObjectAttributes {
            length: size_of::<ObjectAttributes>() as u32,
            root: ptr::null_mut(),
            name: &mut string,
            attributes: 0x40 | 0x1000, // OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE
            security: ptr::null_mut(),
            qos: ptr::null_mut(),
        };
        let mut handle = ptr::null_mut();
        let mut ios = IoStatus {
            status_or_pointer: 0,
            information: 0,
        };
        let status = unsafe {
            NtCreateFile(
                &mut handle,
                access | 0x0010_0000, // SYNCHRONIZE
                &mut attrs,
                &mut ios,
                ptr::null(),
                0,
                3, // FILE_SHARE_READ | FILE_SHARE_WRITE; no delete sharing
                disposition,
                options | 0x20, // FILE_SYNCHRONOUS_IO_NONALERT
                ptr::null_mut(),
                0,
            )
        };
        if status != 0 {
            let err = unsafe { RtlNtStatusToDosError(status) };
            return Err(io::Error::from_raw_os_error(err as i32));
        }
        // SAFETY: synchronous successful NtCreateFile transferred one owned handle.
        Ok(unsafe { File::from_raw_handle(handle) })
    }

    fn push(name: &mut String, part: &str) {
        name.push('\\');
        name.push_str(part);
    }

    /// Check an EXISTING candidate without obtaining a writable handle.
    /// Not an ACL guarantee or a capability for a subsequent path-based mutation.
    pub fn validate_write_path(path: &Path) -> io::Result<()> {
        let parts = parts(path)?;
        let mut name = volume()?;
        for p in parts {
            push(&mut name, p);
        }
        open(&name, READ_ATTR, OPEN, 0).map(drop)
    }

    pub fn open_append(path: &Path) -> io::Result<File> {
        let parts = parts(path)?;
        let mut name = volume()?;
        for p in parts {
            push(&mut name, p);
        }
        open(&name, APPEND, OPEN_IF, NON_DIR)
    }

    pub fn create_dirs(path: &Path) -> io::Result<()> {
        let parts = parts(path)?;
        let mut name = volume()?;
        let last = parts.len() - 1;
        for (i, p) in parts.into_iter().enumerate() {
            push(&mut name, p);
            // Require add-file and add-subdirectory rights on the selected root.
            let access = if i == last {
                READ_ATTR | 2 | 4
            } else {
                READ_ATTR
            };
            drop(open(&name, access, OPEN_IF, DIR)?);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_other_volumes_and_ambiguous_names() {
        for p in [
            r"C:\a",
            r"D:\a",
            r"G:a",
            r"\a",
            r"a",
            r"\\server\share\a",
            r"\\?\G:\a",
            r"G:\",
            r"G:\..\a",
            r"G:\a:b",
            r"G:\x. \y",
        ] {
            assert!(parts(Path::new(p)).is_err(), "{p}");
        }
        assert!(parts(Path::new(r"g:\FaddaData\audit.jsonl")).is_ok());
    }

    #[cfg(not(windows))]
    #[test]
    fn no_host_temp_fallback() {
        assert!(create_dirs(Path::new(r"G:\FaddaData")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn explicit_c_is_denied_without_creating_a_probe() {
        assert!(open_append(Path::new(r"C:\fadda-must-not-create")).is_err());
    }
}
