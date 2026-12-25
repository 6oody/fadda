//! Restrictive G:-only persistence primitives. Never reopen a validated DOS path to write.
use std::{fs::File, io, path::Path};

fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "G: write policy denied path",
    )
}

fn is_reserved_dos_name(stem: &str) -> bool {
    let b = stem.as_bytes();
    match b.len() {
        3 => {
            stem.eq_ignore_ascii_case("CON")
                || stem.eq_ignore_ascii_case("PRN")
                || stem.eq_ignore_ascii_case("AUX")
                || stem.eq_ignore_ascii_case("NUL")
        }
        4 => {
            (b[..3].eq_ignore_ascii_case(b"COM") || b[..3].eq_ignore_ascii_case(b"LPT"))
                && matches!(b[3], b'1'..=b'9')
        }
        // Windows also reserves COM/LPT followed by superscript 1, 2, or 3.
        // Match exact UTF-8 bytes; do not normalize any other Unicode names.
        5 => {
            (b[..3].eq_ignore_ascii_case(b"COM") || b[..3].eq_ignore_ascii_case(b"LPT"))
                && b[3] == 0xc2
                && matches!(b[4], 0xb9 | 0xb2 | 0xb3)
        }
        _ => false,
    }
}

/// Validate a single relative path component (no traversal, stream, trailing dot/space, or DOS device).
pub fn validate_component(part: &str) -> io::Result<&str> {
    if part.is_empty()
        || part == "."
        || part == ".."
        || part.ends_with([' ', '.'])
        || part
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        return Err(denied());
    }
    let stem = part.split('.').next().unwrap_or(part);
    if is_reserved_dos_name(stem) {
        return Err(denied());
    }
    Ok(part)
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
    s[3..].split(['\\', '/']).map(validate_component).collect()
}

#[cfg(not(windows))]
fn unavailable(path: &Path) -> io::Error {
    let _ = parts(path);
    denied()
}

#[cfg(not(windows))]
pub struct GuardedDir {
    _private: (),
}

#[cfg(not(windows))]
impl GuardedDir {
    pub fn path(&self) -> &Path {
        unreachable!("GuardedDir cannot be constructed on non-Windows hosts")
    }

    pub fn create_subdir_exclusive(&self, name: &str) -> io::Result<GuardedDir> {
        let _ = validate_component(name)?;
        Err(denied())
    }

    pub fn create_file_exclusive(&self, name: &str) -> io::Result<File> {
        let _ = validate_component(name)?;
        Err(denied())
    }

    pub fn file_id(&self) -> io::Result<(u32, u32, u32)> {
        Err(denied())
    }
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

#[cfg(not(windows))]
pub fn create_dir_exclusive(path: &Path) -> io::Result<GuardedDir> {
    Err(unavailable(path))
}

#[cfg(not(windows))]
pub fn open_dir_existing(path: &Path) -> io::Result<GuardedDir> {
    Err(unavailable(path))
}

#[cfg(not(windows))]
pub fn handle_file_id(_file: &File) -> io::Result<(u32, u32, u32)> {
    Err(denied())
}

#[cfg(not(windows))]
pub fn write_atomic_replace(path: &Path, _data: &[u8]) -> io::Result<()> {
    Err(unavailable(path))
}

#[cfg(not(windows))]
pub fn remove_tree_guarded(path: &Path) -> io::Result<()> {
    Err(unavailable(path))
}

#[cfg(not(windows))]
pub fn rename_no_replace(src: &Path, _dst: &Path) -> io::Result<()> {
    Err(unavailable(src))
}

#[cfg(not(windows))]
pub fn read_small_regular_file(path: &Path, _max_bytes: usize) -> io::Result<Vec<u8>> {
    Err(unavailable(path))
}

#[cfg(windows)]
pub use win::{
    create_dir_exclusive, create_dirs, handle_file_id, open_append, open_dir_existing,
    read_small_regular_file, remove_tree_guarded, rename_no_replace, validate_write_path,
    write_atomic_replace, GuardedDir,
};

#[cfg(any(windows, test))]
mod small_read_policy {
    // NtCreateFile CreateOptions, not Win32 FILE_FLAG_* values.
    const NON_DIRECTORY_FILE: u32 = 0x40;
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const OPEN_NO_RECALL: u32 = 0x0040_0000;
    pub(super) const NT_OPEN_OPTIONS: u32 =
        NON_DIRECTORY_FILE | OPEN_REPARSE_POINT | OPEN_NO_RECALL;

    const DIRECTORY: u32 = 0x10;
    const DEVICE: u32 = 0x40;
    const REPARSE_POINT: u32 = 0x400;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x0004_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

    const UNAVAILABLE: u32 =
        DIRECTORY | DEVICE | REPARSE_POINT | OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS;

    pub(super) fn permits(attrs: u32, links: u32) -> bool {
        links == 1 && attrs & UNAVAILABLE == 0
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::{
        ffi::c_void,
        io::Write,
        mem::size_of,
        os::windows::io::{AsRawHandle, FromRawHandle},
        path::PathBuf,
        ptr,
        time::{SystemTime, UNIX_EPOCH},
    };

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

    #[repr(C)]
    struct ByHandleFileInformation {
        dw_file_attributes: u32,
        ft_creation_time: [u32; 2],
        ft_last_access_time: [u32; 2],
        ft_last_write_time: [u32; 2],
        dw_volume_serial_number: u32,
        n_file_size_high: u32,
        n_file_size_low: u32,
        n_number_of_links: u32,
        n_file_index_high: u32,
        n_file_index_low: u32,
    }

    #[repr(C)]
    struct FileBasicInfo {
        creation_time: i64,
        last_access_time: i64,
        last_write_time: i64,
        change_time: i64,
        file_attributes: u32,
    }

    #[repr(C)]
    struct FileDispositionInfo {
        delete_file: u8,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn QueryDosDeviceW(name: *const u16, target: *mut u16, size: u32) -> u32;
        fn GetFileInformationByHandle(
            h_file: Handle,
            lp_file_information: *mut ByHandleFileInformation,
        ) -> i32;
        fn SetFileInformationByHandle(
            h_file: Handle,
            file_information_class: i32,
            lp_file_information: *const c_void,
            dw_buffer_size: u32,
        ) -> i32;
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
        fn NtSetInformationFile(
            file_handle: Handle,
            io_status_block: *mut IoStatus,
            file_information: *const c_void,
            length: u32,
            file_information_class: u32,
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
    const CREATE: u32 = 2;
    const OPEN_IF: u32 = 3;
    const DIR: u32 = 1;
    const NON_DIR: u32 = 0x40;
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_LIST_DIRECTORY: u32 = 1;
    const FILE_ADD_FILE: u32 = 2;
    const FILE_ADD_SUBDIRECTORY: u32 = 4;
    const APPEND: u32 = 4;
    const READ_ATTR: u32 = 0x80;
    const WRITE_ATTR: u32 = 0x100;
    const DELETE_RIGHT: u32 = 0x0001_0000;
    const FILE_GENERIC_WRITE_MASK: u32 = 0x0012_0116;
    const FILE_ATTRIBUTE_READONLY: u32 = 0x1;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    const FILE_BASIC_INFO_CLASS: i32 = 0;
    const FILE_DISPOSITION_INFO_CLASS: i32 = 4;
    const FILE_RENAME_INFORMATION_CLASS: u32 = 10;

    fn open_with_root(
        root: Handle,
        name: &str,
        access: u32,
        disposition: u32,
        options: u32,
        file_attrs: u32,
        share: u32,
    ) -> io::Result<File> {
        let mut wide: Vec<u16> = name.encode_utf16().collect();
        let length = u16::try_from(wide.len() * 2).map_err(|_| denied())?;
        let mut string = UnicodeString {
            length,
            maximum_length: length,
            buffer: wide.as_mut_ptr(),
        };
        let mut attrs = ObjectAttributes {
            length: size_of::<ObjectAttributes>() as u32,
            root,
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
                file_attrs,
                share,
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

    fn open(name: &str, access: u32, disposition: u32, options: u32) -> io::Result<File> {
        open_with_root(
            ptr::null_mut(),
            name,
            access,
            disposition,
            options,
            0,
            7, // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
        )
    }

    fn push(name: &mut String, part: &str) {
        name.push('\\');
        name.push_str(part);
    }

    fn set_delete_on_close(file: &File) -> io::Result<()> {
        let disp = FileDispositionInfo { delete_file: 1 };
        let ok = unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle() as Handle,
                FILE_DISPOSITION_INFO_CLASS,
                (&disp as *const FileDispositionInfo).cast::<c_void>(),
                size_of::<FileDispositionInfo>() as u32,
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn file_info_by_handle(file: &File) -> io::Result<ByHandleFileInformation> {
        let mut info = unsafe { core::mem::zeroed::<ByHandleFileInformation>() };
        let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle() as Handle, &mut info) };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(info)
        }
    }

    pub fn handle_file_id(file: &File) -> io::Result<(u32, u32, u32)> {
        let info = file_info_by_handle(file)?;
        Ok((
            info.dw_volume_serial_number,
            info.n_file_index_high,
            info.n_file_index_low,
        ))
    }

    pub struct GuardedDir {
        handle: File,
        path: PathBuf,
    }

    impl GuardedDir {
        pub fn path(&self) -> &Path {
            &self.path
        }

        pub fn create_subdir_exclusive(&self, name: &str) -> io::Result<GuardedDir> {
            let clean = validate_component(name)?;
            let handle = open_with_root(
                self.handle.as_raw_handle() as Handle,
                clean,
                READ_ATTR
                    | FILE_LIST_DIRECTORY
                    | FILE_ADD_FILE
                    | FILE_ADD_SUBDIRECTORY
                    | DELETE_RIGHT,
                CREATE,
                DIR,
                FILE_ATTRIBUTE_DIRECTORY,
                3,
            )?;
            Ok(GuardedDir {
                handle,
                path: self.path.join(clean),
            })
        }

        pub fn create_file_exclusive(&self, name: &str) -> io::Result<File> {
            let clean = validate_component(name)?;
            open_with_root(
                self.handle.as_raw_handle() as Handle,
                clean,
                FILE_GENERIC_WRITE_MASK | DELETE_RIGHT,
                CREATE,
                NON_DIR,
                FILE_ATTRIBUTE_NORMAL,
                3,
            )
        }

        pub fn file_id(&self) -> io::Result<(u32, u32, u32)> {
            handle_file_id(&self.handle)
        }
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
                READ_ATTR | FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY
            } else {
                READ_ATTR
            };
            drop(open(&name, access, OPEN_IF, DIR)?);
        }
        Ok(())
    }

    pub fn create_dir_exclusive(path: &Path) -> io::Result<GuardedDir> {
        let parts = parts(path)?;
        let mut name = volume()?;
        let last = parts.len() - 1;
        let parent_handle = if last == 0 {
            let mut root_name = name.clone();
            root_name.push('\\');
            open(&root_name, READ_ATTR | FILE_ADD_SUBDIRECTORY, OPEN, DIR)?
        } else {
            let mut dir_handle = None;
            for (i, p) in parts[..last].iter().enumerate() {
                push(&mut name, p);
                let access = if i + 1 == last {
                    READ_ATTR | FILE_ADD_SUBDIRECTORY
                } else {
                    READ_ATTR
                };
                dir_handle = Some(open(&name, access, OPEN_IF, DIR)?);
            }
            dir_handle.ok_or_else(denied)?
        };
        let leaf = parts[last];
        let handle = open_with_root(
            parent_handle.as_raw_handle() as Handle,
            leaf,
            READ_ATTR | FILE_LIST_DIRECTORY | FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY | DELETE_RIGHT,
            CREATE,
            DIR,
            FILE_ATTRIBUTE_DIRECTORY,
            3,
        )?;
        Ok(GuardedDir {
            handle,
            path: path.to_path_buf(),
        })
    }

    pub fn open_dir_existing(path: &Path) -> io::Result<GuardedDir> {
        let parts = parts(path)?;
        let mut name = volume()?;
        for p in parts {
            push(&mut name, p);
        }
        let handle = open(&name, READ_ATTR, OPEN, DIR)?;
        Ok(GuardedDir {
            handle,
            path: path.to_path_buf(),
        })
    }

    /// Read a small ordinary single-link file on verified G:, requesting no-follow/no-recall.
    /// The handle attribute gate can only reject attributes the filesystem reports.
    pub fn read_small_regular_file(path: &Path, max_bytes: usize) -> io::Result<Vec<u8>> {
        use std::io::Read;

        let parts = parts(path)?;
        let mut name = volume()?;
        for part in parts {
            push(&mut name, part);
        }
        let file = open_with_root(
            ptr::null_mut(),
            &name,
            READ_ATTR | 1, // FILE_READ_DATA
            OPEN,
            small_read_policy::NT_OPEN_OPTIONS,
            0,
            1, // FILE_SHARE_READ: reject conflicting write/delete handles.
        )?;
        let info = file_info_by_handle(&file)?;
        // RECALL_ON_OPEN may only appear in enumeration metadata. Neither this gate
        // nor the open flag constitutes a provider-independent hydration guarantee.
        if !small_read_policy::permits(info.dw_file_attributes, info.n_number_of_links) {
            return Err(denied());
        }
        let limit = u64::try_from(max_bytes)
            .ok()
            .and_then(|n| n.checked_add(1))
            .ok_or_else(denied)?;
        let mut bytes = Vec::new();
        file.take(limit).read_to_end(&mut bytes)?;
        if bytes.len() > max_bytes {
            return Err(denied());
        }
        Ok(bytes)
    }

    pub fn write_atomic_replace(path: &Path, data: &[u8]) -> io::Result<()> {
        let parts = parts(path)?;
        let mut name = volume()?;
        let last = parts.len() - 1;
        let parent_handle = if last == 0 {
            let mut root_name = name.clone();
            root_name.push('\\');
            open(
                &root_name,
                READ_ATTR | FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY,
                OPEN,
                DIR,
            )?
        } else {
            let mut dir_handle = None;
            for (i, p) in parts[..last].iter().enumerate() {
                push(&mut name, p);
                let access = if i + 1 == last {
                    READ_ATTR | FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY
                } else {
                    READ_ATTR
                };
                dir_handle = Some(open(&name, access, OPEN_IF, DIR)?);
            }
            dir_handle.ok_or_else(denied)?
        };

        let leaf = parts[last];
        let leaf_prefix: String = leaf.chars().take(120).collect();
        let pid = std::process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_name = format!(".{leaf_prefix}.{pid}.{nanos}.tmp");
        validate_component(&tmp_name)?;

        let mut tmp_file = open_with_root(
            parent_handle.as_raw_handle() as Handle,
            &tmp_name,
            FILE_GENERIC_WRITE_MASK | DELETE_RIGHT,
            CREATE,
            NON_DIR,
            FILE_ATTRIBUTE_NORMAL,
            7,
        )?;

        if let Err(e) = tmp_file.write_all(data).and_then(|_| tmp_file.sync_all()) {
            let _ = set_delete_on_close(&tmp_file);
            return Err(e);
        }

        let leaf_u16: Vec<u16> = leaf.encode_utf16().collect();
        let leaf_bytes = u32::try_from(leaf_u16.len() * 2).map_err(|_| {
            let _ = set_delete_on_close(&tmp_file);
            denied()
        })?;
        // 8-byte-aligned FILE_RENAME_INFORMATION buffer:
        // offset 0: ReplaceIfExists (1), offset 8: RootDirectory, offset 16: FileNameLength, offset 20: FileName + NUL
        let total_bytes = 20 + (leaf_u16.len() + 1) * 2;
        let mut aligned = vec![0u64; total_bytes.div_ceil(8)];
        let buf = unsafe {
            core::slice::from_raw_parts_mut(aligned.as_mut_ptr().cast::<u8>(), aligned.len() * 8)
        };
        buf[0] = 1;
        let root_val = parent_handle.as_raw_handle() as usize;
        buf[8..16].copy_from_slice(&root_val.to_le_bytes());
        buf[16..20].copy_from_slice(&leaf_bytes.to_le_bytes());
        for (idx, ch) in leaf_u16.iter().enumerate() {
            let off = 20 + idx * 2;
            buf[off..off + 2].copy_from_slice(&ch.to_le_bytes());
        }

        let mut ios = IoStatus {
            status_or_pointer: 0,
            information: 0,
        };
        let status = unsafe {
            NtSetInformationFile(
                tmp_file.as_raw_handle() as Handle,
                &mut ios,
                buf.as_ptr().cast::<c_void>(),
                total_bytes as u32,
                FILE_RENAME_INFORMATION_CLASS,
            )
        };
        if status != 0 {
            let err = unsafe { RtlNtStatusToDosError(status) };
            let _ = set_delete_on_close(&tmp_file);
            return Err(io::Error::from_raw_os_error(err as i32));
        }
        Ok(())
    }

    /// Atomically relocate an item on verified G: to a never-overwritten name.
    /// This checks the moved leaf and the destination parent, not tree contents.
    pub fn rename_no_replace(src: &Path, dst: &Path) -> io::Result<()> {
        const FILE_TRAVERSE: u32 = 0x20;
        let src_parts = parts(src)?;
        let dst_parts = parts(dst)?;
        let device = volume()?;
        let mut src_name = device.clone();
        for segment in src_parts {
            push(&mut src_name, segment);
        }

        let mut parent_name = device;
        let (leaf, parents) = dst_parts.split_last().ok_or_else(denied)?;
        for segment in parents {
            push(&mut parent_name, segment);
        }
        if parents.is_empty() {
            parent_name.push('\\');
        }
        let parent = open_with_root(
            ptr::null_mut(),
            &parent_name,
            READ_ATTR | FILE_TRAVERSE,
            OPEN,
            DIR | OPEN_REPARSE_POINT,
            0,
            3, // Allow reads/writes, not delete/rename of this parent.
        )?;
        let source = open_with_root(
            ptr::null_mut(),
            &src_name,
            DELETE_RIGHT | READ_ATTR,
            OPEN,
            OPEN_REPARSE_POINT,
            0,
            1, // No concurrent write/delete handles to the moved leaf.
        )?;
        let parent_info = file_info_by_handle(&parent)?;
        let source_info = file_info_by_handle(&source)?;
        if (parent_info.dw_file_attributes | source_info.dw_file_attributes)
            & FILE_ATTRIBUTE_REPARSE_POINT
            != 0
            || parent_info.dw_volume_serial_number != source_info.dw_volume_serial_number
        {
            return Err(denied());
        }

        #[repr(C)]
        struct FileRenameInformation {
            replace_or_flags: u32,
            root_directory: Handle,
            file_name_length: u32,
            file_name: [u16; 1],
        }
        const ROOT: usize = std::mem::offset_of!(FileRenameInformation, root_directory);
        const LENGTH: usize = std::mem::offset_of!(FileRenameInformation, file_name_length);
        const NAME: usize = std::mem::offset_of!(FileRenameInformation, file_name);
        let wide: Vec<u16> = leaf.encode_utf16().collect();
        let name_len = u32::try_from(wide.len() * 2).map_err(|_| denied())?;
        let total = size_of::<FileRenameInformation>() + (wide.len() + 1) * 2;
        let total_u32 = u32::try_from(total).map_err(|_| denied())?;
        let mut aligned = vec![0usize; total.div_ceil(size_of::<usize>())];
        // SAFETY: the vector owns the aligned initialized buffer for the whole call.
        let buf = unsafe {
            core::slice::from_raw_parts_mut(
                aligned.as_mut_ptr().cast::<u8>(),
                aligned.len() * size_of::<usize>(),
            )
        };
        // The first field is zero (ReplaceIfExists = FALSE).
        buf[ROOT..ROOT + size_of::<usize>()]
            .copy_from_slice(&(parent.as_raw_handle() as usize).to_ne_bytes());
        buf[LENGTH..LENGTH + size_of::<u32>()].copy_from_slice(&name_len.to_ne_bytes());
        for (index, unit) in wide.into_iter().enumerate() {
            let offset = NAME + index * 2;
            buf[offset..offset + 2].copy_from_slice(&unit.to_ne_bytes());
        }
        let mut ios = IoStatus {
            status_or_pointer: 0,
            information: 0,
        };
        let status = unsafe {
            NtSetInformationFile(
                source.as_raw_handle() as Handle,
                &mut ios,
                buf.as_ptr().cast::<c_void>(),
                total_u32,
                FILE_RENAME_INFORMATION_CLASS,
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(
                unsafe { RtlNtStatusToDosError(status) } as i32,
            ))
        }
    }

    fn clear_readonly_if_needed(handle: &File, attrs: u32) -> io::Result<()> {
        if (attrs & FILE_ATTRIBUTE_READONLY) == 0 {
            return Ok(());
        }
        let cleaned = attrs & !FILE_ATTRIBUTE_READONLY;
        let new_attrs = if cleaned == 0 {
            FILE_ATTRIBUTE_NORMAL
        } else {
            cleaned
        };
        let info = FileBasicInfo {
            creation_time: 0,
            last_access_time: 0,
            last_write_time: 0,
            change_time: 0,
            file_attributes: new_attrs,
        };
        let ok = unsafe {
            SetFileInformationByHandle(
                handle.as_raw_handle() as Handle,
                FILE_BASIC_INFO_CLASS,
                (&info as *const FileBasicInfo).cast::<c_void>(),
                size_of::<FileBasicInfo>() as u32,
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn is_safe_child_name(name: &str) -> bool {
        !name.is_empty()
            && name != "."
            && name != ".."
            && !name.contains('\\')
            && !name.contains('/')
            && !name.contains('\0')
    }

    fn remove_handle_tree(
        cur_path: &Path,
        root_handle: Handle,
        leaf_name: Option<&str>,
        full_nt: Option<&str>,
    ) -> io::Result<()> {
        let target = match (leaf_name, full_nt) {
            (Some(leaf), _) => open_with_root(
                root_handle,
                leaf,
                DELETE_RIGHT | READ_ATTR | WRITE_ATTR,
                OPEN,
                OPEN_REPARSE_POINT,
                0,
                7,
            )?,
            (None, Some(nt)) => open_with_root(
                ptr::null_mut(),
                nt,
                DELETE_RIGHT | READ_ATTR | WRITE_ATTR,
                OPEN,
                OPEN_REPARSE_POINT,
                0,
                7,
            )?,
            _ => return Err(denied()),
        };

        let info = file_info_by_handle(&target)?;
        let attrs = info.dw_file_attributes;
        let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
        let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;

        if is_reparse || !is_dir {
            clear_readonly_if_needed(&target, attrs)?;
            return set_delete_on_close(&target);
        }

        drop(target);

        let dir_handle = match (leaf_name, full_nt) {
            (Some(leaf), _) => open_with_root(
                root_handle,
                leaf,
                DELETE_RIGHT | READ_ATTR | WRITE_ATTR | FILE_LIST_DIRECTORY,
                OPEN,
                DIR | OPEN_REPARSE_POINT,
                0,
                7,
            )?,
            (None, Some(nt)) => open_with_root(
                ptr::null_mut(),
                nt,
                DELETE_RIGHT | READ_ATTR | WRITE_ATTR | FILE_LIST_DIRECTORY,
                OPEN,
                DIR | OPEN_REPARSE_POINT,
                0,
                7,
            )?,
            _ => return Err(denied()),
        };

        let dir_info = file_info_by_handle(&dir_handle)?;
        if (dir_info.dw_file_attributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            clear_readonly_if_needed(&dir_handle, dir_info.dw_file_attributes)?;
            return set_delete_on_close(&dir_handle);
        }

        let mut children = Vec::new();
        for entry in std::fs::read_dir(cur_path)? {
            let entry = entry?;
            let fname = entry.file_name();
            let name = fname.to_str().ok_or_else(denied)?;
            if !is_safe_child_name(name) {
                return Err(denied());
            }
            children.push(name.to_string());
        }

        for child in children {
            remove_handle_tree(
                &cur_path.join(&child),
                dir_handle.as_raw_handle() as Handle,
                Some(&child),
                None,
            )?;
        }

        clear_readonly_if_needed(&dir_handle, dir_info.dw_file_attributes)?;
        set_delete_on_close(&dir_handle)
    }

    pub fn remove_tree_guarded(path: &Path) -> io::Result<()> {
        let parts = parts(path)?;
        let mut name = volume()?;
        for p in parts {
            push(&mut name, p);
        }
        remove_handle_tree(path, ptr::null_mut(), None, Some(&name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_evidence_read_requires_known_single_link_ordinary_metadata() {
        const ARCHIVE: u32 = 0x20;
        assert!(small_read_policy::permits(ARCHIVE, 1));
        assert!(!small_read_policy::permits(ARCHIVE, 0));
        assert!(!small_read_policy::permits(ARCHIVE, 2));
        for flag in [0x10, 0x40, 0x400, 0x1000, 0x0004_0000, 0x0040_0000] {
            assert!(!small_read_policy::permits(ARCHIVE | flag, 1), "{flag:#x}");
        }
        assert_eq!(small_read_policy::NT_OPEN_OPTIONS, 0x0060_0040);
    }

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
            r"G:\CON",
            r"G:\nul.txt",
            r"G:\COM1",
            r"G:\.",
        ] {
            assert!(parts(Path::new(p)).is_err(), "{p}");
        }
        assert!(parts(Path::new(r"g:\FaddaData\audit.jsonl")).is_ok());
    }

    #[test]
    fn superscript_dos_devices_are_refused_in_every_path_component() {
        for prefix in ["COM", "com", "CoM", "LPT", "lpt", "LpT"] {
            for digit in ['¹', '²', '³'] {
                for extension in ["", ".txt", ".tar.gz"] {
                    let component = format!("{prefix}{digit}{extension}");
                    assert_eq!(
                        validate_component(&component).unwrap_err().kind(),
                        io::ErrorKind::PermissionDenied,
                        "{component}"
                    );
                    for path in [
                        format!(r"G:\fixture\{component}"),
                        format!(r"G:\{component}\sample.txt"),
                        format!("g:/fixture/{component}/sample.txt"),
                    ] {
                        assert_eq!(
                            parts(Path::new(&path)).unwrap_err().kind(),
                            io::ErrorKind::PermissionDenied,
                            "{path}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn superscript_dos_device_gate_preserves_other_exact_unicode_names() {
        for component in [
            "COM⁰.txt",
            "COM⁴.txt",
            "COM４.txt",
            "COM١.txt",
            "COM¹².txt",
            "COM¹notes.txt",
            "notesCOM¹.txt",
            "COM10.txt",
            "LPT⁴.txt",
            "LPT₁.txt",
            "LPT²-report.txt",
            "ＣＯＭ¹.txt",
            "صورة¹.txt",
            "ışık.txt",
            "ملف-😀.txt",
            "a.COM¹.txt",
        ] {
            assert_eq!(validate_component(component).unwrap(), component);
            let path = format!(r"G:\fixture\{component}\sample.txt");
            assert_eq!(
                parts(Path::new(&path)).unwrap(),
                vec!["fixture", component, "sample.txt"]
            );
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn no_host_temp_fallback() {
        assert!(create_dirs(Path::new(r"G:\FaddaData")).is_err());
        assert!(create_dir_exclusive(Path::new(r"G:\FaddaData")).is_err());
        assert!(write_atomic_replace(Path::new(r"G:\FaddaData\a.txt"), b"x").is_err());
        assert!(remove_tree_guarded(Path::new(r"G:\FaddaData")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn explicit_c_is_denied_without_creating_a_probe() {
        assert!(open_append(Path::new(r"C:\fadda-must-not-create")).is_err());
        assert!(create_dir_exclusive(Path::new(r"C:\fadda-must-not-create-dir")).is_err());
        assert!(write_atomic_replace(Path::new(r"C:\fadda-must-not-write.txt"), b"x").is_err());
        assert!(remove_tree_guarded(Path::new(r"C:\Windows")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn guarded_g_primitives_create_append_replace_and_remove_cleanly() {
        use std::io::Write;
        use std::path::PathBuf;
        use std::time::{SystemTime, UNIX_EPOCH};

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = PathBuf::from(format!(
            r"G:\FaddaWriteGuardTest_{}_{}",
            std::process::id(),
            nanos
        ));

        let dir = create_dir_exclusive(&root).expect("create_dir_exclusive on G: must pass");
        assert!(
            create_dir_exclusive(&root).is_err(),
            "second exclusive acquire must fail"
        );
        assert!(dir.create_subdir_exclusive("..").is_err());

        let sub = dir.create_subdir_exclusive("sub").expect("subdir");
        {
            let mut f = sub.create_file_exclusive("payload.bin").expect("file");
            f.write_all(b"hello").unwrap();
        }

        // An ordinary, single-link payload remains readable within the evidence cap.
        let read_path = root.join("sub").join("payload.bin");
        assert_eq!(read_small_regular_file(&read_path, 5).unwrap(), b"hello");
        assert!(read_small_regular_file(&read_path, 4).is_err());

        let atomic_path = root.join("sub").join("manifest.txt");
        write_atomic_replace(&atomic_path, b"first").expect("atomic create");
        write_atomic_replace(&atomic_path, b"second").expect("atomic replace");
        assert_eq!(std::fs::read(&atomic_path).unwrap(), b"second");

        let append_path = root.join("audit.jsonl");
        {
            let mut af = open_append(&append_path).expect("open_append");
            af.write_all(b"line1\n").unwrap();
        }
        {
            let mut af = open_append(&append_path).expect("open_append 2");
            af.write_all(b"line2\n").unwrap();
        }
        assert_eq!(std::fs::read(&append_path).unwrap(), b"line1\nline2\n");

        // Mark a file read-only to prove remove_tree_guarded clears readonly and deletes cleanly
        let ro_path = root.join("sub").join("payload.bin");
        let mut perms = std::fs::metadata(&ro_path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&ro_path, perms).unwrap();

        drop(sub);
        drop(dir);
        remove_tree_guarded(&root).expect("remove_tree_guarded must succeed");
        assert!(!root.exists());
    }
}
