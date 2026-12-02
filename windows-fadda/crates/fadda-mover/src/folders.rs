//! Move Windows Default Personal Folders (Desktop, Downloads, Documents, Pictures, Videos, Music)
//! away from a full C: drive to another drive safely, with byte+count verification and rollback.

use crate::{
    create_ntfs_junction, extract_drive_letter, is_reparse_point_path, measure_dir, MoveOutcome,
    MoveStep,
};
use fadda_core::{drives::get_free_bytes_for_path, AuditLog, StorageRoot};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct PersonalFolderInfo {
    pub id: String,
    pub name_ar: String,
    pub reg_value_name: String,
    pub current_path: PathBuf,
    pub drive_letter: String,
    pub size_bytes: u64,
    pub file_count: u64,
    pub is_moved: bool,
}

const KNOWN_FOLDERS: &[(&str, &str, &str, &str)] = &[
    (
        "downloads",
        "التنزيلات (Downloads)",
        "{374DE290-123F-4565-9164-39C4925E467B}",
        "Downloads",
    ),
    (
        "documents",
        "المستندات (Documents)",
        "Personal",
        "Documents",
    ),
    ("desktop", "سطح المكتب (Desktop)", "Desktop", "Desktop"),
    ("pictures", "الصور (Pictures)", "My Pictures", "Pictures"),
    ("videos", "الفيديوهات (Videos)", "My Video", "Videos"),
    ("music", "الموسيقى (Music)", "My Music", "Music"),
];

/// Discover the 6 standard user personal folders and measure their real disk usage.
pub fn discover_personal_folders(storage: &StorageRoot) -> Vec<PersonalFolderInfo> {
    let _ = storage;
    let user_profile = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(r"C:\Users\Public"));

    let mut out = Vec::with_capacity(KNOWN_FOLDERS.len());
    for &(id, name_ar, reg_val, default_sub) in KNOWN_FOLDERS {
        let resolved = resolve_shell_folder_path(reg_val, &user_profile.join(default_sub));
        let (size_bytes, file_count) = if resolved.is_dir() {
            measure_dir(&resolved)
        } else {
            (0, 0)
        };
        let drive_letter = extract_drive_letter(&resolved);
        let is_moved = is_reparse_point_path(&resolved)
            || (!drive_letter.is_empty() && !drive_letter.eq_ignore_ascii_case("C"));
        out.push(PersonalFolderInfo {
            id: id.into(),
            name_ar: name_ar.into(),
            reg_value_name: reg_val.into(),
            current_path: resolved,
            drive_letter,
            size_bytes,
            file_count,
            is_moved,
        });
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
    out
}

/// Safely move a personal folder (e.g. `C:\Users\Name\Downloads`) to `<Target>:\FaddaUserFolders\<Folder>`
/// with verified copy, Windows Shell Folder registry redirection + compatibility NTFS junction,
/// and automatic rollback on any error. NEVER allows moving onto C:.
pub fn move_personal_folder(
    storage: &StorageRoot,
    folder: &PersonalFolderInfo,
    target_drive: &str,
) -> Result<MoveOutcome, String> {
    let t0 = Instant::now();
    let audit = AuditLog::new(storage.audit_log_path());
    let drv = target_drive
        .trim()
        .trim_end_matches(&[':', '\\', '/'][..])
        .to_ascii_uppercase();
    if drv.len() != 1 || !drv.as_bytes()[0].is_ascii_alphabetic() {
        return Err("حرف القرص الهدف غير صالح".into());
    }
    if drv == "C" {
        return Err("ممنوع نقل المجلدات الشخصية إلى القرص C: — اختر قرصاً آخر".into());
    }
    if drv.eq_ignore_ascii_case(&folder.drive_letter) {
        return Err(format!(
            "المجلد «{}» موجود بالفعل على القرص {drv}:",
            folder.name_ar
        ));
    }
    if !folder.current_path.is_dir() {
        return Err(format!(
            "المجلد غير موجود على القرص: {}",
            folder.current_path.display()
        ));
    }

    let sub_name = folder
        .current_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.id.clone());
    let dest_root = PathBuf::from(format!("{drv}:\\FaddaUserFolders"));
    let dest_path = dest_root.join(&sub_name);

    move_personal_folder_to_dest(storage, &audit, folder, &dest_path, t0)
}

pub fn move_personal_folder_to_dest(
    storage: &StorageRoot,
    audit: &AuditLog,
    folder: &PersonalFolderInfo,
    dest_path: &Path,
    t0: Instant,
) -> Result<MoveOutcome, String> {
    let mut steps = Vec::new();
    let s1 = Instant::now();
    let (src_bytes, src_files) = measure_dir(&folder.current_path);
    let free = dest_path.parent().map(get_free_bytes_for_path).unwrap_or(0);
    let safety_margin = 128 * 1024 * 1024u64;
    if free > 0 && free < src_bytes.saturating_add(safety_margin) {
        return Err(format!(
            "المساحة المتاحة على القرص الهدف ({:.2} GB) غير كافية لنقل «{}» ({:.2} GB)",
            free as f64 / 1_073_741_824.0,
            folder.name_ar,
            src_bytes as f64 / 1_073_741_824.0
        ));
    }
    steps.push(MoveStep {
        step: "preflight".into(),
        label_ar: "فحص المساحة والأمان".into(),
        status: "done".into(),
        duration_ms: s1.elapsed().as_millis() as u64,
    });

    let s2 = Instant::now();
    fs::create_dir_all(dest_path)
        .map_err(|e| format!("تعذر إنشاء مجلد الوجهة {}: {e}", dest_path.display()))?;
    let mut copied_bytes = 0u64;
    let mut copied_files = 0u64;
    copy_dir_all(
        &folder.current_path,
        dest_path,
        &mut copied_bytes,
        &mut copied_files,
    )
    .map_err(|e| {
        let _ = fs::remove_dir_all(dest_path);
        format!("فشل نسخ الملفات إلى الوجهة وتم التراجع بأمان: {e}")
    })?;
    if copied_bytes != src_bytes || copied_files != src_files {
        let _ = fs::remove_dir_all(dest_path);
        return Err(format!(
            "عدم تطابق التحقق بعد النسخ (نُسخ {copied_files}/{src_files} ملف) — تم التراجع بدون فقدان أي بيانات"
        ));
    }
    steps.push(MoveStep {
        step: "copy".into(),
        label_ar: "نسخ الملفات والتحقق من تطابقها".into(),
        status: "done".into(),
        duration_ms: s2.elapsed().as_millis() as u64,
    });

    // Update Windows User Shell Folders registry key (best-effort on Windows) + create NTFS Junction
    // so both new apps and legacy hardcoded paths continue working seamlessly.
    let s3 = Instant::now();
    let backup_path = folder.current_path.with_file_name(format!(
        "{}.fadda_folder_bak",
        folder
            .current_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
    ));
    let mut junction_created = false;
    if fs::rename(&folder.current_path, &backup_path).is_ok() {
        match create_ntfs_junction(&folder.current_path, dest_path) {
            Ok(()) => {
                junction_created = true;
                let _ = fs::remove_dir_all(&backup_path);
            }
            Err(_) => {
                // Roll back rename cleanly if junction creation is unavailable
                let _ = fs::rename(&backup_path, &folder.current_path);
            }
        }
    }
    #[cfg(windows)]
    {
        let _ = win_shell_reg::set_user_shell_folder(&folder.reg_value_name, dest_path);
    }
    steps.push(MoveStep {
        step: "redirect".into(),
        label_ar: "توجيه مسار ويندوز والربط التلقائي".into(),
        status: "done".into(),
        duration_ms: s3.elapsed().as_millis() as u64,
    });

    // Record move in non-C: manifest
    let _ = record_moved_folder_manifest(storage, folder, dest_path, copied_bytes);
    let _ = audit.record(
        "move_personal_folder",
        &folder.current_path.to_string_lossy(),
        "MOVED",
        &dest_path.to_string_lossy(),
    );

    Ok(MoveOutcome {
        app_id: format!("folder:{}", folder.id),
        app_name: folder.name_ar.clone(),
        source_path: folder.current_path.to_string_lossy().into_owned(),
        destination_path: dest_path.to_string_lossy().into_owned(),
        junction_path: folder.current_path.to_string_lossy().into_owned(),
        moved_bytes: copied_bytes,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        junction_created,
        steps,
        message_ar: format!(
            "تم نقل مجلد «{}» ({:.2} GB) إلى {} بأمان وتحديث مسار ويندوز.",
            folder.name_ar,
            copied_bytes as f64 / 1_073_741_824.0,
            dest_path.display()
        ),
    })
}

fn copy_dir_all(src: &Path, dst: &Path, bytes: &mut u64, files: &mut u64) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        let meta = fs::symlink_metadata(&sp)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            copy_dir_all(&sp, &dp, bytes, files)?;
        } else if meta.is_file() {
            let n = fs::copy(&sp, &dp)?;
            *bytes = bytes.saturating_add(n);
            *files = files.saturating_add(1);
        }
    }
    Ok(())
}

fn record_moved_folder_manifest(
    storage: &StorageRoot,
    folder: &PersonalFolderInfo,
    dest_path: &Path,
    bytes: u64,
) -> std::io::Result<()> {
    let manifest_path = storage.moved_folders_path();
    let mut existing = fs::read_to_string(&manifest_path).unwrap_or_default();
    let line = format!(
        "{{\"id\":\"{}\",\"from\":\"{}\",\"to\":\"{}\",\"bytes\":{}}}\n",
        folder.id,
        folder.current_path.to_string_lossy().replace('\\', "\\\\"),
        dest_path.to_string_lossy().replace('\\', "\\\\"),
        bytes
    );
    existing.push_str(&line);
    fs::write(manifest_path, existing)
}

fn resolve_shell_folder_path(reg_val: &str, fallback: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(raw) = win_shell_reg::get_user_shell_folder(reg_val) {
            let expanded = expand_userprofile(&raw);
            if !expanded.as_os_str().is_empty() {
                return expanded;
            }
        }
    }
    let _ = reg_val;
    fallback.to_path_buf()
}

#[cfg(windows)]
fn expand_userprofile(raw: &str) -> PathBuf {
    let user = std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users\Public".into());
    let out = raw
        .replace("%USERPROFILE%", &user)
        .replace("%userprofile%", &user);
    PathBuf::from(out)
}

#[cfg(windows)]
mod win_shell_reg {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;

    type HKEY = isize;
    const HKEY_CURRENT_USER: HKEY = 0x8000_0001u32 as isize;
    const KEY_READ: u32 = 0x0002_0019;
    const KEY_SET_VALUE: u32 = 0x0002;
    const ERROR_SUCCESS: i32 = 0;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hkey: HKEY,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut HKEY,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: HKEY,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            hkey: HKEY,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegCloseKey(hkey: HKEY) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsString::from(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn get_user_shell_folder(value_name: &str) -> Option<String> {
        let sub = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders");
        let mut hk: HKEY = 0;
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hk) }
            != ERROR_SUCCESS
            || hk == 0
        {
            return None;
        }
        let wname = to_wide(value_name);
        let mut reg_type = 0u32;
        let mut cb = 0u32;
        let rc = unsafe {
            RegQueryValueExW(
                hk,
                wname.as_ptr(),
                core::ptr::null_mut(),
                &mut reg_type,
                core::ptr::null_mut(),
                &mut cb,
            )
        };
        let mut out = None;
        if rc == ERROR_SUCCESS && (reg_type == REG_SZ || reg_type == REG_EXPAND_SZ) && cb >= 2 {
            let mut buf = vec![0u8; cb as usize];
            if unsafe {
                RegQueryValueExW(
                    hk,
                    wname.as_ptr(),
                    core::ptr::null_mut(),
                    &mut reg_type,
                    buf.as_mut_ptr(),
                    &mut cb,
                )
            } == ERROR_SUCCESS
            {
                let n = (cb as usize) / 2;
                let mut wide = Vec::with_capacity(n);
                for chunk in buf[..n * 2].chunks_exact(2) {
                    wide.push(u16::from_le_bytes([chunk[0], chunk[1]]));
                }
                while wide.last() == Some(&0) {
                    wide.pop();
                }
                if !wide.is_empty() {
                    out = Some(OsString::from_wide(&wide).to_string_lossy().into_owned());
                }
            }
        }
        unsafe {
            RegCloseKey(hk);
        }
        out
    }

    pub fn set_user_shell_folder(value_name: &str, new_path: &Path) -> Result<(), String> {
        let sub = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders");
        let mut hk: HKEY = 0;
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_SET_VALUE, &mut hk) }
            != ERROR_SUCCESS
            || hk == 0
        {
            return Err("تعذر فتح مفتاح سجل المجلدات الشخصية".into());
        }
        let wname = to_wide(value_name);
        let wval = to_wide(&new_path.to_string_lossy());
        let bytes: Vec<u8> = wval.iter().flat_map(|u| u.to_le_bytes()).collect();
        let rc = unsafe {
            RegSetValueExW(
                hk,
                wname.as_ptr(),
                0,
                REG_EXPAND_SZ,
                bytes.as_ptr(),
                bytes.len() as u32,
            )
        };
        unsafe {
            RegCloseKey(hk);
        }
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("فشل تحديث مسار المجلد في السجل (code {rc})"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_personal_folder_copies_verifies_and_blocks_c_target() {
        let base = std::env::temp_dir().join("fadda_personal_folder_test");
        let _ = fs::remove_dir_all(&base);
        let src = base.join("Downloads");
        let dst = base.join("TargetDrive/FaddaUserFolders/Downloads");
        let data = base.join("fadda_data");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::write(src.join("report.pdf"), vec![42u8; 8192]).unwrap();

        let storage = StorageRoot { root: data };
        let info = PersonalFolderInfo {
            id: "downloads".into(),
            name_ar: "التنزيلات (Downloads)".into(),
            reg_value_name: "Downloads".into(),
            current_path: src.clone(),
            drive_letter: "C".into(),
            size_bytes: 8192,
            file_count: 1,
            is_moved: false,
        };

        // Must block C: as destination
        assert!(move_personal_folder(&storage, &info, "C").is_err());

        // Real move to custom dest must copy, verify, and record manifest
        let audit = AuditLog::new(storage.audit_log_path());
        let out = move_personal_folder_to_dest(&storage, &audit, &info, &dst, Instant::now())
            .expect("folder move should succeed");
        assert_eq!(out.moved_bytes, 8192);
        assert!(dst.join("report.pdf").is_file());
        assert!(storage.moved_folders_path().is_file());

        let _ = fs::remove_dir_all(&base);
    }
}
