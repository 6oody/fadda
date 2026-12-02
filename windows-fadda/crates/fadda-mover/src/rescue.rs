//! Dead-PC / External Windows Drive Data Rescue (EaseUS PCTrans "Data Rescue" replacement).
//!
//! Scans an attached secondary or external drive (e.g. a drive pulled from a non-booting PC)
//! for offline Windows user profiles (`<drive>:\Users\<name>\Desktop|Documents|Downloads|...`)
//! and copies rescued files read-only into a verified non-`C:` destination folder.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct OfflineProfileEntry {
    pub id: String,
    pub drive_letter: String,
    pub username: String,
    pub folder_label_ar: String,
    pub source_path: PathBuf,
    pub size_bytes: u64,
    pub file_count: u64,
}

#[derive(Debug, Clone)]
pub struct RescueOutcome {
    pub copied_files: u64,
    pub copied_bytes: u64,
    pub dest_path: PathBuf,
    pub message_ar: String,
}

const SKIP_USERS: &[&str] = &[
    "public",
    "default",
    "default user",
    "all users",
    "defaultapppool",
    "wdagutilityaccount",
];

const PROFILE_SUBFOLDERS: &[(&str, &str)] = &[
    ("Desktop", "سطح المكتب"),
    ("Documents", "المستندات"),
    ("Downloads", "التنزيلات"),
    ("Pictures", "الصور"),
    ("Videos", "الفيديو"),
    ("Music", "الموسيقى"),
];

/// Scans `<drive_root>\Users\*` for non-empty offline Windows user data folders.
pub fn scan_offline_windows_drive(
    drive_letter: &str,
    drive_root: &Path,
) -> Vec<OfflineProfileEntry> {
    let users_dir = drive_root.join("Users");
    let Ok(rd) = fs::read_dir(&users_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for user_entry in rd.flatten() {
        let upath = user_entry.path();
        if !upath.is_dir() {
            continue;
        }
        let uname = user_entry.file_name().to_string_lossy().into_owned();
        let ul = uname.to_ascii_lowercase();
        if SKIP_USERS.iter().any(|s| *s == ul) {
            continue;
        }
        for &(sub, label_ar) in PROFILE_SUBFOLDERS {
            let folder = upath.join(sub);
            if !folder.is_dir() {
                continue;
            }
            let (sz, cnt) = measure_dir_bounded(&folder, 50_000);
            if cnt == 0 {
                continue;
            }
            out.push(OfflineProfileEntry {
                id: format!("{drive_letter}-{ul}-{}", sub.to_ascii_lowercase()),
                drive_letter: drive_letter.to_ascii_uppercase(),
                username: uname.clone(),
                folder_label_ar: format!("{uname} / {label_ar}"),
                source_path: folder,
                size_bytes: sz,
                file_count: cnt,
            });
        }
    }
    out.sort_by_key(|e| std::cmp::Reverse(e.size_bytes));
    out
}

/// Copies an offline profile folder strictly read-only into `dest_root` (must NOT be on `C:`
/// and must NOT be on the same drive as `entry.source_path`).
pub fn rescue_offline_entry(
    entry: &OfflineProfileEntry,
    dest_root: &Path,
) -> Result<RescueOutcome, String> {
    let dest_s = dest_root.to_string_lossy();
    if dest_s
        .chars()
        .next()
        .is_some_and(|c| c.eq_ignore_ascii_case(&'c'))
        && dest_s.as_bytes().get(1) == Some(&b':')
    {
        return Err("ممنوع حفظ الملفات المُنقَذة على القرص C: — اختر قرصاً آخر".into());
    }
    if dest_s
        .chars()
        .next()
        .is_some_and(|c| c.to_ascii_uppercase().to_string() == entry.drive_letter)
        && dest_s.as_bytes().get(1) == Some(&b':')
    {
        return Err("اختر قرص حفظ مختلفاً عن القرص الجاري الإنقاذ منه".into());
    }

    let folder_name = entry
        .source_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Data");
    let target = dest_root.join(&entry.username).join(folder_name);
    fs::create_dir_all(&target).map_err(|e| format!("تعذّر إنشاء مجلد الإنقاذ: {e}"))?;

    let mut copied_files = 0u64;
    let mut copied_bytes = 0u64;
    copy_dir_readonly(
        &entry.source_path,
        &target,
        &mut copied_files,
        &mut copied_bytes,
    )?;

    let mb = copied_bytes as f64 / (1024.0 * 1024.0);
    Ok(RescueOutcome {
        copied_files,
        copied_bytes,
        dest_path: target.clone(),
        message_ar: format!(
            "تم إنقاذ {} ({copied_files} ملف • {mb:.1} MB) إلى {}",
            entry.folder_label_ar,
            target.display()
        ),
    })
}

fn measure_dir_bounded(root: &Path, cap: usize) -> (u64, u64) {
    let mut stack = vec![root.to_path_buf()];
    let mut total = 0u64;
    let mut files = 0u64;
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            visited += 1;
            if visited > cap {
                return (total, files);
            }
            let p = e.path();
            if let Ok(m) = fs::symlink_metadata(&p) {
                if m.file_type().is_symlink() {
                    continue;
                }
                if m.is_file() {
                    total += m.len();
                    files += 1;
                } else if m.is_dir() {
                    stack.push(p);
                }
            }
        }
    }
    (total, files)
}

fn copy_dir_readonly(
    src: &Path,
    dst: &Path,
    copied_files: &mut u64,
    copied_bytes: &mut u64,
) -> Result<(), String> {
    let Ok(rd) = fs::read_dir(src) else {
        return Ok(());
    };
    for e in rd.flatten() {
        let sp = e.path();
        let Ok(m) = fs::symlink_metadata(&sp) else {
            continue;
        };
        if m.file_type().is_symlink() {
            continue;
        }
        let dp = dst.join(e.file_name());
        if m.is_dir() {
            fs::create_dir_all(&dp).map_err(|err| format!("تعذّر إنشاء مجلد: {err}"))?;
            copy_dir_readonly(&sp, &dp, copied_files, copied_bytes)?;
        } else if m.is_file() {
            if let Ok(n) = fs::copy(&sp, &dp) {
                *copied_files += 1;
                *copied_bytes += n;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn scans_offline_windows_profile_and_rescues_safely() {
        let tmp = std::env::temp_dir();
        let root = if tmp.to_string_lossy().to_ascii_uppercase().starts_with("C:") {
            std::env::current_dir()
                .unwrap_or(tmp)
                .join("target")
                .join("fadda_test_tmp")
        } else {
            tmp
        };
        let base = root.join(format!(
            "fadda_rescue_test_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let fake_drive = base.join("old_pc");
        let docs = fake_drive.join("Users/Ahmed/Documents");
        fs::create_dir_all(&docs).unwrap();
        fs::write(docs.join("thesis.docx"), b"important research data").unwrap();

        let found = scan_offline_windows_drive("E", &fake_drive);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].username, "Ahmed");
        assert_eq!(found[0].file_count, 1);

        let dest = base.join("rescued");
        let out = rescue_offline_entry(&found[0], &dest).unwrap();
        assert_eq!(out.copied_files, 1);
        assert_eq!(
            fs::read(dest.join("Ahmed/Documents/thesis.docx")).unwrap(),
            b"important research data"
        );

        assert!(rescue_offline_entry(&found[0], Path::new(r"C:\bad")).is_err());
        assert!(rescue_offline_entry(&found[0], Path::new(r"E:\same_drive")).is_err());

        let _ = fs::remove_dir_all(&base);
    }
}
