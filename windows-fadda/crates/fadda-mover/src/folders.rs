//! Move Windows Default Personal Folders (Desktop, Downloads, Documents, Pictures, Videos, Music)
//! away from a full C: drive to another drive safely, with byte+count verification and rollback.

use crate::{
    copy_dir_into_guarded_dir, create_ntfs_junction, extract_drive_letter, is_reparse_point_path,
    measure_dir, move_no_replace, remove_ntfs_junction_verified, remove_tree_no_reparse,
    sibling_with_suffix, verify_junction_target_identity, MoveOutcome, MoveStep,
};
use fadda_core::{drives::get_free_bytes_for_path, storage::write_guard, AuditLog, StorageRoot};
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

/// Safely move a personal folder (e.g. `C:\Users\Name\Downloads`) to `G:\FaddaUserFolders\<Folder>`
/// with verified copy, verified NTFS junction, and automatic rollback on any error. G: only.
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
    if drv != "G" {
        return Err("ممنوع نقل المجلدات الشخصية لغير القرص G: — اختر القرص G:".into());
    }
    if drv.eq_ignore_ascii_case(&folder.drive_letter) {
        return Err(format!(
            "المجلد «{}» موجود بالفعل على القرص G:",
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
        .and_then(|s| s.to_str())
        .ok_or_else(|| "اسم المجلد الشخصي غير صالح".to_string())?;
    write_guard::validate_component(sub_name)
        .map_err(|_| "اسم المجلد الشخصي غير صالح".to_string())?;
    let dest_path = PathBuf::from(r"G:\FaddaUserFolders").join(sub_name);

    move_personal_folder_to_dest(storage, &audit, folder, &dest_path, t0, true)
}

fn move_personal_folder_to_dest(
    storage: &StorageRoot,
    audit: &AuditLog,
    folder: &PersonalFolderInfo,
    dest_path: &Path,
    t0: Instant,
    update_shell_registry: bool,
) -> Result<MoveOutcome, String> {
    let mut steps = Vec::new();
    let s1 = Instant::now();
    if is_reparse_point_path(&folder.current_path) {
        return Err("المجلد منقول بالفعل عبر NTFS Junction".into());
    }
    let backup_path = sibling_with_suffix(&folder.current_path, ".fadda_folder_bak")
        .map_err(|e| format!("تعذر تحديد مسار النسخة المؤقتة: {e}"))?;
    if fs::symlink_metadata(&backup_path).is_ok() {
        return Err(format!(
            "مسار النسخة الاحتياطية المؤقت موجود بالفعل: {}",
            backup_path.display()
        ));
    }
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
    let copy_res = {
        let dst_guard = write_guard::create_dir_exclusive(dest_path).map_err(|e| {
            format!(
                "تعذر حجز مجلد الوجهة على القرص G: ({}): {e}",
                dest_path.display()
            )
        })?;
        copy_dir_into_guarded_dir(&folder.current_path, &dst_guard)
    };
    let (copied_bytes, copied_files) = match copy_res {
        Ok(counts) => counts,
        Err(e) => {
            let _ = write_guard::remove_tree_guarded(dest_path);
            return Err(format!("فشل نسخ الملفات إلى الوجهة وتم التراجع بأمان: {e}"));
        }
    };
    if copied_bytes != src_bytes || copied_files != src_files {
        let _ = write_guard::remove_tree_guarded(dest_path);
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

    let s3 = Instant::now();
    if let Err(e) = move_no_replace(&folder.current_path, &backup_path) {
        let _ = write_guard::remove_tree_guarded(dest_path);
        return Err(format!(
            "تعذر قفل المجلد الأصلي للنقل (أغلق البرامج المفتوحة ثم أعد المحاولة): {e}"
        ));
    }

    if let Err(e) = create_ntfs_junction(&folder.current_path, dest_path) {
        return match move_no_replace(&backup_path, &folder.current_path) {
            Ok(()) => {
                let _ = write_guard::remove_tree_guarded(dest_path);
                Err(format!("فشل إنشاء NTFS Junction (تم استرجاع الأصل فوراً): {e}"))
            }
            Err(rb_err) => Err(format!(
                "فشل إنشاء NTFS Junction ({e}) وتعذر استرجاع الأصل ({rb_err}) — النسخة السليمة محفوظة في {}",
                dest_path.display()
            )),
        };
    }

    if let Err(reason) = verify_junction_target_identity(&folder.current_path, dest_path) {
        if remove_ntfs_junction_verified(&folder.current_path, Some(dest_path)).is_ok()
            && move_no_replace(&backup_path, &folder.current_path).is_ok()
        {
            let _ = write_guard::remove_tree_guarded(dest_path);
        }
        return Err(format!("فشل التحقق من هوية الرابط ({reason})"));
    }

    if let Err(e) = record_moved_folder_manifest(storage, folder, dest_path, copied_bytes) {
        if remove_ntfs_junction_verified(&folder.current_path, Some(dest_path)).is_ok()
            && move_no_replace(&backup_path, &folder.current_path).is_ok()
        {
            let _ = write_guard::remove_tree_guarded(dest_path);
        }
        return Err(format!("تعذر حفظ سجل المجلدات المنقولة على G:: {e}"));
    }

    let _ = remove_tree_no_reparse(&backup_path);

    #[cfg(windows)]
    if update_shell_registry {
        let _ = win_shell_reg::set_user_shell_folder(&folder.reg_value_name, dest_path);
    }
    #[cfg(not(windows))]
    let _ = update_shell_registry;

    steps.push(MoveStep {
        step: "redirect".into(),
        label_ar: "توجيه مسار ويندوز والربط التلقائي".into(),
        status: "done".into(),
        duration_ms: s3.elapsed().as_millis() as u64,
    });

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
        junction_created: true,
        steps,
        message_ar: format!(
            "تم نقل مجلد «{}» ({:.2} GB) إلى {} بأمان وتحديث مسار ويندوز.",
            folder.name_ar,
            copied_bytes as f64 / 1_073_741_824.0,
            dest_path.display()
        ),
    })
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
    write_guard::write_atomic_replace(&manifest_path, existing.as_bytes())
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

    type Hkey = isize;
    const HKEY_CURRENT_USER: Hkey = 0x8000_0001u32 as isize;
    const KEY_READ: u32 = 0x0002_0019;
    const KEY_SET_VALUE: u32 = 0x0002;
    const ERROR_SUCCESS: i32 = 0;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hkey: Hkey,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut Hkey,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: Hkey,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            hkey: Hkey,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegCloseKey(hkey: Hkey) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsString::from(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn get_user_shell_folder(value_name: &str) -> Option<String> {
        let sub = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders");
        let mut hk: Hkey = 0;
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
                for i in 0..n {
                    wide.push(u16::from_le_bytes([buf[i * 2], buf[i * 2 + 1]]));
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
        let mut hk: Hkey = 0;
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
    fn move_personal_folder_blocks_c_and_non_g_targets() {
        let info = PersonalFolderInfo {
            id: "downloads".into(),
            name_ar: "التنزيلات (Downloads)".into(),
            reg_value_name: "Downloads".into(),
            current_path: PathBuf::from(r"C:\Users\Alice\Downloads"),
            drive_letter: "C".into(),
            size_bytes: 8192,
            file_count: 1,
            is_moved: false,
        };
        let storage = StorageRoot {
            root: PathBuf::from(r"G:\FaddaFolderUnit"),
        };
        assert!(move_personal_folder(&storage, &info, "C").is_err());
        assert!(move_personal_folder(&storage, &info, "D").is_err());
        assert!(move_personal_folder(&storage, &info, "E").is_err());

        let on_g = PersonalFolderInfo {
            drive_letter: "G".into(),
            current_path: PathBuf::from(r"G:\Users\Alice\Downloads"),
            ..info
        };
        assert!(move_personal_folder(&storage, &on_g, "G").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn move_personal_folder_to_verified_g_fixture() {
        use std::io::Write;
        use std::time::{SystemTime, UNIX_EPOCH};

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base_path = PathBuf::from(format!(
            r"G:\FaddaFolderTest_{}_{}",
            std::process::id(),
            nanos
        ));
        let base_guard = write_guard::create_dir_exclusive(&base_path)
            .expect("exclusive G: fixture dir must succeed");
        let src_guard = base_guard.create_subdir_exclusive("Downloads").unwrap();
        src_guard
            .create_file_exclusive("report.pdf")
            .unwrap()
            .write_all(&vec![42u8; 8192])
            .unwrap();
        let data_guard = base_guard.create_subdir_exclusive("fadda_data").unwrap();

        let src = src_guard.path().to_path_buf();
        let dst = base_path
            .join("TargetG")
            .join("FaddaUserFolders")
            .join("Downloads");
        let data = data_guard.path().to_path_buf();

        drop(data_guard);
        drop(src_guard);
        drop(base_guard);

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

        let audit = AuditLog::new(storage.audit_log_path());
        let out =
            move_personal_folder_to_dest(&storage, &audit, &info, &dst, Instant::now(), false)
                .expect("folder move on verified G: fixture should succeed");
        assert_eq!(out.moved_bytes, 8192);
        assert!(verify_junction_target_identity(&src, &dst).is_ok());
        assert_eq!(fs::read(src.join("report.pdf")).unwrap(), vec![42u8; 8192]);
        assert!(dst.join("report.pdf").is_file());
        assert!(storage.moved_folders_path().is_file());

        remove_ntfs_junction_verified(&src, Some(&dst)).unwrap();
        write_guard::remove_tree_guarded(&base_path).unwrap();
    }
}
