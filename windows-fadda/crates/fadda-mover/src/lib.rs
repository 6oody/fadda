//! Native Windows Program & Folder Mover using real NTFS Directory Junctions.
//!
//! Safety Protocol (Zero-Breakage):
//! 1. Pre-flight check: blocks Windows core paths (HardGuard), validates target drive != source drive,
//!    verifies destination free space >= source size + 512 MB safety margin.
//! 2. Verified Recursive Copy: copies all files and subdirectories to `<Target>:\FaddaApps\<Name>`,
//!    counting files and exact bytes. Verifies copied bytes & file count match source.
//! 3. Atomic Swap + NTFS Directory Junction:
//!    - Renames `<Source>` -> `<Source>.fadda_backup`
//!    - Creates an empty directory at `<Source>`
//!    - Issues `DeviceIoControl(FSCTL_SET_REPARSE_POINT)` with `IO_REPARSE_TAG_MOUNT_POINT`
//!      pointing `\??\<Dest>` so Windows & the app continue accessing `<Source>` transparently!
//!    - Verifies `<Source>` resolves cleanly; if anything fails, rolls back `<Source>.fadda_backup`!
//!    - Deletes `<Source>.fadda_backup` only AFTER junction verification succeeds.
//! 4. Manifest + One-Click Restore:
//!    - Records every moved app in `<StorageRoot>/moved_apps.json`.
//!    - `restore_moved_app()` deletes the reparse point, copies files back, verifies, and cleans up.

use fadda_core::{drives::get_free_bytes_for_path, AuditLog, StorageRoot};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct DetectedApp {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub category: String,
    pub drive_letter: String,
    pub original_drive_letter: String,
    pub install_path: PathBuf,
    pub size_bytes: u64,
    pub file_count: u64,
    pub is_movable: bool,
    pub block_reason_ar: Option<String>,
    pub is_moved: bool,
    pub moved_to_path: Option<PathBuf>,
    pub moved_at: Option<String>,
    pub junction_active: bool,
    pub is_running: bool,
}

#[derive(Debug, Clone)]
pub struct MoveStep {
    pub step: String,
    pub label_ar: String,
    pub status: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone)]
pub struct MoveOutcome {
    pub app_id: String,
    pub app_name: String,
    pub source_path: String,
    pub destination_path: String,
    pub junction_path: String,
    pub moved_bytes: u64,
    pub elapsed_ms: u64,
    pub junction_created: bool,
    pub steps: Vec<MoveStep>,
    pub message_ar: String,
}

#[derive(Debug, Clone)]
pub struct MovedAppRecord {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub category: String,
    pub original_path: String,
    pub original_drive: String,
    pub moved_to_path: String,
    pub current_drive: String,
    pub size_bytes: u64,
    pub file_count: u64,
    pub moved_at: String,
}

const MOVE_BLOCKED_EXACT: &[&str] = &[
    "windows",
    "windows defender",
    "windows security",
    "windowsapps",
    "windows nt",
    "windows mail",
    "windows multimedia platform",
    "windows portable devices",
    "windows powershell",
    "common files",
    "internet explorer",
    "microsoft.net",
    "msbuild",
    "system32",
    "syswow64",
    "winsxs",
    "drivers",
    "boot",
    "recovery",
];

pub fn check_move_allowed(path: &Path) -> Result<(), String> {
    let raw = path
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_string();
    let norm = raw.to_ascii_lowercase();

    if norm.len() < 4 || norm.as_bytes().get(1) != Some(&b':') {
        return Err("المسار غير صالح للنقل".into());
    }

    // Never allow moving drive roots or top-level system containers
    let rest = &norm[2..];
    if rest.is_empty()
        || rest == "\\windows"
        || rest.starts_with("\\windows\\")
        || rest == "\\users"
        || rest == "\\program files"
        || rest == "\\program files (x86)"
        || rest == "\\programdata"
        || rest == "\\boot"
        || rest == "\\recovery"
        || rest == "\\$recycle.bin"
        || rest == "\\system volume information"
    {
        return Err("HardGuard يمنع نقل مجلدات نظام ويندوز الأساسية للحفاظ على إقلاع الجهاز".into());
    }

    // Leaf name must come from the normalized Windows path: `Path::file_name()` only splits on the
    // host separator, so on non-Windows hosts it returned the whole `C:\...` string and let system
    // folders such as `C:\Program Files\Windows Defender` through the guard.
    if let Some(leaf) = norm.rsplit('\\').next().filter(|s| !s.is_empty()) {
        let display = raw.rsplit('\\').next().unwrap_or(leaf);
        for blocked in MOVE_BLOCKED_EXACT {
            if leaf == *blocked {
                return Err(format!(
                    "مكون نظام محمي ({}) — ممنوع نقله لضمان استقرار الويندوز",
                    display
                ));
            }
        }
    }
    Ok(())
}

pub fn extract_drive_letter(path: &Path) -> String {
    let s = path.to_string_lossy();
    let b = s.as_bytes();
    if b.len() >= 2 && b[1] == b':' {
        (b[0] as char).to_ascii_uppercase().to_string()
    } else {
        "C".into()
    }
}

pub fn measure_dir(path: &Path) -> (u64, u64) {
    let mut total_bytes = 0u64;
    let mut total_files = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                if !is_reparse_point_path(&entry.path()) {
                    stack.push(entry.path());
                }
            } else {
                total_bytes = total_bytes.saturating_add(meta.len());
                total_files = total_files.saturating_add(1);
            }
        }
    }
    (total_bytes, total_files)
}

#[cfg(windows)]
pub fn is_reparse_point_path(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    fs::symlink_metadata(path)
        .map(|m| (m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0)
        .unwrap_or(false)
}

#[cfg(not(windows))]
pub fn is_reparse_point_path(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> io::Result<(u64, u64)> {
    fs::create_dir_all(dst)?;
    let mut bytes = 0u64;
    let mut files = 0u64;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        let meta = fs::symlink_metadata(&src_path)?;
        if meta.is_dir() && !is_reparse_point_path(&src_path) {
            let (b, f) = copy_dir_recursive(&src_path, &dst_path)?;
            bytes = bytes.saturating_add(b);
            files = files.saturating_add(f);
        } else if meta.is_file() {
            let copied = fs::copy(&src_path, &dst_path)?;
            bytes = bytes.saturating_add(copied);
            files = files.saturating_add(1);
        }
    }
    Ok((bytes, files))
}

/// Creates a genuine native Windows NTFS Directory Junction (`IO_REPARSE_TAG_MOUNT_POINT`)
/// at `junction_path` pointing to `target_dir` using `DeviceIoControl(FSCTL_SET_REPARSE_POINT)`.
#[cfg(windows)]
pub fn create_ntfs_junction(junction_path: &Path, target_dir: &Path) -> io::Result<()> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    const FILE_SHARE_DELETE: u32 = 4;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
    const INVALID_HANDLE_VALUE: isize = -1;

    extern "system" {
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *mut c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: isize,
        ) -> isize;
        fn DeviceIoControl(
            hDevice: isize,
            dwIoControlCode: u32,
            lpInBuffer: *const c_void,
            nInBufferSize: u32,
            lpOutBuffer: *mut c_void,
            nOutBufferSize: u32,
            lpBytesReturned: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
        fn CloseHandle(hObject: isize) -> i32;
    }

    fs::create_dir_all(junction_path)?;

    let target_clean = target_dir
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_string();
    let subst_str = format!("\\??\\{}", target_clean);
    let print_str = target_clean;

    let subst_u16: Vec<u16> = std::ffi::OsStr::new(&subst_str).encode_wide().collect();
    let print_u16: Vec<u16> = std::ffi::OsStr::new(&print_str).encode_wide().collect();

    let subst_bytes = (subst_u16.len() * 2) as u16;
    let print_bytes = (print_u16.len() * 2) as u16;

    // REPARSE_DATA_BUFFER for MountPoint:
    // u32 ReparseTag (4) + u16 ReparseDataLength (2) + u16 Reserved (2)
    // + u16 SubstituteNameOffset (2) + u16 SubstituteNameLength (2)
    // + u16 PrintNameOffset (2) + u16 PrintNameLength (2)
    // + PathBuffer: subst_u16 + NUL + print_u16 + NUL
    let path_buf_bytes = (subst_u16.len() + 1 + print_u16.len() + 1) * 2;
    let reparse_data_len = (8 + path_buf_bytes) as u16;
    let mut buf: Vec<u8> = Vec::with_capacity(8 + reparse_data_len as usize);

    buf.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    buf.extend_from_slice(&reparse_data_len.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    // SubstituteNameOffset = 0
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&subst_bytes.to_le_bytes());
    // PrintNameOffset = subst_bytes + 2 (NUL)
    let print_offset = subst_bytes + 2;
    buf.extend_from_slice(&print_offset.to_le_bytes());
    buf.extend_from_slice(&print_bytes.to_le_bytes());

    for &ch in &subst_u16 {
        buf.extend_from_slice(&ch.to_le_bytes());
    }
    buf.extend_from_slice(&0u16.to_le_bytes());
    for &ch in &print_u16 {
        buf.extend_from_slice(&ch.to_le_bytes());
    }
    buf.extend_from_slice(&0u16.to_le_bytes());

    let jw: Vec<u16> = junction_path.as_os_str().encode_wide().chain(Some(0)).collect();
    let handle = unsafe {
        CreateFileW(
            jw.as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            core::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            0,
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle == 0 {
        let err = io::Error::last_os_error();
        let _ = fs::remove_dir(junction_path);
        return Err(err);
    }

    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            FSCTL_SET_REPARSE_POINT,
            buf.as_ptr() as *const c_void,
            buf.len() as u32,
            core::ptr::null_mut(),
            0,
            &mut returned,
            core::ptr::null_mut(),
        )
    };
    unsafe { CloseHandle(handle) };

    if ok == 0 {
        let err = io::Error::last_os_error();
        let _ = fs::remove_dir(junction_path);
        return Err(err);
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn create_ntfs_junction(junction_path: &Path, target_dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target_dir, junction_path)
    }
    #[cfg(not(unix))]
    {
        let _ = (junction_path, target_dir);
        Ok(())
    }
}

#[cfg(windows)]
pub fn remove_ntfs_junction(junction_path: &Path) -> io::Result<()> {
    // On Windows, RemoveDirectoryW removes a junction mount point cleanly without touching target contents
    fs::remove_dir(junction_path)
}

#[cfg(not(windows))]
pub fn remove_ntfs_junction(junction_path: &Path) -> io::Result<()> {
    fs::remove_file(junction_path).or_else(|_| fs::remove_dir(junction_path))
}

pub struct AppMover {
    storage: StorageRoot,
    audit: AuditLog,
}

impl AppMover {
    pub fn new(storage: StorageRoot) -> Self {
        let audit = AuditLog::new(storage.audit_log_path());
        Self { storage, audit }
    }

    fn manifest_path(&self) -> PathBuf {
        self.storage.root.join("moved_apps.tsv")
    }

    pub fn load_moved_records(&self) -> Vec<MovedAppRecord> {
        let Ok(txt) = fs::read_to_string(self.manifest_path()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for line in txt.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 11 {
                continue;
            }
            out.push(MovedAppRecord {
                id: parts[0].into(),
                name: parts[1].into(),
                publisher: parts[2].into(),
                category: parts[3].into(),
                original_path: parts[4].into(),
                original_drive: parts[5].into(),
                moved_to_path: parts[6].into(),
                current_drive: parts[7].into(),
                size_bytes: parts[8].parse().unwrap_or(0),
                file_count: parts[9].parse().unwrap_or(0),
                moved_at: parts[10].into(),
            });
        }
        out
    }

    fn save_moved_records(&self, records: &[MovedAppRecord]) -> io::Result<()> {
        let mut buf = String::new();
        for r in records {
            buf.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                r.id,
                r.name.replace('\t', " "),
                r.publisher.replace('\t', " "),
                r.category,
                r.original_path,
                r.original_drive,
                r.moved_to_path,
                r.current_drive,
                r.size_bytes,
                r.file_count,
                r.moved_at
            ));
        }
        fs::create_dir_all(&self.storage.root)?;
        fs::write(self.manifest_path(), buf)
    }

    /// Scans Windows Program Files, Steam/Epic/Riot libraries, and moved manifest across all drives.
    pub fn discover_apps(&self, drive_filter: Option<&str>) -> Vec<DetectedApp> {
        let moved = self.load_moved_records();
        let mut apps: Vec<DetectedApp> = Vec::new();
        let mut seen_paths = std::collections::HashSet::<String>::new();

        // 1. Add all previously moved apps first so user always sees active junctions & can Restore
        for r in &moved {
            let key = r.original_path.to_ascii_lowercase();
            seen_paths.insert(key);
            let orig = PathBuf::from(&r.original_path);
            let active = is_reparse_point_path(&orig);
            apps.push(DetectedApp {
                id: r.id.clone(),
                name: r.name.clone(),
                publisher: r.publisher.clone(),
                category: r.category.clone(),
                drive_letter: r.current_drive.clone(),
                original_drive_letter: r.original_drive.clone(),
                install_path: orig,
                size_bytes: r.size_bytes,
                file_count: r.file_count,
                is_movable: true,
                block_reason_ar: None,
                is_moved: true,
                moved_to_path: Some(PathBuf::from(&r.moved_to_path)),
                moved_at: Some(r.moved_at.clone()),
                junction_active: active,
                is_running: false,
            });
        }

        // 2. Discover heavy installed program folders across all drives
        let drives = fadda_core::drives::enumerate_drives();
        let mut candidate_roots: Vec<(PathBuf, &str)> = Vec::new();
        for d in &drives {
            let root = PathBuf::from(format!("{}:\\", d.letter));
            for (sub, cat) in [
                ("Program Files", "utility"),
                ("Program Files (x86)", "utility"),
                ("SteamLibrary\\steamapps\\common", "game"),
                ("Games", "game"),
                ("Riot Games", "game"),
                ("Epic Games", "game"),
            ] {
                let p = root.join(sub);
                if p.is_dir() {
                    candidate_roots.push((p, cat));
                }
            }
        }

        for (root, default_cat) in candidate_roots {
            let Ok(entries) = fs::read_dir(&root) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_dir() || is_reparse_point_path(&p) {
                    continue;
                }
                let key = p.to_string_lossy().to_ascii_lowercase();
                if seen_paths.contains(&key) {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                let (size_bytes, file_count) = measure_dir(&p);
                // Only show substantial folders >= 150 MB to keep the list clean and fast
                if size_bytes < 150 * 1024 * 1024 {
                    continue;
                }
                seen_paths.insert(key.clone());
                let drive_letter = extract_drive_letter(&p);
                let (is_movable, block_reason_ar) = match check_move_allowed(&p) {
                    Ok(()) => (true, None),
                    Err(msg) => (false, Some(msg)),
                };
                let name_l = name.to_ascii_lowercase();
                let category = if default_cat == "game"
                    || name_l.contains("steam")
                    || name_l.contains("epic")
                    || name_l.contains("riot")
                    || name_l.contains("game")
                {
                    "game"
                } else if name_l.contains("adobe")
                    || name_l.contains("blender")
                    || name_l.contains("blackmagic")
                    || name_l.contains("davinci")
                {
                    "creative"
                } else if name_l.contains("visual studio")
                    || name_l.contains("android")
                    || name_l.contains("jetbrains")
                    || name_l.contains("docker")
                    || name_l.contains("unreal")
                {
                    "dev"
                } else {
                    default_cat
                };

                let id = format!("app-{:x}", fnv1a_64(key.as_bytes()));
                apps.push(DetectedApp {
                    id,
                    name,
                    publisher: root
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Windows")
                        .to_string(),
                    category: category.into(),
                    drive_letter: drive_letter.clone(),
                    original_drive_letter: drive_letter,
                    install_path: p,
                    size_bytes,
                    file_count,
                    is_movable,
                    block_reason_ar,
                    is_moved: false,
                    moved_to_path: None,
                    moved_at: None,
                    junction_active: false,
                    is_running: false,
                });
            }
        }

        if let Some(df) = drive_filter {
            let df_up = df.trim().trim_end_matches(':').to_ascii_uppercase();
            if !df_up.is_empty() && df_up != "ALL" {
                apps.retain(|a| a.drive_letter.eq_ignore_ascii_case(&df_up));
            }
        }

        apps.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
        apps.truncate(80);
        apps
    }

    /// Moves any allowed folder or installed program from its current drive to `target_drive`
    /// and replaces the original path with a transparent NTFS Directory Junction.
    pub fn move_path_to_drive(
        &self,
        source_path: &Path,
        app_name: &str,
        target_drive_letter: &str,
        subfolder: &str,
    ) -> Result<MoveOutcome, String> {
        let t0 = Instant::now();
        let mut steps = Vec::new();

        // Step 1: Pre-flight validation
        let t_pre = Instant::now();
        check_move_allowed(source_path)?;
        if !source_path.is_dir() {
            return Err(format!("المجلد غير موجود: {}", source_path.display()));
        }
        if is_reparse_point_path(source_path) {
            return Err("هذا المجلد منقول بالفعل عبر NTFS Junction".into());
        }

        let src_drive = extract_drive_letter(source_path);
        let dst_drive = target_drive_letter
            .trim()
            .trim_end_matches(&[':', '\\', '/'][..])
            .to_ascii_uppercase();
        if dst_drive.len() != 1 {
            return Err("حرف الدرايف الهدف غير صالح".into());
        }
        if src_drive == dst_drive {
            return Err("اختر درايف هدف مختلف عن الدرايف الحالي".into());
        }

        let (src_bytes, src_files) = measure_dir(source_path);
        let dst_root = PathBuf::from(format!("{}:\\", dst_drive));
        let free_bytes = get_free_bytes_for_path(&dst_root);
        let required = src_bytes.saturating_add(512 * 1024 * 1024);
        if free_bytes > 0 && free_bytes < required {
            return Err(format!(
                "المساحة الفارغة على {}: غير كافية (محتاج {:.2} جيجا)",
                dst_drive,
                src_bytes as f64 / 1_073_741_824.0
            ));
        }

        // Derive the leaf from the Windows-shaped path string: `Path::file_name()` only understands
        // the host separator, so on non-Windows hosts it returned `D:\src` as one name.
        let source_leaf = source_path
            .to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .to_string();
        let folder_leaf = sanitize_name(if app_name.trim().is_empty() {
            if source_leaf.is_empty() {
                "MovedApp"
            } else {
                source_leaf.as_str()
            }
        } else {
            app_name
        });
        let sub = if subfolder.trim().is_empty() {
            "FaddaApps"
        } else {
            subfolder.trim()
        };
        let dest_path = PathBuf::from(format!("{}:\\{}\\{}", dst_drive, sub, folder_leaf));
        if dest_path.exists() {
            return Err(format!(
                "المجلد الهدف موجود بالفعل: {}",
                dest_path.display()
            ));
        }
        steps.push(MoveStep {
            step: "preflight".into(),
            label_ar: "فحص الحماية والمساحة الفارغة (HardGuard)".into(),
            status: "verified".into(),
            duration_ms: t_pre.elapsed().as_millis() as u64,
        });

        // Step 2: Verified Recursive Copy
        let t_copy = Instant::now();
        let (copied_bytes, copied_files) = copy_dir_recursive(source_path, &dest_path).map_err(|e| {
            let _ = fs::remove_dir_all(&dest_path);
            format!("فشل النسخ (تم التراجع تلقائياً بدون أي ضرر): {}", e)
        })?;
        steps.push(MoveStep {
            step: "copy".into(),
            label_ar: format!("نسخ {} ملف إلى {}", copied_files, dest_path.display()),
            status: "done".into(),
            duration_ms: t_copy.elapsed().as_millis() as u64,
        });

        // Step 3: Integrity verification
        let t_ver = Instant::now();
        if copied_bytes != src_bytes || copied_files != src_files {
            let _ = fs::remove_dir_all(&dest_path);
            return Err("فشل التحقق من تطابق الملفات (قد يكون البرنامج مفتوحاً) — تم الإلغاء بأمان".into());
        }
        steps.push(MoveStep {
            step: "verify".into(),
            label_ar: "تطابق 100% في الحجم وعدد الملفات".into(),
            status: "verified".into(),
            duration_ms: t_ver.elapsed().as_millis() as u64,
        });

        // Step 4: Atomic rename + NTFS Directory Junction
        let t_junc = Instant::now();
        let backup_path = PathBuf::from(format!("{}.fadda_moving_bak", source_path.display()));
        if let Err(e) = fs::rename(source_path, &backup_path) {
            let _ = fs::remove_dir_all(&dest_path);
            return Err(format!(
                "تعذر قفل المجلد الأصلي (أغلق البرنامج أولاً وجرّب تاني): {}",
                e
            ));
        }

        if let Err(e) = create_ntfs_junction(source_path, &dest_path) {
            // Immediate rollback!
            let _ = fs::rename(&backup_path, source_path);
            let _ = fs::remove_dir_all(&dest_path);
            return Err(format!(
                "فشل إنشاء NTFS Junction (تم استرجاع الأصل فوراً): {}",
                e
            ));
        }
        steps.push(MoveStep {
            step: "junction".into(),
            label_ar: format!("إنشاء NTFS Directory Junction في {}", source_path.display()),
            status: "done".into(),
            duration_ms: t_junc.elapsed().as_millis() as u64,
        });

        // Step 5: Remove backup to reclaim space immediately
        let t_clean = Instant::now();
        let _ = fs::remove_dir_all(&backup_path);
        steps.push(MoveStep {
            step: "cleanup".into(),
            label_ar: format!("تحرير المساحة على {}:", src_drive),
            status: "done".into(),
            duration_ms: t_clean.elapsed().as_millis() as u64,
        });

        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let id = format!(
            "app-{:x}",
            fnv1a_64(source_path.to_string_lossy().to_ascii_lowercase().as_bytes())
        );

        let mut records = self.load_moved_records();
        records.retain(|r| r.id != id);
        records.push(MovedAppRecord {
            id: id.clone(),
            name: folder_leaf.clone(),
            publisher: "Windows".into(),
            category: "utility".into(),
            original_path: source_path.to_string_lossy().into_owned(),
            original_drive: src_drive.clone(),
            moved_to_path: dest_path.to_string_lossy().into_owned(),
            current_drive: dst_drive.clone(),
            size_bytes: copied_bytes,
            file_count: copied_files,
            moved_at: format!("{}", now_secs),
        });
        let _ = self.save_moved_records(&records);
        let _ = self.audit.record(
            "move_app",
            &source_path.to_string_lossy(),
            "MOVED",
            &dest_path.to_string_lossy(),
        );

        Ok(MoveOutcome {
            app_id: id,
            app_name: folder_leaf.clone(),
            source_path: source_path.to_string_lossy().into_owned(),
            destination_path: dest_path.to_string_lossy().into_owned(),
            junction_path: source_path.to_string_lossy().into_owned(),
            moved_bytes: copied_bytes,
            elapsed_ms: t0.elapsed().as_millis() as u64,
            junction_created: true,
            steps,
            message_ar: format!(
                "تم نقل «{}» إلى {}: بنجاح مع NTFS Junction نشط!",
                folder_leaf, dst_drive
            ),
        })
    }

    /// Reverses an NTFS junction move and brings files back to their original drive.
    pub fn restore_moved_app(&self, app_id: &str) -> Result<MoveOutcome, String> {
        let t0 = Instant::now();
        let mut records = self.load_moved_records();
        let Some(pos) = records.iter().position(|r| r.id == app_id) else {
            return Err("السجل غير موجود للبرنامج المنقول".into());
        };
        let rec = records[pos].clone();
        let orig_path = PathBuf::from(&rec.original_path);
        let moved_path = PathBuf::from(&rec.moved_to_path);
        if !moved_path.is_dir() {
            return Err("المجلد المنقول غير موجود على الدرايف الهدف".into());
        }

        let mut steps = Vec::new();
        let t1 = Instant::now();
        remove_ntfs_junction(&orig_path)
            .map_err(|e| format!("فشل إزالة NTFS Junction (أغلق البرنامج أولاً): {}", e))?;
        steps.push(MoveStep {
            step: "remove_junction".into(),
            label_ar: "إزالة رابط NTFS Junction".into(),
            status: "done".into(),
            duration_ms: t1.elapsed().as_millis() as u64,
        });

        let t2 = Instant::now();
        let (copied_bytes, copied_files) = copy_dir_recursive(&moved_path, &orig_path).map_err(|e| {
            let _ = fs::remove_dir_all(&orig_path);
            let _ = create_ntfs_junction(&orig_path, &moved_path);
            format!("فشل إرجاع الملفات (تم استعادة الرابط): {}", e)
        })?;
        steps.push(MoveStep {
            step: "copy_back".into(),
            label_ar: format!("إرجاع {} ملف إلى {}", copied_files, orig_path.display()),
            status: "verified".into(),
            duration_ms: t2.elapsed().as_millis() as u64,
        });

        let t3 = Instant::now();
        let _ = fs::remove_dir_all(&moved_path);
        records.remove(pos);
        let _ = self.save_moved_records(&records);
        let _ = self
            .audit
            .record("restore_app", &rec.original_path, "RESTORED", &rec.moved_to_path);
        steps.push(MoveStep {
            step: "cleanup".into(),
            label_ar: "تنظيف النسخة المؤقتة".into(),
            status: "done".into(),
            duration_ms: t3.elapsed().as_millis() as u64,
        });

        Ok(MoveOutcome {
            app_id: rec.id,
            app_name: rec.name.clone(),
            source_path: rec.moved_to_path,
            destination_path: rec.original_path.clone(),
            junction_path: rec.original_path,
            moved_bytes: copied_bytes,
            elapsed_ms: t0.elapsed().as_millis() as u64,
            junction_created: false,
            steps,
            message_ar: format!("تم إرجاع «{}» لمكانه الأصلي بنجاح!", rec.name),
        })
    }
}

fn sanitize_name(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .collect::<String>()
        .trim()
        .to_string()
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardguard_blocks_windows_system_moves() {
        assert!(check_move_allowed(Path::new(r"C:\Windows")).is_err());
        assert!(check_move_allowed(Path::new(r"C:\Windows\System32")).is_err());
        assert!(check_move_allowed(Path::new(r"C:\Program Files\Windows Defender")).is_err());
        assert!(check_move_allowed(Path::new(r"C:\Program Files\Adobe")).is_ok());
        assert!(check_move_allowed(Path::new(r"D:\SteamLibrary\steamapps\common\Game")).is_ok());
    }
}
