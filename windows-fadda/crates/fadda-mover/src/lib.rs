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
//!    - Records every moved app in `<StorageRoot>/moved_apps.tsv`.
//!    - `restore_moved_app()` stages and verifies restoration before removing the reparse point.

mod appmove_stream_admission;
pub mod backup;
pub mod folders;
pub mod keys;
pub mod lan;
pub mod profile_handoff;
pub mod rescue;
pub mod usage;
mod winget_review;

pub use backup::{
    backups_dir, create_backup_archive, inspect_backup_archive, list_backups,
    list_backups_observed, restore_backup_archive, restore_backup_archive_reported,
    restore_backup_archive_with_write_prefix, ArchiveRestoreError,
    ArchiveRestorePreLeafStopEvidence, ArchiveRestorePreLeafStopPhase, ArchiveRestoreStopEvidence,
    ArchiveRestoreStopPhase, ArchiveRestoreWriteFailure, ArchiveRestoreWritePrefix,
    BackupArchiveSummary, BackupHeaderLabelObservation, BackupListObservation, BackupListReport,
    BackupOutcome,
};
pub use folders::{discover_personal_folders, move_personal_folder, PersonalFolderInfo};
pub use keys::{
    discover_product_keys, export_product_keys_to_file, mask_product_key, DiscoveredProductKey,
};
pub use lan::{
    detect_local_ipv4, generate_pin, receive_once_on_listener, send_paths_over_lan, LanSessionInfo,
    LanTransferSummary, DEFAULT_LAN_PORT,
};
pub use rescue::{
    preview_rescue_destination, rescue_offline_entry, scan_offline_windows_drive,
    OfflineProfileEntry, RescueOutcome, RESCUE_DESTINATION_ROOT,
};
pub use usage::AppUsageStatus;
pub use winget_review::{
    review_winget_export_bytes, review_winget_offline_availability, WinGetDeclaredChannel,
    WinGetDeclaredScope, WinGetDeclaredSource, WinGetDeclaredVersion, WinGetExportSchema,
    WinGetLocalAvailabilityDeclaration, WinGetNextReview, WinGetOfflineNextReview,
    WinGetOfflineObservation, WinGetPackageReview, WinGetReviewError, WinGetReviewEvidence,
    WinGetReviewPlan, WinGetTargetReviewContext, WinGetWarningDeclaration,
    MAX_WINGET_EXPORT_REVIEW_BYTES,
};

pub use winget_review::{
    decode_portable_winget_review, encode_portable_winget_review,
    verify_portable_winget_review_source, PortableWinGetReview, PortableWinGetReviewError,
    PortableWinGetReviewRow, PortableWinGetReviewScope, MAX_PORTABLE_WINGET_REVIEW_BYTES,
    PORTABLE_WINGET_REVIEW_VERSION,
};

use fadda_core::{drives::get_free_bytes_for_path, storage::write_guard, AuditLog, StorageRoot};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Provenance of the application size shown in native inventory rows.
/// These categories do not measure allocated or reclaimable storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppSizeOrigin {
    ObservedFolder,
    InstallerEstimate,
    MoveRecord,
    Unavailable,
}

#[derive(Debug, Clone)]
pub struct DetectedApp {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub category: String,
    pub drive_letter: String,
    pub original_drive_letter: String,
    pub install_path: PathBuf,
    pub size_bytes: u64,
    pub size_origin: AppSizeOrigin,
    pub file_count: u64,
    pub is_movable: bool,
    pub block_reason_ar: Option<String>,
    pub is_moved: bool,
    pub moved_to_path: Option<PathBuf>,
    pub moved_at: Option<String>,
    pub junction_active: bool,
    pub is_running: bool,
    pub last_used_days: Option<u32>,
    pub usage_status: AppUsageStatus,
    pub usage_source: String,
    pub uninstall_cmd: Option<String>,
    pub repair_cmd: Option<String>,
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
    "modifiablewindowsapps",
    "wpsystem",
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
    "drivers",
    "winsxs",
    "boot",
    "recovery",
];

const MOVE_BLOCKED_SECURITY_SUBSTRINGS: &[&str] = &[
    "windows defender",
    "windows security",
    "kaspersky",
    "avast",
    "\\avg\\",
    "bitdefender",
    "norton",
    "mcafee",
    "eset",
    "malwarebytes",
    "crowdstrike",
    "sentinelone",
    "sophos",
    "trend micro",
    "avira",
    "webroot",
    "comodo",
    "f-secure",
    "easyanticheat",
    "battleye",
    "riot vanguard",
    "\\vanguard",
    "faceit",
];

const MOVE_BLOCKED_DRIVER_SUBSTRINGS: &[&str] = &[
    "\\drivers\\",
    "\\driverstore\\",
    "\\windowsapps\\",
    "\\modifiablewindowsapps\\",
    "\\wpsystem\\",
    "nvidia corporation\\display",
    "amd\\chipset",
    "realtek\\audio",
    "displaylink",
    "\\virtualbox",
    "\\vmware",
    "\\hyper-v",
];

/// Critical Windows system & infrastructure services that MUST NEVER be moved.
const MOVE_BLOCKED_CRITICAL_SERVICES: &[&str] = &[
    "trustedinstaller",
    "wuauserv",
    "windows update",
    "usosvc",
    "waasmedicsvc",
    "windefend",
    "securityhealthservice",
    "mpssvc",
    "cryptsvc",
    "eventlog",
    "diagtrack",
    "bits",
    "wsearch",
    "rpcss",
    "samss",
    "lsaiso",
    "winmgmt",
    "spooler",
    "windows defender advanced threat protection",
    "microsoft monitoring agent",
];

pub fn check_move_allowed(path: &Path) -> Result<(), String> {
    let norm = path
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();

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

    if let Some(leaf) = norm.rsplit('\\').next().filter(|s| !s.is_empty()) {
        for blocked in MOVE_BLOCKED_EXACT {
            if leaf == *blocked {
                return Err(format!(
                    "مكون نظام محمي ({leaf}) — ممنوع نقله لضمان استقرار الويندوز"
                ));
            }
        }
        if leaf == "avg" {
            return Err("برنامج حماية/مضاد فيروسات (AVG) — ممنوع نقله لضمان أمان النظام".into());
        }
    }

    for sec in MOVE_BLOCKED_SECURITY_SUBSTRINGS {
        if norm.contains(sec) {
            return Err(format!(
                "برنامج حماية أو مكافحة غش ({}) — ممنوع نقله لضمان أمان واستقرار النظام",
                sec.trim_matches('\\')
            ));
        }
    }

    for drv in MOVE_BLOCKED_DRIVER_SUBSTRINGS {
        if norm.contains(drv) {
            return Err(format!(
                "تعريفات نظام أو تطبيق Microsoft Store ({}) — ممنوع نقله",
                drv.trim_matches('\\')
            ));
        }
    }

    for svc in MOVE_BLOCKED_CRITICAL_SERVICES {
        if norm.contains(svc) {
            return Err(format!(
                "خدمة نظام حرجة ({svc}) — ممنوع نقلها لضمان استقرار وإقلاع ويندوز"
            ));
        }
    }

    Ok(())
}

/// Checks on-disk indicators that make a folder unsafe to move (UWP AppxManifest.xml,
/// `.sys` kernel drivers, or registered Windows services whose ImagePath lives in this folder).
pub fn check_move_allowed_on_disk(path: &Path) -> Result<(), String> {
    let services = snapshot_windows_services();
    check_move_allowed_on_disk_with_services(path, &services)
}

fn check_move_allowed_on_disk_with_services(
    path: &Path,
    services: &[(String, String)],
) -> Result<(), String> {
    if path.join("AppxManifest.xml").is_file() {
        return Err("تطبيق Microsoft Store (UWP) — ممنوع نقله عبر Junctions".into());
    }
    if let Some(sys_file) = find_kernel_driver_sys(path, 3) {
        return Err(format!(
            "يحتوي البرنامج على تعريف نواة ({sys_file}) — ممنوع نقله لتفادي تعطل الإقلاع أو الخدمات"
        ));
    }
    if let Some(svc_name) = match_registered_service_in_dir(path, services) {
        return Err(format!(
            "المجلد يستضيف خدمة ويندوز مسجّلة ({svc_name}) — ممنوع نقله لتفادي تعطل خدمات النظام"
        ));
    }
    Ok(())
}

fn match_registered_service_in_dir(dir: &Path, services: &[(String, String)]) -> Option<String> {
    let needle = dir
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    if needle.len() < 4 {
        return None;
    }
    for (svc_name, img_path) in services {
        if img_path.contains(&needle) {
            return Some(svc_name.clone());
        }
    }
    None
}

#[cfg(windows)]
#[allow(clippy::upper_case_acronyms)]
mod win_reg {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    pub type HKEY = isize;
    pub const HKEY_LOCAL_MACHINE: HKEY = 0x8000_0002u32 as i32 as isize;
    pub const HKEY_CURRENT_USER: HKEY = 0x8000_0001u32 as i32 as isize;
    const KEY_READ: u32 = 0x0002_0019;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_NO_MORE_ITEMS: i32 = 259;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            h_key: HKEY,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut HKEY,
        ) -> i32;
        fn RegEnumKeyExW(
            h_key: HKEY,
            dw_index: u32,
            lp_name: *mut u16,
            lpcch_name: *mut u32,
            lp_reserved: *mut u32,
            lp_class: *mut u16,
            lpcch_class: *mut u32,
            lpft_last_write_time: *mut core::ffi::c_void,
        ) -> i32;
        fn RegQueryValueExW(
            h_key: HKEY,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegCloseKey(h_key: HKEY) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(Some(0))
            .collect()
    }

    fn read_reg_string(hkey: HKEY, value_name: &str) -> Option<String> {
        let wname = to_wide(value_name);
        let mut reg_type = 0u32;
        let mut cb_data = 0u32;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                wname.as_ptr(),
                core::ptr::null_mut(),
                &mut reg_type,
                core::ptr::null_mut(),
                &mut cb_data,
            )
        };
        if rc != ERROR_SUCCESS
            || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ)
            || !(2..=65_536).contains(&cb_data)
        {
            return None;
        }
        let mut buf = vec![0u8; cb_data as usize];
        let rc2 = unsafe {
            RegQueryValueExW(
                hkey,
                wname.as_ptr(),
                core::ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr(),
                &mut cb_data,
            )
        };
        if rc2 != ERROR_SUCCESS {
            return None;
        }
        let u16_len = (cb_data as usize) / 2;
        let mut wide = Vec::with_capacity(u16_len);
        for chunk in buf[..u16_len * 2].as_chunks::<2>().0 {
            wide.push(u16::from_le_bytes(*chunk));
        }
        while wide.last() == Some(&0) {
            wide.pop();
        }
        if wide.is_empty() {
            None
        } else {
            Some(OsString::from_wide(&wide).to_string_lossy().into_owned())
        }
    }

    pub fn enum_subkey_values(
        root: HKEY,
        subkey: &str,
        value_names: &[&str],
    ) -> Vec<(String, Vec<String>)> {
        let wsub = to_wide(subkey);
        let mut parent: HKEY = 0;
        let rc = unsafe { RegOpenKeyExW(root, wsub.as_ptr(), 0, KEY_READ, &mut parent) };
        if rc != ERROR_SUCCESS || parent == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut idx = 0u32;
        let mut name_buf = [0u16; 512];
        loop {
            let mut name_len = name_buf.len() as u32;
            let erc = unsafe {
                RegEnumKeyExW(
                    parent,
                    idx,
                    name_buf.as_mut_ptr(),
                    &mut name_len,
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                )
            };
            if erc == ERROR_NO_MORE_ITEMS {
                break;
            }
            idx = idx.saturating_add(1);
            if erc != ERROR_SUCCESS || name_len == 0 {
                continue;
            }
            let child_name = OsString::from_wide(&name_buf[..name_len as usize])
                .to_string_lossy()
                .into_owned();
            let wchild = to_wide(&child_name);
            let mut child_key: HKEY = 0;
            if unsafe { RegOpenKeyExW(parent, wchild.as_ptr(), 0, KEY_READ, &mut child_key) }
                == ERROR_SUCCESS
                && child_key != 0
            {
                let mut vals = Vec::new();
                for vn in value_names {
                    if let Some(v) = read_reg_string(child_key, vn) {
                        vals.push(v);
                    }
                }
                unsafe {
                    RegCloseKey(child_key);
                }
                if !vals.is_empty() {
                    out.push((child_name, vals));
                }
            }
        }
        unsafe {
            RegCloseKey(parent);
        }
        out
    }
}

#[cfg(windows)]
fn snapshot_windows_services() -> Vec<(String, String)> {
    let entries = win_reg::enum_subkey_values(
        win_reg::HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Services",
        &["ImagePath"],
    );
    let mut services = Vec::with_capacity(entries.len());
    for (svc_name, vals) in entries {
        for v in vals {
            services.push((svc_name.clone(), v.replace('/', "\\").to_ascii_lowercase()));
        }
    }
    services
}

#[cfg(not(windows))]
fn snapshot_windows_services() -> Vec<(String, String)> {
    Vec::new()
}

fn find_kernel_driver_sys(dir: &Path, max_depth: usize) -> Option<String> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.is_file() {
            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                if ext.eq_ignore_ascii_case("sys") {
                    return Some(entry.file_name().to_string_lossy().into_owned());
                }
            }
        } else if meta.is_dir() && max_depth > 0 && !is_reparse_point_path(&p) {
            if let Some(found) = find_kernel_driver_sys(&p, max_depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

/// Checks whether the volume containing `path` is NTFS (required for NTFS Directory Junctions).
#[cfg(windows)]
pub fn is_ntfs_volume(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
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
    let drive = extract_drive_letter(path);
    let root = format!("{}:\\", drive);
    let root_w: Vec<u16> = std::ffi::OsStr::new(&root)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut fs_buf = [0u16; 64];
    let ok = unsafe {
        GetVolumeInformationW(
            root_w.as_ptr(),
            core::ptr::null_mut(),
            0,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            fs_buf.as_mut_ptr(),
            fs_buf.len() as u32,
        )
    };
    if ok == 0 {
        return false;
    }
    let end = fs_buf.iter().position(|&c| c == 0).unwrap_or(fs_buf.len());
    let fs_name = String::from_utf16_lossy(&fs_buf[..end]);
    fs_name.eq_ignore_ascii_case("NTFS")
}

#[cfg(not(windows))]
pub fn is_ntfs_volume(_path: &Path) -> bool {
    true
}

/// Returns `Some(process_name)` if any currently running Windows process executable resides inside `folder`.
#[cfg(windows)]
pub fn find_running_process_in_dir(folder: &Path) -> Option<String> {
    use std::ffi::c_void;

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    extern "system" {
        fn CreateToolhelp32Snapshot(dwFlags: u32, th32ProcessID: u32) -> isize;
        fn Process32FirstW(hSnapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(hSnapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> isize;
        fn QueryFullProcessImageNameW(
            hProcess: isize,
            dwFlags: u32,
            lpExeName: *mut u16,
            lpdwSize: *mut u32,
        ) -> i32;
        fn CloseHandle(hObject: isize) -> i32;
    }

    let folder_norm = format!(
        "{}\\",
        folder
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    );

    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap == 0 {
        return None;
    }

    let mut pe: ProcessEntry32W = unsafe { core::mem::zeroed() };
    pe.dw_size = core::mem::size_of::<ProcessEntry32W>() as u32;
    let mut found: Option<String> = None;

    if unsafe { Process32FirstW(snap, &mut pe) } != 0 {
        loop {
            let pid = pe.th32_process_id;
            if pid > 4 {
                let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
                if h != 0 && h != INVALID_HANDLE_VALUE {
                    let mut buf = [0u16; 1024];
                    let mut len = buf.len() as u32;
                    let ok =
                        unsafe { QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) };
                    unsafe { CloseHandle(h) };
                    if ok != 0 && len > 0 {
                        let exe_path = String::from_utf16_lossy(&buf[..len as usize])
                            .replace('/', "\\")
                            .to_ascii_lowercase();
                        if exe_path.starts_with(&folder_norm) {
                            let end = pe
                                .sz_exe_file
                                .iter()
                                .position(|&c| c == 0)
                                .unwrap_or(pe.sz_exe_file.len());
                            let _ = core::ptr::null::<c_void>();
                            found = Some(String::from_utf16_lossy(&pe.sz_exe_file[..end]));
                            break;
                        }
                    }
                }
            }
            if unsafe { Process32NextW(snap, &mut pe) } == 0 {
                break;
            }
        }
    }
    unsafe { CloseHandle(snap) };
    found
}

#[cfg(not(windows))]
pub fn find_running_process_in_dir(_folder: &Path) -> Option<String> {
    None
}

/// Collects relative paths + byte sizes of `.exe` files (and up to 16 key files) for post-move verification.
fn collect_key_files(root: &Path) -> Vec<(PathBuf, u64)> {
    let mut exes = Vec::new();
    let mut others = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.is_file() {
                if let Ok(rel) = p.strip_prefix(root) {
                    let is_exe = p
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("exe"))
                        .unwrap_or(false);
                    if is_exe {
                        exes.push((rel.to_path_buf(), meta.len()));
                    } else if others.len() < 16 {
                        others.push((rel.to_path_buf(), meta.len()));
                    }
                }
            } else if meta.is_dir() && depth < 2 && !is_reparse_point_path(&p) {
                stack.push((p, depth + 1));
            }
        }
    }
    if exes.is_empty() {
        others
    } else {
        exes.extend(others.into_iter().take(4));
        exes
    }
}

/// Verifies after creating the junction that the junction is active, points to the verified G: target,
/// resolves to a readable directory, and all key files (.exe and sampled assets) resolve with exact sizes.
fn verify_junction_post_move(
    junction_path: &Path,
    dest_path: &Path,
    key_files: &[(PathBuf, u64)],
    expected_bytes: u64,
    expected_files: u64,
) -> Result<(), String> {
    if !is_reparse_point_path(junction_path) {
        return Err("الرابط ليس NTFS Junction صالحاً".into());
    }
    verify_junction_target_identity(junction_path, dest_path)?;
    if !junction_path.is_dir() {
        return Err("مسار الـ Junction لا يفتح كمجلد صالح".into());
    }
    if !dest_path.is_dir() {
        return Err("المجلد الهدف غير موجود بعد النقل".into());
    }
    for (rel, expected_len) in key_files {
        let via_junction = junction_path.join(rel);
        let meta = fs::metadata(&via_junction).map_err(|e| {
            format!(
                "تعذر الوصول إلى الملف {} عبر الـ Junction: {}",
                rel.display(),
                e
            )
        })?;
        if !meta.is_file() || meta.len() != *expected_len {
            return Err(format!(
                "عدم تطابق حجم الملف {} عبر الـ Junction (متوقع {}، فعلي {})",
                rel.display(),
                expected_len,
                meta.len()
            ));
        }
    }
    let (resolved_bytes, resolved_files) = measure_dir(junction_path);
    if resolved_bytes != expected_bytes || resolved_files != expected_files {
        return Err(format!(
            "عدم تطابق إجمالي الملفات عبر الـ Junction (متوقع {expected_files} ملف/{expected_bytes} بايت، فعلي {resolved_files} ملف/{resolved_bytes} بايت)"
        ));
    }
    // Verify desktop/Start Menu shortcuts (.lnk) and Windows Uninstall entries still resolve through the Junction
    let shortcut_dirs = default_shortcut_dirs();
    verify_shortcuts_for_junction(junction_path, &shortcut_dirs)?;
    let uninstall_refs = discover_uninstall_refs_for_path(junction_path);
    verify_uninstall_entries_for_junction(junction_path, &uninstall_refs)?;
    Ok(())
}

fn default_shortcut_dirs() -> Vec<PathBuf> {
    #[allow(unused_mut)]
    let mut dirs = Vec::new();
    #[cfg(windows)]
    {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            dirs.push(PathBuf::from(&profile).join("Desktop"));
        }
        if let Ok(public) = std::env::var("PUBLIC") {
            dirs.push(PathBuf::from(&public).join("Desktop"));
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            dirs.push(PathBuf::from(&appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
        if let Ok(progdata) = std::env::var("PROGRAMDATA") {
            dirs.push(PathBuf::from(&progdata).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
    }
    dirs
}

/// Extracts relative sub-paths inside `junction_path` referenced by a `.lnk` shortcut file
/// (supports both ASCII and UTF-16LE target strings inside Windows Shell Link binaries).
fn extract_lnk_references_for_root(lnk_bytes: &[u8], root_str: &str) -> Vec<String> {
    let mut found = Vec::new();
    let root_norm = root_str
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    if root_norm.len() < 3 {
        return found;
    }

    // 1. ASCII / UTF-8 scan inside `.lnk`
    let ascii = String::from_utf8_lossy(lnk_bytes);
    let ascii_norm = ascii.replace('/', "\\");
    let ascii_l = ascii_norm.to_ascii_lowercase();
    let mut start = 0;
    while let Some(pos) = ascii_l[start..].find(&root_norm) {
        let abs = start + pos;
        let tail = &ascii_norm[abs + root_norm.len()..];
        let rel: String = tail
            .chars()
            .take_while(|c| !c.is_control() && *c != '"' && *c != '\'' && *c != '\0')
            .collect();
        let rel_trimmed = rel.trim_start_matches('\\').trim();
        if !rel_trimmed.is_empty() && !found.contains(&rel_trimmed.to_string()) {
            found.push(rel_trimmed.to_string());
        }
        start = abs + root_norm.len();
    }

    // 2. UTF-16LE scan inside `.lnk`
    if lnk_bytes.len() >= 4 {
        let u16s: Vec<u16> = lnk_bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let wide_str = String::from_utf16_lossy(&u16s);
        let wide_norm = wide_str.replace('/', "\\");
        let wide_l = wide_norm.to_ascii_lowercase();
        let mut wstart = 0;
        while let Some(pos) = wide_l[wstart..].find(&root_norm) {
            let abs = wstart + pos;
            let tail = &wide_norm[abs + root_norm.len()..];
            let rel: String = tail
                .chars()
                .take_while(|c| !c.is_control() && *c != '"' && *c != '\'' && *c != '\0')
                .collect();
            let rel_trimmed = rel.trim_start_matches('\\').trim();
            if !rel_trimmed.is_empty() && !found.contains(&rel_trimmed.to_string()) {
                found.push(rel_trimmed.to_string());
            }
            wstart = abs + root_norm.len();
        }
    }

    found
}

/// Verifies that every `.lnk` shortcut in `shortcut_dirs` referencing `junction_path`
/// still resolves to an existing file/directory through the Junction.
pub fn verify_shortcuts_for_junction(
    junction_path: &Path,
    shortcut_dirs: &[PathBuf],
) -> Result<usize, String> {
    let root_str = junction_path.to_string_lossy();
    let mut verified = 0usize;
    let mut stack: Vec<PathBuf> = shortcut_dirs
        .iter()
        .filter(|d| d.is_dir())
        .cloned()
        .collect();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && !is_reparse_point_path(&p) {
                stack.push(p);
                continue;
            }
            let is_lnk = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("lnk"))
                .unwrap_or(false);
            if !is_lnk {
                continue;
            }
            let Ok(bytes) = fs::read(&p) else { continue };
            for rel in extract_lnk_references_for_root(&bytes, &root_str) {
                let rel_os = rel.replace('\\', std::path::MAIN_SEPARATOR_STR);
                let target = junction_path.join(&rel_os);
                if !target.exists() {
                    return Err(format!(
                        "اختصار سطح المكتب/قائمة ابدأ ({}) يشير إلى مسار غير موجود عبر الـ Junction: {}",
                        p.display(),
                        target.display()
                    ));
                }
                verified += 1;
            }
        }
    }
    Ok(verified)
}

#[cfg(windows)]
fn discover_uninstall_refs_for_path(junction_path: &Path) -> Vec<String> {
    let needle = junction_path
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    let mut refs = Vec::new();
    for (root, subkey) in [
        (
            win_reg::HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            win_reg::HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            win_reg::HKEY_CURRENT_USER,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ] {
        for (_sub, vals) in
            win_reg::enum_subkey_values(root, subkey, &["InstallLocation", "UninstallString"])
        {
            for raw in vals {
                let norm = raw.replace('/', "\\");
                let norm_l = norm.to_ascii_lowercase();
                if let Some(idx) = norm_l.find(&needle) {
                    let candidate = norm[idx..].trim().trim_matches('"');
                    let clean = if let Some(exe_i) = candidate.to_ascii_lowercase().find(".exe") {
                        &candidate[..exe_i + 4]
                    } else {
                        candidate
                    };
                    if !clean.is_empty() {
                        refs.push(clean.to_string());
                    }
                }
            }
        }
    }
    refs
}

#[cfg(not(windows))]
fn discover_uninstall_refs_for_path(_junction_path: &Path) -> Vec<String> {
    Vec::new()
}

/// Verifies that Uninstall registry references (`InstallLocation` / `UninstallString`)
/// pointing into `junction_path` still resolve cleanly through the Junction.
pub fn verify_uninstall_entries_for_junction(
    junction_path: &Path,
    uninstall_refs: &[String],
) -> Result<usize, String> {
    let root_norm = junction_path
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    let mut verified = 0usize;
    for raw in uninstall_refs {
        let norm = raw.replace('/', "\\").trim().trim_matches('"').to_string();
        let norm_l = norm.to_ascii_lowercase();
        if !norm_l.starts_with(&root_norm) {
            continue;
        }
        let suffix = norm[root_norm.len()..].trim_start_matches('\\');
        let resolved = if suffix.is_empty() {
            junction_path.to_path_buf()
        } else {
            junction_path.join(suffix.replace('\\', std::path::MAIN_SEPARATOR_STR))
        };
        if !resolved.exists() {
            return Err(format!(
                "إدخال إلغاء التثبيت (Uninstall) يشير إلى مسار غير موجود عبر الـ Junction: {}",
                resolved.display()
            ));
        }
        verified += 1;
    }
    Ok(verified)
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

pub(crate) fn copy_dir_into_guarded_dir(
    src: &Path,
    dst: &write_guard::GuardedDir,
) -> io::Result<(u64, u64)> {
    let mut bytes = 0u64;
    let mut files = 0u64;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let meta = fs::symlink_metadata(&src_path)?;
        if meta.file_type().is_symlink() || is_reparse_point_path(&src_path) {
            continue;
        }
        let fname = entry.file_name();
        let name = fname
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "اسم ملف غير صالح UTF-8"))?;
        if meta.is_dir() {
            let sub_dst = dst.create_subdir_exclusive(name)?;
            let (b, f) = copy_dir_into_guarded_dir(&src_path, &sub_dst)?;
            bytes = bytes.saturating_add(b);
            files = files.saturating_add(f);
        } else if meta.is_file() {
            let mut src_file = fs::File::open(&src_path)?;
            let mut dst_file = dst.create_file_exclusive(name)?;
            let copied = io::copy(&mut src_file, &mut dst_file)?;
            bytes = bytes.saturating_add(copied);
            files = files.saturating_add(1);
        }
    }
    Ok((bytes, files))
}

pub(crate) fn sibling_with_suffix(path: &Path, suffix: &str) -> io::Result<PathBuf> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "المسار ليس له مجلد أب"))?;
    let leaf = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "المسار ليس له اسم مجلد"))?;
    let mut name = OsString::from(leaf);
    name.push(suffix);
    Ok(parent.join(name))
}

#[cfg(windows)]
fn clean_win_path(p: &Path) -> String {
    p.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_string()
}

pub(crate) fn remove_tree_no_reparse(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || is_reparse_point_path(path) {
        if meta.is_dir() {
            return fs::remove_dir(path);
        }
        return fs::remove_file(path);
    }
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            remove_tree_no_reparse(&entry.path())?;
        }
        fs::remove_dir(path)
    } else {
        #[cfg(windows)]
        {
            #[allow(clippy::permissions_set_readonly_false)]
            {
                let mut perms = meta.permissions();
                if perms.readonly() {
                    perms.set_readonly(false);
                    let _ = fs::set_permissions(path, perms);
                }
            }
        }
        fs::remove_file(path)
    }
}

#[cfg(windows)]
mod win_nt {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use std::ptr;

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
    struct FileDispositionInfo {
        delete_file: u8,
    }

    const GENERIC_WRITE: u32 = 0x4000_0000;
    const DELETE_RIGHT: u32 = 0x0001_0000;
    const READ_ATTR: u32 = 0x80;
    const FILE_ADD_FILE: u32 = 2;
    const FILE_ADD_SUBDIRECTORY: u32 = 4;
    const FILE_GENERIC_WRITE_MASK: u32 = 0x0012_0116;
    const FILE_SHARE_ALL: u32 = 7;
    const OPEN: u32 = 1;
    const CREATE: u32 = 2;
    const DIR: u32 = 1;
    const NON_DIR: u32 = 0x40;
    const FILE_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const FSCTL_GET_REPARSE_POINT: u32 = 0x0009_00A8;
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
    const FILE_DISPOSITION_INFO_CLASS: i32 = 4;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[link(name = "kernel32")]
    extern "system" {
        fn QueryDosDeviceW(name: *const u16, target: *mut u16, size: u32) -> u32;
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
            hDevice: Handle,
            dwIoControlCode: u32,
            lpInBuffer: *const c_void,
            nInBufferSize: u32,
            lpOutBuffer: *mut c_void,
            nOutBufferSize: u32,
            lpBytesReturned: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
        fn SetFileInformationByHandle(
            h_file: Handle,
            file_information_class: i32,
            lp_file_information: *const c_void,
            dw_buffer_size: u32,
        ) -> i32;
        fn MoveFileExW(
            lpExistingFileName: *const u16,
            lpNewFileName: *const u16,
            dwFlags: u32,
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
        fn RtlNtStatusToDosError(status: i32) -> u32;
    }

    fn invalid() -> io::Error {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Invalid or unsafe Windows path",
        )
    }

    fn device_volume_for_letter(letter: u8) -> io::Result<String> {
        let name = [u16::from(letter), u16::from(b':'), 0];
        let mut buf = [0u16; 4096];
        let n = unsafe { QueryDosDeviceW(name.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        if n == 0 {
            return Err(io::Error::last_os_error());
        }
        let end = buf[..n as usize]
            .iter()
            .position(|&x| x == 0)
            .ok_or_else(invalid)?;
        let vol = String::from_utf16(&buf[..end]).map_err(|_| invalid())?;
        let id = vol
            .strip_prefix(r"\Device\HarddiskVolume")
            .ok_or_else(invalid)?;
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid());
        }
        Ok(vol)
    }

    fn parse_nt_dir_path(path: &Path) -> io::Result<String> {
        let s = path.to_str().ok_or_else(invalid)?;
        let b = s.as_bytes();
        if b.len() < 3
            || !b[0].is_ascii_alphabetic()
            || b[1] != b':'
            || !matches!(b[2], b'\\' | b'/')
        {
            return Err(invalid());
        }
        let mut nt = device_volume_for_letter(b[0].to_ascii_uppercase())?;
        let rest = &s[3..];
        if rest.is_empty() {
            nt.push('\\');
            return Ok(nt);
        }
        for part in rest.split(['\\', '/']) {
            let clean = write_guard::validate_component(part)?;
            nt.push('\\');
            nt.push_str(clean);
        }
        Ok(nt)
    }

    fn open_nt_with_root(
        root: Handle,
        name: &str,
        access: u32,
        disposition: u32,
        options: u32,
        file_attrs: u32,
        share: u32,
    ) -> io::Result<fs::File> {
        let mut wide: Vec<u16> = name.encode_utf16().collect();
        let length = u16::try_from(wide.len() * 2).map_err(|_| invalid())?;
        let mut string = UnicodeString {
            length,
            maximum_length: length,
            buffer: wide.as_mut_ptr(),
        };
        let mut attrs = ObjectAttributes {
            length: core::mem::size_of::<ObjectAttributes>() as u32,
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
        Ok(unsafe { fs::File::from_raw_handle(handle) })
    }

    fn open_nt_dir_existing(dir_path: &Path) -> io::Result<fs::File> {
        let nt = parse_nt_dir_path(dir_path)?;
        open_nt_with_root(
            ptr::null_mut(),
            &nt,
            READ_ATTR,
            OPEN,
            DIR,
            0,
            FILE_SHARE_ALL,
        )
    }

    fn set_delete_on_close(file: &fs::File) -> io::Result<()> {
        let disp = FileDispositionInfo { delete_file: 1 };
        let ok = unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle() as Handle,
                FILE_DISPOSITION_INFO_CLASS,
                (&disp as *const FileDispositionInfo).cast::<c_void>(),
                core::mem::size_of::<FileDispositionInfo>() as u32,
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn read_mount_point_substitute_name(handle: Handle) -> io::Result<String> {
        let mut buf = vec![0u8; 16 * 1024];
        let mut returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                FSCTL_GET_REPARSE_POINT,
                ptr::null(),
                0,
                buf.as_mut_ptr().cast::<c_void>(),
                buf.len() as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let n = returned as usize;
        if n < 16 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Reparse buffer too short",
            ));
        }
        let tag = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        if tag != IO_REPARSE_TAG_MOUNT_POINT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Reparse point is not an NTFS mount point",
            ));
        }
        let subst_off = u16::from_le_bytes(buf[8..10].try_into().unwrap()) as usize;
        let subst_len = u16::from_le_bytes(buf[10..12].try_into().unwrap()) as usize;
        let start = 16usize.saturating_add(subst_off);
        let end = start.saturating_add(subst_len);
        if end > n || !subst_len.is_multiple_of(2) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid mount point reparse offsets",
            ));
        }
        let u16s: Vec<u16> = buf[start..end]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        String::from_utf16(&u16s)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid UTF-16 mount target"))
    }

    pub(crate) fn create_ntfs_junction(junction_path: &Path, target_dir: &Path) -> io::Result<()> {
        // Target MUST already exist on verified G: before creating any junction pointing to it.
        drop(write_guard::open_dir_existing(target_dir)?);

        let parent = junction_path.parent().ok_or_else(invalid)?;
        let leaf = junction_path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(invalid)?;
        write_guard::validate_component(leaf)?;

        let parent_handle = open_nt_dir_existing(parent)?;
        let leaf_handle = open_nt_with_root(
            parent_handle.as_raw_handle() as Handle,
            leaf,
            GENERIC_WRITE | DELETE_RIGHT,
            CREATE,
            DIR | FILE_OPEN_REPARSE_POINT,
            FILE_ATTRIBUTE_DIRECTORY,
            FILE_SHARE_ALL,
        )?;

        let target_clean = clean_win_path(target_dir);
        let subst_str = format!("\\??\\{target_clean}");
        let print_str = target_clean;

        let subst_u16: Vec<u16> = std::ffi::OsStr::new(&subst_str).encode_wide().collect();
        let print_u16: Vec<u16> = std::ffi::OsStr::new(&print_str).encode_wide().collect();

        let subst_bytes = u16::try_from(subst_u16.len() * 2).map_err(|_| {
            let _ = set_delete_on_close(&leaf_handle);
            invalid()
        })?;
        let print_bytes = u16::try_from(print_u16.len() * 2).map_err(|_| {
            let _ = set_delete_on_close(&leaf_handle);
            invalid()
        })?;
        let path_buf_bytes = (subst_u16.len() + 1 + print_u16.len() + 1) * 2;
        let reparse_data_len = u16::try_from(8 + path_buf_bytes).map_err(|_| {
            let _ = set_delete_on_close(&leaf_handle);
            invalid()
        })?;

        let mut buf: Vec<u8> = Vec::with_capacity(8 + reparse_data_len as usize);
        buf.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
        buf.extend_from_slice(&reparse_data_len.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&subst_bytes.to_le_bytes());
        let print_offset = subst_bytes.saturating_add(2);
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

        let mut returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                leaf_handle.as_raw_handle() as Handle,
                FSCTL_SET_REPARSE_POINT,
                buf.as_ptr().cast::<c_void>(),
                buf.len() as u32,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            let err = io::Error::last_os_error();
            let _ = set_delete_on_close(&leaf_handle);
            return Err(err);
        }
        Ok(())
    }

    pub(crate) fn verify_junction_target_identity(
        junction_path: &Path,
        dest_path: &Path,
    ) -> Result<(), String> {
        let dest_guard = write_guard::open_dir_existing(dest_path)
            .map_err(|e| format!("المجلد الهدف غير صالح على القرص G:: {e}"))?;

        let parent = junction_path
            .parent()
            .ok_or_else(|| "مسار الرابط غير صالح".to_string())?;
        let leaf = junction_path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| "اسم مجلد الرابط غير صالح".to_string())?;
        write_guard::validate_component(leaf)
            .map_err(|e| format!("اسم مجلد الرابط غير صالح: {e}"))?;

        let parent_handle =
            open_nt_dir_existing(parent).map_err(|e| format!("تعذر فتح المجلد الأب للرابط: {e}"))?;
        let junc_handle = open_nt_with_root(
            parent_handle.as_raw_handle() as Handle,
            leaf,
            READ_ATTR,
            OPEN,
            DIR | FILE_OPEN_REPARSE_POINT,
            0,
            FILE_SHARE_ALL,
        )
        .map_err(|e| format!("تعذر فتح نقطة إعادة التوجيه للتحقق: {e}"))?;

        let subst = read_mount_point_substitute_name(junc_handle.as_raw_handle() as Handle)
            .map_err(|e| format!("نقطة إعادة التوجيه ليست NTFS MountPoint صالحاً: {e}"))?;
        let expected_subst = format!("\\??\\{}", clean_win_path(dest_path));
        if subst.trim_end_matches('\\').to_lowercase() != expected_subst.to_lowercase() {
            return Err(format!(
                "هدف NTFS Junction لا يطابق المجلد المنقول (فعلي: {subst}، متوقع: {expected_subst})"
            ));
        }

        // Open through the junction (without FILE_FLAG_OPEN_REPARSE_POINT) and verify exact file ID match
        let jw: Vec<u16> = junction_path
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        let followed_raw = unsafe {
            CreateFileW(
                jw.as_ptr(),
                READ_ATTR | 0x0010_0000,
                FILE_SHARE_ALL,
                ptr::null_mut(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                0,
            )
        };
        if followed_raw == INVALID_HANDLE_VALUE || followed_raw == 0 {
            return Err(format!(
                "تعذر فتح المجلد عبر NTFS Junction: {}",
                io::Error::last_os_error()
            ));
        }
        let followed_file = unsafe { fs::File::from_raw_handle(followed_raw as Handle) };
        let junc_fid = write_guard::handle_file_id(&followed_file)
            .map_err(|e| format!("تعذر قراءة هوية ملفات الرابط: {e}"))?;
        let dest_fid = dest_guard
            .file_id()
            .map_err(|e| format!("تعذر قراءة هوية ملفات الهدف: {e}"))?;
        if junc_fid != dest_fid {
            return Err("هوية المجلد المحلول عبر NTFS Junction لا تطابق الهدف على القرص G:".into());
        }
        Ok(())
    }

    pub(crate) fn remove_ntfs_junction_verified(
        junction_path: &Path,
        expected_target: Option<&Path>,
    ) -> io::Result<()> {
        let parent = junction_path.parent().ok_or_else(invalid)?;
        let leaf = junction_path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(invalid)?;
        write_guard::validate_component(leaf)?;

        let parent_handle = open_nt_dir_existing(parent)?;
        let junc_handle = open_nt_with_root(
            parent_handle.as_raw_handle() as Handle,
            leaf,
            DELETE_RIGHT | READ_ATTR,
            OPEN,
            DIR | FILE_OPEN_REPARSE_POINT,
            0,
            FILE_SHARE_ALL,
        )?;

        let subst = read_mount_point_substitute_name(junc_handle.as_raw_handle() as Handle)?;
        if let Some(target) = expected_target {
            let expected_subst = format!("\\??\\{}", clean_win_path(target));
            if subst.trim_end_matches('\\').to_lowercase() != expected_subst.to_lowercase() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Junction target does not match expected G: destination",
                ));
            }
        }
        set_delete_on_close(&junc_handle)
    }

    pub(crate) fn move_no_replace(src: &Path, dst: &Path) -> io::Result<()> {
        if fs::symlink_metadata(dst).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Destination path already exists",
            ));
        }
        let sw: Vec<u16> = src.as_os_str().encode_wide().chain(Some(0)).collect();
        let dw: Vec<u16> = dst.as_os_str().encode_wide().chain(Some(0)).collect();
        let ok = unsafe { MoveFileExW(sw.as_ptr(), dw.as_ptr(), 0) };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub(crate) fn create_restore_staging_dir(staging_path: &Path) -> io::Result<fs::File> {
        let parent = staging_path.parent().ok_or_else(invalid)?;
        let leaf = staging_path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(invalid)?;
        write_guard::validate_component(leaf)?;
        let parent_handle = open_nt_dir_existing(parent)?;
        open_nt_with_root(
            parent_handle.as_raw_handle() as Handle,
            leaf,
            READ_ATTR | FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY,
            CREATE,
            DIR,
            FILE_ATTRIBUTE_DIRECTORY,
            3,
        )
    }

    pub(crate) fn copy_tree_into_restore_handle(
        src_g: &Path,
        dst_handle: &fs::File,
    ) -> io::Result<(u64, u64)> {
        let mut bytes = 0u64;
        let mut files = 0u64;
        for entry in fs::read_dir(src_g)? {
            let entry = entry?;
            let sp = entry.path();
            let meta = fs::symlink_metadata(&sp)?;
            if meta.file_type().is_symlink() || is_reparse_point_path(&sp) {
                continue;
            }
            let fname = entry.file_name();
            let name = fname.to_str().ok_or_else(invalid)?;
            write_guard::validate_component(name)?;
            if meta.is_dir() {
                let sub = open_nt_with_root(
                    dst_handle.as_raw_handle() as Handle,
                    name,
                    READ_ATTR | FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY,
                    CREATE,
                    DIR,
                    FILE_ATTRIBUTE_DIRECTORY,
                    3,
                )?;
                let (b, f) = copy_tree_into_restore_handle(&sp, &sub)?;
                bytes = bytes.saturating_add(b);
                files = files.saturating_add(f);
            } else if meta.is_file() {
                let mut sf = fs::File::open(&sp)?;
                let mut df = open_nt_with_root(
                    dst_handle.as_raw_handle() as Handle,
                    name,
                    FILE_GENERIC_WRITE_MASK,
                    CREATE,
                    NON_DIR,
                    FILE_ATTRIBUTE_NORMAL,
                    3,
                )?;
                let n = io::copy(&mut sf, &mut df)?;
                bytes = bytes.saturating_add(n);
                files = files.saturating_add(1);
            }
        }
        Ok((bytes, files))
    }
}

#[cfg(windows)]
pub(crate) use win_nt::{
    copy_tree_into_restore_handle, create_ntfs_junction, create_restore_staging_dir,
    move_no_replace, remove_ntfs_junction_verified, verify_junction_target_identity,
};

#[cfg(not(windows))]
fn windows_only() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "AppMove requires Windows NTFS volumes",
    )
}

#[cfg(not(windows))]
pub(crate) fn create_ntfs_junction(_junction_path: &Path, _target_dir: &Path) -> io::Result<()> {
    Err(windows_only())
}

#[cfg(not(windows))]
pub(crate) fn verify_junction_target_identity(
    _junction_path: &Path,
    _dest_path: &Path,
) -> Result<(), String> {
    Err("التحقق من NTFS Junction متاح على نظام ويندوز فقط".into())
}

#[cfg(not(windows))]
pub(crate) fn remove_ntfs_junction_verified(
    _junction_path: &Path,
    _expected_target: Option<&Path>,
) -> io::Result<()> {
    Err(windows_only())
}

#[cfg(not(windows))]
pub(crate) fn move_no_replace(src: &Path, dst: &Path) -> io::Result<()> {
    let _ = (src, dst);
    Err(windows_only())
}

#[cfg(not(windows))]
pub(crate) fn create_restore_staging_dir(_staging_path: &Path) -> io::Result<fs::File> {
    Err(windows_only())
}

#[cfg(not(windows))]
pub(crate) fn copy_tree_into_restore_handle(
    _src_g: &Path,
    _dst_handle: &fs::File,
) -> io::Result<(u64, u64)> {
    Err(windows_only())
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
            if line.trim().is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() != 11 {
                continue;
            }
            let Ok(size_bytes) = parts[8].parse::<u64>() else {
                continue;
            };
            let Ok(file_count) = parts[9].parse::<u64>() else {
                continue;
            };
            if parts[0].is_empty() || parts[4].is_empty() || parts[6].is_empty() {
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
                size_bytes,
                file_count,
                moved_at: parts[10].into(),
            });
        }
        out
    }

    fn save_moved_records(&self, records: &[MovedAppRecord]) -> io::Result<()> {
        let has_delim = |s: &str| s.chars().any(|c| matches!(c, '\t' | '\r' | '\n' | '\0'));
        let sanitize_field = |s: &str| -> String {
            s.chars()
                .map(|c| {
                    if matches!(c, '\t' | '\r' | '\n' | '\0') {
                        ' '
                    } else {
                        c
                    }
                })
                .collect()
        };
        let mut buf = String::new();
        for r in records {
            if has_delim(&r.id)
                || has_delim(&r.category)
                || has_delim(&r.original_path)
                || has_delim(&r.original_drive)
                || has_delim(&r.moved_to_path)
                || has_delim(&r.current_drive)
                || has_delim(&r.moved_at)
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "TSV manifest field contains forbidden delimiter",
                ));
            }
            buf.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                r.id,
                sanitize_field(&r.name),
                sanitize_field(&r.publisher),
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
        write_guard::write_atomic_replace(&self.manifest_path(), buf.as_bytes())
    }

    /// Scans Windows Uninstall Registry hives, Program Files, `%LocalAppData%\Programs`,
    /// Steam/Epic/Riot libraries, and moved manifest across all drives, enriched with
    /// Windows Prefetch + BAM/DAM + UserAssist usage tracking for the Unused Programs Advisor.
    pub fn discover_apps(&self, drive_filter: Option<&str>) -> Vec<DetectedApp> {
        let moved = self.load_moved_records();
        let mut apps: Vec<DetectedApp> = Vec::new();
        let mut seen_paths = std::collections::HashSet::<String>::new();
        let mut seen_names = std::collections::HashSet::<String>::new();
        let usage_snap = usage::collect_windows_usage_snapshot();
        let reg_apps = usage::discover_registry_apps();
        let now_secs = usage::now_unix_secs();

        // Index registry entries by normalized install path AND by normalized display name
        let mut reg_by_path: std::collections::HashMap<String, &usage::RegistryAppEntry> =
            std::collections::HashMap::new();
        let mut reg_by_name: std::collections::HashMap<String, &usage::RegistryAppEntry> =
            std::collections::HashMap::new();
        for ra in &reg_apps {
            reg_by_name.insert(ra.display_name.to_ascii_lowercase(), ra);
            if let Some(loc) = &ra.install_location {
                reg_by_path.insert(
                    loc.to_string_lossy()
                        .trim_end_matches(&['\\', '/'][..])
                        .to_ascii_lowercase(),
                    ra,
                );
            }
        }

        // 1. Add all previously moved apps first so user always sees active junctions & can Restore
        for r in &moved {
            let key = r.original_path.to_ascii_lowercase();
            seen_paths.insert(key.clone());
            seen_names.insert(r.name.to_ascii_lowercase());
            let orig = PathBuf::from(&r.original_path);
            let active = is_reparse_point_path(&orig);
            let reg = reg_by_path
                .get(key.trim_end_matches(&['\\', '/'][..]))
                .or_else(|| reg_by_name.get(&r.name.to_ascii_lowercase()))
                .copied();
            let lookup_dir = PathBuf::from(&r.moved_to_path);
            let used = usage_snap
                .lookup_app(&lookup_dir, &r.name)
                .or_else(|| usage_snap.lookup_app(&orig, &r.name));
            let (usage_status, last_used_days) = usage::classify_usage(
                used.as_ref().map(|u| u.0),
                reg.and_then(|x| x.install_date_unix),
                now_secs,
            );
            apps.push(DetectedApp {
                id: r.id.clone(),
                name: r.name.clone(),
                publisher: r.publisher.clone(),
                version: reg.map(|x| x.version.clone()).unwrap_or_default(),
                category: r.category.clone(),
                drive_letter: r.current_drive.clone(),
                original_drive_letter: r.original_drive.clone(),
                install_path: orig,
                size_bytes: r.size_bytes,
                size_origin: AppSizeOrigin::MoveRecord,
                file_count: r.file_count,
                is_movable: true,
                block_reason_ar: None,
                is_moved: true,
                moved_to_path: Some(lookup_dir),
                moved_at: Some(r.moved_at.clone()),
                junction_active: active,
                is_running: false,
                last_used_days,
                usage_status,
                usage_source: used.map(|u| u.1).unwrap_or_default(),
                uninstall_cmd: reg.and_then(|x| x.uninstall_cmd.clone()),
                repair_cmd: reg.and_then(|x| x.repair_cmd.clone()),
            });
        }

        // 2. Discover installed program folders across all drives (+ %LocalAppData%\Programs)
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
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let p = PathBuf::from(local_app).join("Programs");
            if p.is_dir() {
                candidate_roots.push((p, "utility"));
            }
        }

        // Query Windows services once (hidden, no CMD window) instead of once per folder.
        let services = snapshot_windows_services();

        for (root, default_cat) in candidate_roots {
            let Ok(entries) = fs::read_dir(&root) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_dir() || is_reparse_point_path(&p) {
                    continue;
                }
                let key = p
                    .to_string_lossy()
                    .trim_end_matches(&['\\', '/'][..])
                    .to_ascii_lowercase();
                if seen_paths.contains(&key) {
                    continue;
                }
                // Skip blocked system/denylisted folders before walking their files.
                if check_move_allowed(&p).is_err() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                let (size_bytes, file_count) = measure_dir(&p);
                // Show programs >= 20 MB (previously 150 MB) so Unused Programs Advisor sees mid-sized apps too
                if size_bytes < 20 * 1024 * 1024 {
                    continue;
                }
                seen_paths.insert(key.clone());
                let name_l = name.to_ascii_lowercase();
                seen_names.insert(name_l.clone());

                let reg = reg_by_path
                    .get(&key)
                    .or_else(|| reg_by_name.get(&name_l))
                    .copied();
                let used = usage_snap.lookup_app(&p, &name);
                let (usage_status, last_used_days) = usage::classify_usage(
                    used.as_ref().map(|u| u.0),
                    reg.and_then(|x| x.install_date_unix),
                    now_secs,
                );

                let drive_letter = extract_drive_letter(&p);
                let running_proc = find_running_process_in_dir(&p);
                let is_running = running_proc.is_some();
                let (is_movable, block_reason_ar) =
                    match check_move_allowed_on_disk_with_services(&p, &services) {
                        Ok(()) => {
                            if let Some(proc_name) = running_proc {
                                (
                                    false,
                                    Some(format!(
                                        "البرنامج قيد التشغيل ({proc_name}) — أغلقه أولاً قبل النقل"
                                    )),
                                )
                            } else {
                                (true, None)
                            }
                        }
                        Err(msg) => (false, Some(msg)),
                    };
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
                    name: reg.map(|x| x.display_name.clone()).unwrap_or(name),
                    publisher: reg.map(|x| x.publisher.clone()).unwrap_or_else(|| {
                        root.file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Windows")
                            .to_string()
                    }),
                    version: reg.map(|x| x.version.clone()).unwrap_or_default(),
                    category: category.into(),
                    drive_letter: drive_letter.clone(),
                    original_drive_letter: drive_letter,
                    install_path: p,
                    size_bytes,
                    size_origin: AppSizeOrigin::ObservedFolder,
                    file_count,
                    is_movable,
                    block_reason_ar,
                    is_moved: false,
                    moved_to_path: None,
                    moved_at: None,
                    junction_active: false,
                    is_running,
                    last_used_days,
                    usage_status,
                    usage_source: used.map(|u| u.1).unwrap_or_default(),
                    uninstall_cmd: reg.and_then(|x| x.uninstall_cmd.clone()),
                    repair_cmd: reg.and_then(|x| x.repair_cmd.clone()),
                });
            }
        }

        // 3. Add Registry-installed programs not already covered by folder scan (for Uninstall / Unused Advisor)
        for ra in reg_apps {
            let name_l = ra.display_name.to_ascii_lowercase();
            if seen_names.contains(&name_l) {
                continue;
            }
            if let Some(loc) = &ra.install_location {
                let k = loc
                    .to_string_lossy()
                    .trim_end_matches(&['\\', '/'][..])
                    .to_ascii_lowercase();
                if seen_paths.contains(&k) {
                    continue;
                }
                seen_paths.insert(k);
            }
            seen_names.insert(name_l);

            let install_path = ra.install_location.clone().unwrap_or_default();
            let drive_letter = if install_path.as_os_str().is_empty() {
                "C".to_string()
            } else {
                extract_drive_letter(&install_path)
            };
            let used = usage_snap.lookup_app(&install_path, &ra.display_name);
            let (usage_status, last_used_days) =
                usage::classify_usage(used.as_ref().map(|u| u.0), ra.install_date_unix, now_secs);
            let is_movable = !install_path.as_os_str().is_empty()
                && install_path.is_dir()
                && check_move_allowed(&install_path).is_ok();
            let block_reason_ar = if is_movable {
                None
            } else {
                Some("متاح لإزالة التثبيت أو الإصلاح من إدارة البرامج".into())
            };
            let id = format!(
                "reg-{:x}",
                fnv1a_64(ra.display_name.to_ascii_lowercase().as_bytes())
            );
            let (size_bytes, size_origin) = registry_app_size(ra.estimated_size_bytes);
            apps.push(DetectedApp {
                id,
                name: ra.display_name,
                publisher: ra.publisher,
                version: ra.version,
                category: "utility".into(),
                drive_letter: drive_letter.clone(),
                original_drive_letter: drive_letter,
                install_path,
                size_bytes,
                size_origin,
                file_count: 0,
                is_movable,
                block_reason_ar,
                is_moved: false,
                moved_to_path: None,
                moved_at: None,
                junction_active: false,
                is_running: false,
                last_used_days,
                usage_status,
                usage_source: used.map(|u| u.1).unwrap_or_default(),
                uninstall_cmd: ra.uninstall_cmd,
                repair_cmd: ra.repair_cmd,
            });
        }

        if let Some(df) = drive_filter {
            let df_up = df.trim().trim_end_matches(':').to_ascii_uppercase();
            if !df_up.is_empty() && df_up != "ALL" {
                apps.retain(|a| a.drive_letter.eq_ignore_ascii_case(&df_up));
            }
        }

        apps.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
        apps.truncate(200);
        apps
    }

    /// Registry-derived uninstallers do not run under the Fadda write guard.
    pub fn uninstall_app(&self, _app: &DetectedApp) -> Result<String, String> {
        Err("إزالة التثبيت غير مسموحة: لا يمكن تقييد كتابة برنامج الإزالة.".into())
    }

    /// Registry-derived repair commands have the same unrestricted side effects.
    pub fn repair_app(&self, _app: &DetectedApp) -> Result<String, String> {
        Err("الإصلاح غير مسموح: لا يمكن تقييد كتابة برنامج الإصلاح.".into())
    }

    /// Moves any allowed folder or installed program from its current drive to `G:`
    /// and replaces the original path with a verified NTFS Directory Junction.
    pub fn move_path_to_drive(
        &self,
        source_path: &Path,
        app_name: &str,
        target_drive_letter: &str,
        subfolder: &str,
    ) -> Result<MoveOutcome, String> {
        let src_drive = extract_drive_letter_strict(source_path)
            .ok_or_else(|| "المسار المصدر غير صالح".to_string())?;
        check_move_allowed(source_path)?;
        if !is_ntfs_volume(source_path) {
            return Err(
                "القرص المصدر ليس NTFS — نقل البرامج بـ Directory Junction يتطلب NTFS".into(),
            );
        }
        let dst_drive = target_drive_letter
            .trim()
            .trim_end_matches(&[':', '\\', '/'][..])
            .to_ascii_uppercase();
        if dst_drive != "G" {
            return Err("ممنوع النقل لغير القرص G: — سياسة الحماية تسمح بالنقل إلى G: فقط.".into());
        }
        if src_drive == dst_drive {
            return Err("اختر درايف هدف مختلف عن الدرايف الحالي".into());
        }

        let (src_bytes, _src_files) = measure_dir(source_path);
        let dst_root = PathBuf::from(r"G:\");
        let free_bytes = get_free_bytes_for_path(&dst_root);
        let required = src_bytes.saturating_add(512 * 1024 * 1024);
        if free_bytes > 0 && free_bytes < required {
            return Err(format!(
                "المساحة الفارغة على G: غير كافية (محتاج {:.2} جيجا)",
                src_bytes as f64 / 1_073_741_824.0
            ));
        }

        let raw_leaf = if app_name.trim().is_empty() {
            source_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("MovedApp")
        } else {
            app_name
        };
        let folder_leaf = sanitize_name(raw_leaf);
        write_guard::validate_component(&folder_leaf)
            .map_err(|_| "اسم مجلد التطبيق الهدف غير صالح".to_string())?;

        let raw_sub = subfolder.trim();
        let sub = if raw_sub.is_empty() {
            "FaddaApps"
        } else {
            raw_sub
        };
        write_guard::validate_component(sub)
            .map_err(|_| "اسم المجلد الفرعي الهدف غير صالح".to_string())?;

        let dest_path = dst_root.join(sub).join(&folder_leaf);

        self.move_dir_to_dest_with_verifier(source_path, &dest_path, &folder_leaf, |_| Ok(()))
    }

    /// Core verified move + junction swap + mandatory post-move verification + fail-safe rollback.
    fn move_dir_to_dest_with_verifier<F>(
        &self,
        source_path: &Path,
        dest_path: &Path,
        folder_leaf: &str,
        extra_verify: F,
    ) -> Result<MoveOutcome, String>
    where
        F: Fn(&Path) -> Result<(), String>,
    {
        let t0 = Instant::now();
        let mut steps = Vec::new();

        // Step 1: Pre-flight validation
        let t_pre = Instant::now();
        let src_drive = extract_drive_letter_strict(source_path)
            .ok_or_else(|| "المسار المصدر غير صالح".to_string())?;
        let dst_drive = "G";
        write_guard::validate_component(folder_leaf)
            .map_err(|_| "اسم مجلد التطبيق الهدف غير صالح".to_string())?;
        check_move_allowed(source_path)?;
        if !source_path.is_dir() {
            return Err(format!("المجلد غير موجود: {}", source_path.display()));
        }
        if is_reparse_point_path(source_path) {
            return Err("هذا المجلد منقول بالفعل عبر NTFS Junction".into());
        }
        if !is_ntfs_volume(source_path) {
            return Err(
                "القرص المصدر ليس NTFS — نقل البرامج بـ Directory Junction يتطلب NTFS".into(),
            );
        }
        if dest_path.starts_with(source_path) || source_path.starts_with(dest_path) {
            return Err("لا يمكن النقل بين مسارين متداخلين".into());
        }
        check_move_allowed_on_disk(source_path)?;
        if let Some(proc_name) = find_running_process_in_dir(source_path) {
            return Err(format!(
                "البرنامج قيد التشغيل حالياً ({proc_name}) — أغلقه بالكامل ثم أعد المحاولة"
            ));
        }
        let backup_path = sibling_with_suffix(source_path, ".fadda_moving_bak")
            .map_err(|e| format!("تعذر تحديد مسار النسخة الاحتياطية: {e}"))?;
        if fs::symlink_metadata(&backup_path).is_ok() {
            return Err(format!(
                "مسار النسخة الاحتياطية المؤقت موجود بالفعل: {}",
                backup_path.display()
            ));
        }
        require_appmove_stream_admission(source_path)
            .map_err(|reason| format!("{reason} ما بدأناش تجهيز الوجهة أو تبديل المصدر."))?;
        let (src_bytes, src_files) = measure_dir(source_path);
        let key_files = collect_key_files(source_path);
        steps.push(MoveStep {
            step: "preflight".into(),
            label_ar: "فحص الحماية (HardGuard + Denylist + إغلاق البرنامج + المساحة)".into(),
            status: "verified".into(),
            duration_ms: t_pre.elapsed().as_millis() as u64,
        });

        // Step 2: Exclusively acquire destination on verified G: BEFORE any copy or cleanup
        let t_copy = Instant::now();
        let copy_res = {
            let dst_guard = write_guard::create_dir_exclusive(dest_path).map_err(|e| {
                format!(
                    "تعذر حجز مجلد الوجهة على القرص G: ({}): {e}",
                    dest_path.display()
                )
            })?;
            copy_dir_into_guarded_dir(source_path, &dst_guard)
        };
        let (copied_bytes, copied_files) = match copy_res {
            Ok(counts) => counts,
            Err(e) => {
                let _ = write_guard::remove_tree_guarded(dest_path);
                return Err(format!("فشل النسخ (تم التراجع تلقائياً بدون أي ضرر): {e}"));
            }
        };
        steps.push(MoveStep {
            step: "copy".into(),
            label_ar: format!("نسخ {} ملف إلى {}", copied_files, dest_path.display()),
            status: "done".into(),
            duration_ms: t_copy.elapsed().as_millis() as u64,
        });

        // Step 3: Integrity verification
        let t_ver = Instant::now();
        if copied_bytes != src_bytes || copied_files != src_files {
            let _ = write_guard::remove_tree_guarded(dest_path);
            return Err(
                "فشل التحقق من تطابق الملفات (قد يكون البرنامج مفتوحاً) — تم الإلغاء بأمان".into(),
            );
        }
        steps.push(MoveStep {
            step: "verify".into(),
            label_ar: "تطابق 100% في الحجم وعدد الملفات".into(),
            status: "verified".into(),
            duration_ms: t_ver.elapsed().as_millis() as u64,
        });

        // Recheck the actual source before the swap. Do not delete either
        // source or the newly acquired destination on an uncertain observation.
        if let Err(reason) = require_appmove_stream_admission(source_path) {
            return Err(format!(
                "{reason} ما بدّلناش المصدر وما حاولناش حذف الوجهة اللي اتجهّزت."
            ));
        }

        // Step 4: Non-replacing atomic rename + bound NTFS Directory Junction
        let t_junc = Instant::now();
        if let Err(e) = move_no_replace(source_path, &backup_path) {
            let _ = write_guard::remove_tree_guarded(dest_path);
            return Err(format!(
                "تعذر قفل المجلد الأصلي (أغلق البرنامج أولاً وجرّب تاني): {e}"
            ));
        }

        if let Err(e) = create_ntfs_junction(source_path, dest_path) {
            return match move_no_replace(&backup_path, source_path) {
                Ok(()) => {
                    let _ = write_guard::remove_tree_guarded(dest_path);
                    Err(format!(
                        "فشل إنشاء NTFS Junction (تم استرجاع الأصل فوراً): {e}"
                    ))
                }
                Err(rb_err) => {
                    let _ = self.audit.record(
                        "move_app_rollback_failed",
                        &source_path.to_string_lossy(),
                        "ROLLBACK_FAILED",
                        &format!("junction={e}; restore_rename={rb_err}"),
                    );
                    Err(format!(
                        "فشل إنشاء NTFS Junction ({e}) وتعذر استعادة المجلد الأصلي ({rb_err}) — تم الإبقاء على النسخة السليمة في {}",
                        dest_path.display()
                    ))
                }
            };
        }
        steps.push(MoveStep {
            step: "junction".into(),
            label_ar: format!("إنشاء NTFS Directory Junction في {}", source_path.display()),
            status: "done".into(),
            duration_ms: t_junc.elapsed().as_millis() as u64,
        });

        let rollback_after_junction = |reason: &str| -> String {
            if let Err(rem_err) = remove_ntfs_junction_verified(source_path, Some(dest_path)) {
                let _ = self.audit.record(
                    "move_app_rollback_failed",
                    &source_path.to_string_lossy(),
                    "ROLLBACK_FAILED",
                    &format!("reason={reason}; remove_junction={rem_err}"),
                );
                return format!(
                    "فشل التحقق بعد النقل ({reason}) وتعذر إزالة NTFS Junction ({rem_err}) — تم الإبقاء على النسخة السليمة في {}",
                    dest_path.display()
                );
            }
            if let Err(ren_err) = move_no_replace(&backup_path, source_path) {
                let _ = self.audit.record(
                    "move_app_rollback_failed",
                    &source_path.to_string_lossy(),
                    "ROLLBACK_FAILED",
                    &format!("reason={reason}; rename_backup={ren_err}"),
                );
                return format!(
                    "فشل التحقق بعد النقل ({reason}) وتعذر استعادة النسخة الاحتياطية ({ren_err}) — تم الإبقاء على النسخة السليمة في {}",
                    dest_path.display()
                );
            }
            let _ = write_guard::remove_tree_guarded(dest_path);
            let _ = self.audit.record(
                "move_app_rollback",
                &source_path.to_string_lossy(),
                "ROLLED_BACK",
                reason,
            );
            format!(
                "فشل التحقق بعد النقل ({reason}) — تم التراجع التلقائي واسترجاع البرنامج كما كان"
            )
        };

        // Step 5: Mandatory junction + target identity verification BEFORE deleting backup
        let t_post = Instant::now();
        if let Err(reason) =
            verify_junction_post_move(source_path, dest_path, &key_files, src_bytes, src_files)
                .and_then(|()| extra_verify(source_path))
        {
            return Err(rollback_after_junction(&reason));
        }
        steps.push(MoveStep {
            step: "post_verify".into(),
            label_ar: "التحقق من عمل الـ Junction والملفات التنفيذية بنجاح".into(),
            status: "verified".into(),
            duration_ms: t_post.elapsed().as_millis() as u64,
        });

        // The original source now resides at backup_path. Refuse before
        // committing the manifest if named/unknown metadata is observed.
        if let Err(reason) = require_appmove_stream_admission(&backup_path) {
            return Err(rollback_after_junction(&reason));
        }

        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let id = format!(
            "app-{:x}",
            fnv1a_64(
                source_path
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .as_bytes()
            )
        );

        // Persist manifest BEFORE deleting source backup; roll back cleanly if manifest save fails.
        let mut records = self.load_moved_records();
        records.retain(|r| r.id != id);
        records.push(MovedAppRecord {
            id: id.clone(),
            name: folder_leaf.to_string(),
            publisher: "Windows".into(),
            category: "utility".into(),
            original_path: source_path.to_string_lossy().into_owned(),
            original_drive: src_drive.clone(),
            moved_to_path: dest_path.to_string_lossy().into_owned(),
            current_drive: dst_drive.to_string(),
            size_bytes: copied_bytes,
            file_count: copied_files,
            moved_at: format!("{now_secs}"),
        });
        if let Err(e) = self.save_moved_records(&records) {
            return Err(rollback_after_junction(&format!(
                "فشل حفظ سجل البرامج المنقولة على G:: {e}"
            )));
        }

        // Step 6: Remove source backup ONLY after verification + manifest persistence succeeded.
        // This final path census is not a race-proof snapshot. On any named or
        // unknown result retain the original backup rather than delete it.
        let t_clean = Instant::now();
        if let Err(reason) = require_appmove_stream_admission(&backup_path) {
            return Err(format!(
                "اتنقل المجلد واتسجّل الرابط، لكن فضّي ما حاولش يحذف نسخة المصدر في {}. {reason}",
                backup_path.display()
            ));
        }
        let _ = remove_tree_no_reparse(&backup_path);
        steps.push(MoveStep {
            step: "cleanup".into(),
            label_ar: app_move_source_cleanup_label(&src_drive),
            status: "done".into(),
            duration_ms: t_clean.elapsed().as_millis() as u64,
        });

        let _ = self.audit.record(
            "move_app",
            &source_path.to_string_lossy(),
            "MOVED",
            &dest_path.to_string_lossy(),
        );

        Ok(MoveOutcome {
            app_id: id,
            app_name: folder_leaf.to_string(),
            source_path: source_path.to_string_lossy().into_owned(),
            destination_path: dest_path.to_string_lossy().into_owned(),
            junction_path: source_path.to_string_lossy().into_owned(),
            moved_bytes: copied_bytes,
            elapsed_ms: t0.elapsed().as_millis() as u64,
            junction_created: true,
            steps,
            message_ar: format!("تم نقل «{folder_leaf}» إلى G: بنجاح مع NTFS Junction نشط!"),
        })
    }

    /// Reverses a verified NTFS junction move: stages & verifies files in a sibling on the
    /// original volume BEFORE removing the verified junction, and preserves G: on any failure.
    pub fn restore_moved_app(&self, app_id: &str) -> Result<MoveOutcome, String> {
        let t0 = Instant::now();
        let mut records = self.load_moved_records();
        let Some(pos) = records.iter().position(|r| r.id == app_id) else {
            return Err("السجل غير موجود للبرنامج المنقول".into());
        };
        let rec = records[pos].clone();
        let orig_path = PathBuf::from(&rec.original_path);
        let moved_path = PathBuf::from(&rec.moved_to_path);

        if write_guard::validate_write_path(&moved_path).is_err() || !moved_path.is_dir() {
            return Err("المجلد المنقول غير موجود أو غير صالح على القرص G:".into());
        }
        check_move_allowed(&orig_path)?;
        if !is_ntfs_volume(&orig_path) {
            return Err("المسار الأصلي ليس على وحدة NTFS صالحة".into());
        }
        if let Some(proc_name) = find_running_process_in_dir(&orig_path)
            .or_else(|| find_running_process_in_dir(&moved_path))
        {
            return Err(format!(
                "البرنامج قيد التشغيل حالياً ({proc_name}) — أغلقه بالكامل ثم أعد الاستعادة"
            ));
        }

        // Verify live junction points to the exact G: target BEFORE mutating anything.
        verify_junction_target_identity(&orig_path, &moved_path)
            .map_err(|e| format!("فشل التحقق من رابط NTFS Junction قبل الاستعادة: {e}"))?;

        let restore_staging = sibling_with_suffix(&orig_path, ".fadda_restoring_tmp")
            .map_err(|e| format!("تعذر تحديد مسار التجهيز المؤقت للاستعادة: {e}"))?;
        if fs::symlink_metadata(&restore_staging).is_ok() {
            return Err(format!(
                "مجلد التجهيز المؤقت موجود بالفعل: {}",
                restore_staging.display()
            ));
        }

        require_appmove_stream_admission(&moved_path)
            .map_err(|reason| format!("{reason} ما بدأناش تجهيز الاستعادة أو تبديل الرابط."))?;
        let (src_bytes, src_files) = measure_dir(&moved_path);
        let mut steps = Vec::new();

        // Step 1: Copy into exclusive sibling staging directory while live junction remains active
        let t1 = Instant::now();
        let staging_handle = create_restore_staging_dir(&restore_staging)
            .map_err(|e| format!("تعذر إنشاء مجلد التجهيز للاستعادة: {e}"))?;
        let copy_res = copy_tree_into_restore_handle(&moved_path, &staging_handle);
        drop(staging_handle);
        let (copied_bytes, copied_files) = match copy_res {
            Ok(counts) => counts,
            Err(e) => {
                let _ = remove_tree_no_reparse(&restore_staging);
                return Err(format!(
                    "فشل تجهيز ملفات الاستعادة (الرابط ونسخة G: ما زالا سليمين): {e}"
                ));
            }
        };
        if copied_bytes != src_bytes || copied_files != src_files {
            let _ = remove_tree_no_reparse(&restore_staging);
            return Err(
                "عدم تطابق الملفات المجهزة للاستعادة — تم الإلغاء والحفاظ على نسخة G:".into(),
            );
        }
        steps.push(MoveStep {
            step: "copy_back".into(),
            label_ar: format!("تجهيز والتحقق من {} ملف قبل التبديل", copied_files),
            status: "verified".into(),
            duration_ms: t1.elapsed().as_millis() as u64,
        });

        // Recheck the source before removing its verified junction. Retain
        // the source and staging on uncertainty; do not introduce new cleanup.
        if let Err(reason) = require_appmove_stream_admission(&moved_path) {
            return Err(format!(
                "{reason} الرابط ونسخة G: ما اتبدّلوش، وما حاولناش حذف مجلد التجهيز."
            ));
        }

        // Step 2: Remove ONLY the verified junction and move verified staging into place
        let t2 = Instant::now();
        if let Err(e) = remove_ntfs_junction_verified(&orig_path, Some(&moved_path)) {
            let _ = remove_tree_no_reparse(&restore_staging);
            return Err(format!(
                "فشل إزالة NTFS Junction (أغلق البرنامج أولاً — نسخة G: محفوظة): {e}"
            ));
        }
        if let Err(e) = move_no_replace(&restore_staging, &orig_path) {
            let _ = create_ntfs_junction(&orig_path, &moved_path);
            let _ = self.audit.record(
                "restore_app_failed",
                &rec.original_path,
                "FAILED_PRESERVED_G",
                &format!("{e}"),
            );
            return Err(format!(
                "فشل نقل المجلد المُستعاد إلى مكانه الأصلي ({e}) — تم الحفاظ على نسخة G: سليمة في {}",
                moved_path.display()
            ));
        }
        steps.push(MoveStep {
            step: "remove_junction".into(),
            label_ar: "إزالة رابط NTFS Junction وتثبيت المجلد الأصلي".into(),
            status: "done".into(),
            duration_ms: t2.elapsed().as_millis() as u64,
        });

        // Step 3: Persist updated manifest BEFORE removing G: copy
        records.remove(pos);
        if let Err(e) = self.save_moved_records(&records) {
            return Err(format!(
                "تمت استعادة الملفات لكن تعذر تحديث سجل البرامج ({e}) — تم الإبقاء على نسخة G: مؤقتاً"
            ));
        }

        let t3 = Instant::now();
        if let Err(reason) = require_appmove_stream_admission(&moved_path) {
            return Err(format!(
                "اتثبت المجلد الأصلي واتحدّث السجل، لكن فضّي ما حاولش يحذف النسخة على G: في {}. {reason}",
                moved_path.display()
            ));
        }
        let _ = write_guard::remove_tree_guarded(&moved_path);
        let _ = self.audit.record(
            "restore_app",
            &rec.original_path,
            "RESTORED",
            &rec.moved_to_path,
        );
        steps.push(MoveStep {
            step: "cleanup".into(),
            label_ar: "تنظيف النسخة المؤقتة على G:".into(),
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

// Keep the legacy numeric zero only for sorting and existing serialization
// when there is no installer estimate; native presentation uses the origin.
fn registry_app_size(estimated_bytes: Option<u64>) -> (u64, AppSizeOrigin) {
    match estimated_bytes {
        Some(bytes) => (bytes, AppSizeOrigin::InstallerEstimate),
        None => (0, AppSizeOrigin::Unavailable),
    }
}

fn require_appmove_stream_admission(path: &Path) -> Result<(), String> {
    appmove_stream_admission::require_no_named_data_streams(path)
        .map_err(|reason| reason.message_ar().to_owned())
}

fn app_move_source_cleanup_label(source_drive: &str) -> String {
    format!(
        "محاولة إزالة النسخة الاحتياطية من المصدر {source_drive}: (المساحة اللي اتوفّرت مش مقاسة)"
    )
}

fn extract_drive_letter_strict(path: &Path) -> Option<String> {
    let s = path.to_str()?;
    let b = s.as_bytes();
    if b.len() >= 4 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') {
        Some((b[0] as char).to_ascii_uppercase().to_string())
    } else {
        None
    }
}

fn sanitize_name(s: &str) -> String {
    let filtered: String = s
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        .collect();
    let trimmed = filtered.trim().trim_end_matches([' ', '.']).to_string();
    if trimmed == "." || trimmed == ".." {
        String::new()
    } else {
        trimmed
    }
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
        assert!(
            check_move_allowed(Path::new(r"C:\Program Files\Kaspersky Lab\Kaspersky")).is_err()
        );
        assert!(
            check_move_allowed(Path::new(r"C:\Program Files\Malwarebytes\Anti-Malware")).is_err()
        );
        assert!(check_move_allowed(Path::new(r"C:\Program Files\WindowsApps\SomeUwpApp")).is_err());
        assert!(check_move_allowed(Path::new(r"C:\Program Files\Riot Vanguard")).is_err());
        assert!(check_move_allowed(Path::new(r"C:\Program Files\EasyAntiCheat")).is_err());
        assert!(check_move_allowed(Path::new(r"C:\Program Files\Adobe")).is_ok());
        assert!(check_move_allowed(Path::new(r"D:\SteamLibrary\steamapps\common\Game")).is_ok());
    }

    #[test]
    fn registry_size_preserves_zero_and_missing_with_unchanged_numeric_values() {
        assert_eq!(
            registry_app_size(Some(4096)),
            (4096, AppSizeOrigin::InstallerEstimate)
        );
        assert_eq!(
            registry_app_size(Some(0)),
            (0, AppSizeOrigin::InstallerEstimate)
        );
        assert_eq!(registry_app_size(None), (0, AppSizeOrigin::Unavailable));
    }

    #[test]
    fn app_move_cleanup_receipt_reports_attempt_and_unmeasured_source_space() {
        for (source, expected) in [
            (
                "C",
                "محاولة إزالة النسخة الاحتياطية من المصدر C: (المساحة اللي اتوفّرت مش مقاسة)",
            ),
            (
                "D",
                "محاولة إزالة النسخة الاحتياطية من المصدر D: (المساحة اللي اتوفّرت مش مقاسة)",
            ),
        ] {
            let label = app_move_source_cleanup_label(source);
            assert_eq!(label, expected);
            assert!(!label.contains("G:")); // A destination is not the cleaned volume.
        }
    }

    #[test]
    fn critical_services_denylist_blocks_service_paths() {
        assert!(check_move_allowed(Path::new(r"C:\Program Files\TrustedInstaller")).is_err());
        assert!(check_move_allowed(Path::new(r"C:\Program Files\Windows Update")).is_err());
        assert!(check_move_allowed(Path::new(r"C:\Program Files\SecurityHealthService")).is_err());
        assert!(check_move_allowed(Path::new(r"C:\Program Files\DiagTrack")).is_err());
        assert!(
            check_move_allowed(Path::new(r"C:\Program Files\Microsoft Monitoring Agent")).is_err()
        );
    }

    #[test]
    fn uninstall_and_repair_are_denied() {
        let mover = AppMover::new(StorageRoot {
            root: PathBuf::from(r"G:\FaddaMoverUnit"),
        });
        let dummy = DetectedApp {
            id: "reg-1".into(),
            name: "Dummy".into(),
            publisher: "Pub".into(),
            version: "1.0".into(),
            category: "utility".into(),
            drive_letter: "C".into(),
            original_drive_letter: "C".into(),
            install_path: PathBuf::from(r"C:\Program Files\Dummy"),
            size_bytes: 0,
            size_origin: AppSizeOrigin::Unavailable,
            file_count: 0,
            is_movable: false,
            block_reason_ar: None,
            is_moved: false,
            moved_to_path: None,
            moved_at: None,
            junction_active: false,
            is_running: false,
            last_used_days: None,
            usage_status: AppUsageStatus::Unknown,
            usage_source: String::new(),
            uninstall_cmd: Some(r"C:\Program Files\Dummy\uninstall.exe".into()),
            repair_cmd: Some(r"C:\Program Files\Dummy\repair.exe".into()),
        };
        assert!(mover.uninstall_app(&dummy).is_err());
        assert!(mover.repair_app(&dummy).is_err());
        assert!(usage::launch_app_command("calc.exe", "test").is_err());
    }

    #[test]
    fn rejects_non_g_destination_and_traversal_names() {
        let mover = AppMover::new(StorageRoot {
            root: PathBuf::from(r"G:\FaddaMoverUnit"),
        });
        assert!(mover
            .move_path_to_drive(Path::new(r"D:\SomeApp"), "App", "C", "FaddaApps")
            .is_err());
        assert!(mover
            .move_path_to_drive(Path::new(r"D:\SomeApp"), "App", "D", "FaddaApps")
            .is_err());
        assert!(mover
            .move_path_to_drive(Path::new(r"G:\SomeApp"), "App", "G", "FaddaApps")
            .is_err());
        assert!(mover
            .move_path_to_drive(Path::new(r"D:\SomeApp"), "App", "G", "..")
            .is_err());
        assert!(mover
            .move_path_to_drive(Path::new(r"D:\SomeApp"), "..", "G", "FaddaApps")
            .is_err());
        assert!(mover
            .move_path_to_drive(Path::new(r"D:\SomeApp"), "CON", "G", "FaddaApps")
            .is_err());
    }

    #[test]
    fn tsv_rejects_delimiter_injection() {
        let mover = AppMover::new(StorageRoot {
            root: PathBuf::from(r"G:\FaddaMoverUnit"),
        });
        let bad = MovedAppRecord {
            id: "id\tbad".into(),
            name: "App".into(),
            publisher: "Pub".into(),
            category: "utility".into(),
            original_path: r"D:\App".into(),
            original_drive: "D".into(),
            moved_to_path: r"G:\FaddaApps\App".into(),
            current_drive: "G".into(),
            size_bytes: 10,
            file_count: 1,
            moved_at: "1".into(),
        };
        assert!(mover.save_moved_records(&[bad]).is_err());
    }

    #[cfg(windows)]
    fn acquire_g_test_root(prefix: &str) -> write_guard::GuardedDir {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = PathBuf::from(format!(r"G:\{prefix}_{}_{}", std::process::id(), nanos));
        write_guard::create_dir_exclusive(&path)
            .expect("exclusive G: test fixture dir must succeed")
    }

    #[cfg(windows)]
    #[test]
    fn on_disk_denylist_blocks_uwp_and_kernel_drivers() {
        use std::io::Write;
        let base_guard = acquire_g_test_root("FaddaMoverDeny");
        let base = base_guard.path().to_path_buf();

        let uwp_guard = base_guard.create_subdir_exclusive("UwpApp").unwrap();
        uwp_guard
            .create_file_exclusive("AppxManifest.xml")
            .unwrap()
            .write_all(b"<Package/>")
            .unwrap();

        let drv_guard = base_guard.create_subdir_exclusive("DriverApp").unwrap();
        let drv_bin = drv_guard.create_subdir_exclusive("bin").unwrap();
        drv_bin
            .create_file_exclusive("filter.sys")
            .unwrap()
            .write_all(b"MZ-driver")
            .unwrap();

        let clean_guard = base_guard.create_subdir_exclusive("CleanApp").unwrap();
        clean_guard
            .create_file_exclusive("app.exe")
            .unwrap()
            .write_all(b"MZ-app")
            .unwrap();

        assert!(check_move_allowed_on_disk(uwp_guard.path()).is_err());
        assert!(check_move_allowed_on_disk(drv_guard.path()).is_err());
        assert!(check_move_allowed_on_disk(clean_guard.path()).is_ok());

        drop(clean_guard);
        drop(drv_bin);
        drop(drv_guard);
        drop(uwp_guard);
        drop(base_guard);
        write_guard::remove_tree_guarded(&base).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn move_and_restore_on_verified_g_fixture_verifies_junction_identity() {
        use std::io::Write;
        let base_guard = acquire_g_test_root("FaddaMoverOk");
        let base = base_guard.path().to_path_buf();

        let storage_guard = base_guard.create_subdir_exclusive("storage").unwrap();
        let src_parent = base_guard.create_subdir_exclusive("src_vol").unwrap();
        let app_guard = src_parent.create_subdir_exclusive("SampleApp").unwrap();
        let data_guard = app_guard.create_subdir_exclusive("data").unwrap();
        app_guard
            .create_file_exclusive("sample.exe")
            .unwrap()
            .write_all(b"MZ-SAMPLE-EXECUTABLE")
            .unwrap();
        data_guard
            .create_file_exclusive("cfg.bin")
            .unwrap()
            .write_all(b"0123456789ABCDEF")
            .unwrap();

        let src_dir = app_guard.path().to_path_buf();
        let storage_dir = storage_guard.path().to_path_buf();
        let dst_dir = base.join("dst_vol").join("FaddaApps").join("SampleApp");
        let expected_bytes = 20u64 + 16u64;

        drop(data_guard);
        drop(app_guard);
        drop(src_parent);
        drop(storage_guard);
        drop(base_guard);

        let mover = AppMover::new(StorageRoot {
            root: storage_dir.clone(),
        });

        let out = mover
            .move_dir_to_dest_with_verifier(&src_dir, &dst_dir, "SampleApp", |_| Ok(()))
            .expect("G: fixture move should succeed");

        assert!(out.junction_created);
        assert_eq!(out.moved_bytes, expected_bytes);
        assert!(is_reparse_point_path(&src_dir));
        assert!(verify_junction_target_identity(&src_dir, &dst_dir).is_ok());
        assert_eq!(
            fs::read(src_dir.join("sample.exe")).unwrap(),
            b"MZ-SAMPLE-EXECUTABLE"
        );
        assert_eq!(
            fs::read(src_dir.join("data").join("cfg.bin")).unwrap(),
            b"0123456789ABCDEF"
        );

        let restored = mover
            .restore_moved_app(&out.app_id)
            .expect("restore should succeed");
        assert!(!restored.junction_created);
        assert_eq!(restored.moved_bytes, expected_bytes);
        assert!(!is_reparse_point_path(&src_dir));
        assert!(!dst_dir.exists());
        assert!(mover.load_moved_records().is_empty());
        assert_eq!(
            fs::read(src_dir.join("sample.exe")).unwrap(),
            b"MZ-SAMPLE-EXECUTABLE"
        );

        write_guard::remove_tree_guarded(&base).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn failed_post_move_verification_rolls_back_cleanly_on_g() {
        use std::io::Write;
        let base_guard = acquire_g_test_root("FaddaMoverRollback");
        let base = base_guard.path().to_path_buf();

        let storage_guard = base_guard.create_subdir_exclusive("storage").unwrap();
        let src_parent = base_guard.create_subdir_exclusive("src_vol").unwrap();
        let app_guard = src_parent.create_subdir_exclusive("RollbackApp").unwrap();
        app_guard
            .create_file_exclusive("app.exe")
            .unwrap()
            .write_all(b"ORIGINAL-EXE-BYTES")
            .unwrap();

        let src_dir = app_guard.path().to_path_buf();
        let storage_dir = storage_guard.path().to_path_buf();
        let dst_dir = base.join("dst_vol").join("FaddaApps").join("RollbackApp");

        drop(app_guard);
        drop(src_parent);
        drop(storage_guard);
        drop(base_guard);

        let mover = AppMover::new(StorageRoot { root: storage_dir });

        let err = mover
            .move_dir_to_dest_with_verifier(&src_dir, &dst_dir, "RollbackApp", |_| {
                Err("injected verification failure".into())
            })
            .expect_err("move must fail and roll back when post-verification fails");

        assert!(err.contains("injected verification failure"));
        assert!(!is_reparse_point_path(&src_dir));
        assert!(src_dir.is_dir());
        assert!(!dst_dir.exists());
        assert_eq!(
            fs::read(src_dir.join("app.exe")).unwrap(),
            b"ORIGINAL-EXE-BYTES"
        );
        assert!(mover.load_moved_records().is_empty());

        write_guard::remove_tree_guarded(&base).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn failed_destination_acquisition_never_deletes_preexisting_dir() {
        use std::io::Write;
        let base_guard = acquire_g_test_root("FaddaMoverPreexist");
        let base = base_guard.path().to_path_buf();

        let storage_guard = base_guard.create_subdir_exclusive("storage").unwrap();
        let src_parent = base_guard.create_subdir_exclusive("src_vol").unwrap();
        let app_guard = src_parent.create_subdir_exclusive("MyApp").unwrap();
        app_guard
            .create_file_exclusive("app.exe")
            .unwrap()
            .write_all(b"MZ-APP")
            .unwrap();

        let dst_parent = base_guard.create_subdir_exclusive("dst_vol").unwrap();
        let existing_dst = dst_parent.create_subdir_exclusive("MyApp").unwrap();
        existing_dst
            .create_file_exclusive("keep.txt")
            .unwrap()
            .write_all(b"DO-NOT-DELETE")
            .unwrap();

        let src_dir = app_guard.path().to_path_buf();
        let dst_dir = existing_dst.path().to_path_buf();
        let storage_dir = storage_guard.path().to_path_buf();

        drop(existing_dst);
        drop(dst_parent);
        drop(app_guard);
        drop(src_parent);
        drop(storage_guard);
        drop(base_guard);

        let mover = AppMover::new(StorageRoot { root: storage_dir });
        assert!(mover
            .move_dir_to_dest_with_verifier(&src_dir, &dst_dir, "MyApp", |_| Ok(()))
            .is_err());
        assert_eq!(
            fs::read(dst_dir.join("keep.txt")).unwrap(),
            b"DO-NOT-DELETE"
        );

        write_guard::remove_tree_guarded(&base).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn cross_volume_d_to_g_move_and_restore_when_d_available() {
        let Ok(cwd) = std::env::current_dir() else {
            return;
        };
        let cwd_s = cwd.to_string_lossy().to_ascii_uppercase();
        if !cwd_s.starts_with("D:\\") || !is_ntfs_volume(Path::new(r"D:\")) {
            return;
        }
        if !Path::new(r"G:\").exists() {
            return;
        }

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let d_base =
            cwd.join("target")
                .join(format!("fadda_cross_d_{}_{}", std::process::id(), nanos));
        let d_src = d_base.join("CrossApp");
        if fs::create_dir_all(&d_src).is_err() {
            return;
        }
        fs::write(d_src.join("cross.exe"), b"MZ-CROSS-VOL").unwrap();

        let g_guard = acquire_g_test_root("FaddaCrossG");
        let g_base = g_guard.path().to_path_buf();
        let g_storage = g_base.join("storage");
        drop(g_guard);
        write_guard::create_dirs(&g_storage).unwrap();

        let sub = format!("FaddaCrossTest_{}_{}", std::process::id(), nanos);
        let mover = AppMover::new(StorageRoot {
            root: g_storage.clone(),
        });
        let out = mover
            .move_path_to_drive(&d_src, "CrossApp", "G", &sub)
            .expect("D: -> G: cross-volume move must succeed");
        let dst_dir = PathBuf::from(&out.destination_path);
        assert!(out.junction_created);
        assert!(verify_junction_target_identity(&d_src, &dst_dir).is_ok());
        assert_eq!(fs::read(d_src.join("cross.exe")).unwrap(), b"MZ-CROSS-VOL");

        let restored = mover
            .restore_moved_app(&out.app_id)
            .expect("D: <- G: restore must succeed");
        assert!(!restored.junction_created);
        assert!(!is_reparse_point_path(&d_src));
        assert!(!dst_dir.exists());
        assert_eq!(fs::read(d_src.join("cross.exe")).unwrap(), b"MZ-CROSS-VOL");

        let _ = remove_tree_no_reparse(&d_base);
        let _ = write_guard::remove_tree_guarded(&PathBuf::from(format!(r"G:\{sub}")));
        let _ = write_guard::remove_tree_guarded(&g_base);
    }

    #[cfg(windows)]
    #[test]
    fn post_move_verification_validates_shortcuts_and_uninstall_entries() {
        use std::io::Write;
        let base_guard = acquire_g_test_root("FaddaMoverLnk");
        let base = base_guard.path().to_path_buf();

        let app_guard = base_guard.create_subdir_exclusive("MyApp").unwrap();
        let desktop_guard = base_guard.create_subdir_exclusive("Desktop").unwrap();
        app_guard
            .create_file_exclusive("myapp.exe")
            .unwrap()
            .write_all(b"MZ-APP")
            .unwrap();
        app_guard
            .create_file_exclusive("uninstall.exe")
            .unwrap()
            .write_all(b"MZ-UNINST")
            .unwrap();

        let app_dir = app_guard.path().to_path_buf();
        let desktop_dir = desktop_guard.path().to_path_buf();

        let lnk_path = desktop_dir.join("MyApp.lnk");
        let lnk_payload = format!(
            "\x4C\x00\x00\x00LNKHEADER{}\\{}\x00",
            app_dir.to_string_lossy().replace('/', "\\"),
            "myapp.exe"
        );
        write_guard::write_atomic_replace(&lnk_path, lnk_payload.as_bytes()).unwrap();

        assert_eq!(
            verify_shortcuts_for_junction(&app_dir, std::slice::from_ref(&desktop_dir)).unwrap(),
            1
        );
        let good_uninstall = vec![
            app_dir.to_string_lossy().replace('/', "\\"),
            format!(
                "{}\\uninstall.exe",
                app_dir.to_string_lossy().replace('/', "\\")
            ),
        ];
        assert_eq!(
            verify_uninstall_entries_for_junction(&app_dir, &good_uninstall).unwrap(),
            2
        );

        let bad_uninstall = vec![format!(
            "{}\\missing_uninst.exe",
            app_dir.to_string_lossy().replace('/', "\\")
        )];
        assert!(verify_uninstall_entries_for_junction(&app_dir, &bad_uninstall).is_err());

        drop(desktop_guard);
        drop(app_guard);
        drop(base_guard);

        write_guard::remove_tree_guarded(&app_dir.join("myapp.exe")).unwrap();
        assert!(
            verify_shortcuts_for_junction(&app_dir, std::slice::from_ref(&desktop_dir)).is_err()
        );

        write_guard::remove_tree_guarded(&base).unwrap();
    }
}
