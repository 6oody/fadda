//! Dead-PC / External Windows Drive Data Rescue (EaseUS PCTrans "Data Rescue" replacement).
//!
//! Scans an attached secondary or external drive (e.g. a drive pulled from a non-booting PC)
//! for offline Windows user profiles (`<drive>:\Users\<name>\Desktop|Documents|Downloads|...`)
//! and copies ordinary file contents into a new folder on guarded `G:`.
//! The source is only read; this is not a full metadata-preserving migration.

use fadda_core::storage::write_guard;
use std::path::{Path, PathBuf};
use std::{fs, io};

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

impl RescueOutcome {
    /// Copy counts and scope warning, with no path embedded in the prose.
    pub fn summary_ar(&self) -> String {
        format_rescue_summary(self.copied_files)
    }
}

/// Fixed native Data Rescue root. This is a path, not an authorization to write.
pub const RESCUE_DESTINATION_ROOT: &str = r"G:\FaddaRescue";

/// Purely previews the intended native copy target; it neither checks
/// writability nor reserves a folder.
pub fn preview_rescue_destination(entry: &OfflineProfileEntry) -> Result<PathBuf, String> {
    rescue_target(entry, Path::new(RESCUE_DESTINATION_ROOT))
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

/// Copies ordinary files to a new folder on guarded `G:` without replacing any prior copy.
/// Only the destination is opened for writing; an interrupted copy may leave partial output.
pub fn rescue_offline_entry(
    entry: &OfflineProfileEntry,
    dest_root: &Path,
) -> Result<RescueOutcome, String> {
    let target = rescue_target(entry, dest_root)?;
    let g_serial = rescue_destination_serial(&entry.source_path)?;
    let target_guard = create_rescue_folder(&target)?;
    // Verify the actual handle returned by the write guard too, before copying payloads.
    if target_guard.file_id().map(|id| id.0).ok() != Some(g_serial) {
        return Err("ما قدرناش نأكد قرص الحفظ؛ لم يُنسخ أي محتوى".into());
    }

    let (copied_bytes, copied_files) =
        crate::copy_dir_into_guarded_dir(&entry.source_path, &target_guard)
            .map_err(incomplete_copy_error)?;
    if copied_files == 0 {
        return Err("ما اتنسخش أي ملف عادي؛ ممكن يكون مجلد الحفظ اتعمل".into());
    }
    Ok(RescueOutcome {
        copied_files,
        copied_bytes,
        dest_path: target.clone(),
        message_ar: format_rescue_receipt(copied_files, &target),
    })
}

/// A failed copy has no verified count; both complete and incomplete output may remain.
pub fn incomplete_copy_error(error: io::Error) -> String {
    format!("النسخ ما اكتملش؛ ممكن تلاقي ملفات كاملة أو ناقصة في مجلد الحفظ: {error}")
}

fn format_rescue_summary(copied_files: u64) -> String {
    // The writer reports copied items, not a complete manifest or omission count.
    format!("اتنسخ المحتوى الأساسي لـ {copied_files} ملف عادي. ممكن تكون فيه عناصر اتخطّت.")
}

fn format_rescue_receipt(copied_files: u64, destination: &Path) -> String {
    format!(
        "{} الحفظ: {}",
        format_rescue_summary(copied_files),
        destination.display()
    )
}

fn rescue_target(entry: &OfflineProfileEntry, dest: &Path) -> Result<PathBuf, String> {
    let dest_path = dest.to_str().unwrap_or_default().as_bytes();
    match dest_path {
        [b'C' | b'c', b':', ..] => return Err("ممنوع حفظ الملفات المُنقَذة على القرص C:".into()),
        [b'G' | b'g', b':', b'\\' | b'/', ..] => {}
        _ => return Err("حفظ ملفات الإنقاذ متاح على القرص المسموح G: فقط".into()),
    }
    if entry.drive_letter.eq_ignore_ascii_case("G") {
        return Err("اختر قرص حفظ مختلفاً عن القرص الجاري الإنقاذ منه".into());
    }

    let username = write_guard::validate_component(&entry.username)
        .map_err(|_| "اسم مجلد المستخدم غير مدعوم للحفظ")?;
    let folder = entry
        .source_path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| write_guard::validate_component(n).ok())
        .ok_or("اسم مجلد الملفات غير مدعوم للحفظ")?;
    Ok(dest.join(username).join(folder))
}

fn create_rescue_folder(target: &Path) -> Result<write_guard::GuardedDir, String> {
    write_guard::create_dir_exclusive(target).map_err(|err| {
        if err.kind() == io::ErrorKind::AlreadyExists {
            "مجلد النسخة موجود بالفعل؛ لم نستبدل أي ملفات فيه".into()
        } else {
            format!("تعذّر إنشاء مجلد إنقاذ جديد على G: {err}")
        }
    })
}

#[cfg(windows)]
fn rescue_destination_serial(source: &Path) -> Result<u32, String> {
    let source_serial = read_directory_volume_serial(source)
        .map_err(|_| "ما قدرناش نحدد قرص الملفات الأصلية؛ مفيش نسخ")?;
    let g_serial = read_directory_volume_serial(Path::new(r"G:\"))
        .map_err(|_| "ما قدرناش نحدد قرص الحفظ G:؛ مفيش نسخ")?;
    if source_serial == g_serial {
        return Err("اختار قرص حفظ مختلف عن القرص الأصلي؛ مفيش نسخ".into());
    }
    Ok(g_serial)
}

#[cfg(not(windows))]
fn rescue_destination_serial(_source: &Path) -> Result<u32, String> {
    Err("حفظ ملفات الإنقاذ متاح على ويندوز فقط".into())
}

#[cfg(windows)]
fn read_directory_volume_serial(path: &Path) -> io::Result<u32> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};

    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    let dir = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let metadata = dir.metadata()?;
    if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "ordinary directory required",
        ));
    }
    let (serial, _, _) = write_guard::handle_file_id(&dir)?;
    if serial == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing volume serial",
        ));
    }
    Ok(serial)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incomplete_copy_error_warns_about_both_outcomes_and_preserves_reason() {
        let reason = io::Error::new(io::ErrorKind::PermissionDenied, "تعذّرت القراءة");
        assert_eq!(
            incomplete_copy_error(reason),
            "النسخ ما اكتملش؛ ممكن تلاقي ملفات كاملة أو ناقصة في مجلد الحفظ: تعذّرت القراءة"
        );
    }

    fn entry(drive: &str) -> OfflineProfileEntry {
        OfflineProfileEntry {
            id: "sample".into(),
            drive_letter: drive.into(),
            username: "أحمد".into(),
            folder_label_ar: "أحمد / المستندات".into(),
            source_path: PathBuf::from("source").join("Documents"),
            size_bytes: 6,
            file_count: 1,
        }
    }

    #[test]
    fn rescue_receipt_reports_copied_files_not_complete_profile() {
        let path = Path::new(r"G:\FaddaRescue\أحمد\Documents");
        let receipt = format_rescue_receipt(1, path);
        assert!(receipt.contains("المحتوى الأساسي لـ 1 ملف عادي"));
        assert!(receipt.contains("ممكن تكون فيه عناصر اتخطّت"));
        assert!(receipt.contains(path.to_str().unwrap()));
    }

    #[test]
    fn entry_point_refuses_unapproved_destinations_and_same_drive() {
        // No source or destination fixture is required: these are refused before I/O.
        for denied in [r"C:\no-write", r"E:\no-write", r"G:no-write", "no-write"] {
            assert!(rescue_offline_entry(&entry("E"), Path::new(denied)).is_err());
        }
        assert!(rescue_offline_entry(&entry("g"), Path::new(r"G:\no-write"))
            .unwrap_err()
            .contains("مختلف"));
        let mut invalid = entry("E");
        invalid.username = "..".into();
        assert!(rescue_offline_entry(&invalid, Path::new(r"G:\no-write"))
            .unwrap_err()
            .contains("اسم"));
        assert_eq!(
            rescue_target(&entry("E"), Path::new(r"G:\FaddaRescue")).unwrap(),
            Path::new(r"G:\FaddaRescue").join("أحمد").join("Documents")
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn scanning_stays_read_only_and_rescue_does_not_fall_back_to_host_storage() {
        let base = std::env::temp_dir().join(format!(
            "fadda_rescue_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&base).unwrap();
        let docs = base.join("Users").join("أحمد").join("Documents");
        fs::create_dir_all(&docs).unwrap();
        fs::write(docs.join("sample.txt"), b"source").unwrap();
        let found = scan_offline_windows_drive("E", &base);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].file_count, 1);
        assert!(rescue_offline_entry(&found[0], &base.join("not-created")).is_err());
        assert!(rescue_offline_entry(&found[0], Path::new(r"G:\rescue")).is_err());
        assert!(!base.join("not-created").exists());
        assert_eq!(fs::read(docs.join("sample.txt")).unwrap(), b"source");
        fs::remove_dir_all(base).unwrap();
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires a verified disposable G: fixture"]
    fn guarded_fixture_copies_ordinary_bytes_and_refuses_to_reuse_a_profile() {
        use std::io::Write;
        let base = PathBuf::from(format!(
            r"G:\FaddaRescueTest_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let fixture = write_guard::create_dir_exclusive(&base).unwrap();
        let source = fixture.create_subdir_exclusive("source").unwrap();
        let nested = source.create_subdir_exclusive("المستندات").unwrap();
        nested
            .create_file_exclusive("sample.txt")
            .unwrap()
            .write_all(b"source")
            .unwrap();
        let target = base.join("copy");
        // Exercise the same guarded reserve/copy seams. This one-volume fixture
        // cannot exercise successful cross-volume rescue.
        let copy = create_rescue_folder(&target).unwrap();
        assert_eq!(
            crate::copy_dir_into_guarded_dir(source.path(), &copy).unwrap(),
            (6, 1)
        );
        drop(copy);
        let repeated = create_rescue_folder(&target).err().expect("existing copy");
        assert!(repeated.contains("موجود بالفعل"));
        assert_eq!(
            fs::read(target.join("المستندات").join("sample.txt")).unwrap(),
            b"source"
        );
        assert_eq!(
            fs::read(nested.path().join("sample.txt")).unwrap(),
            b"source"
        );
        // Public route refuses this fixture across different letters unless actual
        // source and destination volumes are distinct.
        let mut same_volume = entry("E");
        same_volume.source_path = source.path().to_path_buf();
        let blocked = base.join("must-not-create");
        assert!(rescue_offline_entry(&same_volume, &blocked)
            .unwrap_err()
            .contains("مختلف"));
        assert!(!blocked.exists());
        drop(nested);
        drop(source);
        drop(fixture);
        write_guard::remove_tree_guarded(&base).unwrap();
    }
}
