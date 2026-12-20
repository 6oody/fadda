//! Disk Drill Pro Extra Tools:
//! 1. S.M.A.R.T. & Physical Disk Health Monitor (pure Win32 IOCTL, zero WMI/PowerShell)
//! 2. Byte-to-Byte Read-Only Volume Image Backup (`.img` strictly to a different non-`C:` drive)
//! 3. Recovery Vault (bounded folder copy to the configured non-`C:` data directory)

use fadda_core::{sha256_hex, StorageRoot};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// What the existing Windows prediction probe actually reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskHealthStatus {
    Unavailable,
    NoWarning,
    Warning,
}

impl DiskHealthStatus {
    #[cfg(any(windows, test))]
    fn from_probe_result(
        ok: bool,
        bytes_returned: u32,
        expected_bytes: u32,
        predicts: bool,
    ) -> Self {
        if !ok || bytes_returned < expected_bytes {
            Self::Unavailable
        } else if predicts {
            Self::Warning
        } else {
            Self::NoWarning
        }
    }
}

#[derive(Debug, Clone)]
pub struct DiskHealthInfo {
    pub index: u32,
    pub device_path: String,
    pub model: String,
    pub size_bytes: u64,
    pub status: DiskHealthStatus,
}

#[derive(Debug, Clone)]
pub struct ByteBackupOutcome {
    pub output_path: PathBuf,
    pub bytes_imaged: u64,
    pub sha256: String,
    pub message_ar: String,
}

#[derive(Debug, Clone)]
pub struct VaultSnapshotSummary {
    pub copied_files: u64,
    pub copied_bytes: u64,
    pub same_length_unverified_entries: u64,
    pub vault_dir: PathBuf,
    pub message_ar: String,
}

/// Queries physical disks `\\.\PhysicalDrive0..7` for model, size, and S.M.A.R.T. failure prediction.
pub fn query_disks_health() -> Vec<DiskHealthInfo> {
    #[cfg(windows)]
    {
        query_disks_health_windows()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Creates a bounded read-only byte-to-byte backup `.img` of a source file/volume handle
/// into a non-`C:` destination file (different from `source_drive`).
pub fn create_byte_backup_from_reader<R: Read>(
    mut reader: R,
    source_drive: &str,
    dest_img_path: &Path,
    max_bytes: u64,
) -> Result<ByteBackupOutcome, String> {
    let dest_s = dest_img_path.to_string_lossy();
    let dest_drv = dest_s
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase().to_string())
        .unwrap_or_default();
    if dest_drv == "C" && dest_s.as_bytes().get(1) == Some(&b':') {
        return Err("ممنوع حفظ صورة القرص على القرص C: — اختر قرصاً آخر".into());
    }
    if !source_drive.is_empty()
        && dest_drv.eq_ignore_ascii_case(source_drive)
        && dest_s.as_bytes().get(1) == Some(&b':')
    {
        return Err("ممنوع حفظ صورة القرص على نفس القرص الجاري نسخه".into());
    }
    if let Some(parent) = dest_img_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("تعذّر إنشاء مجلد الحفظ: {e}"))?;
    }

    let mut out =
        File::create(dest_img_path).map_err(|e| format!("تعذّر إنشاء ملف الصورة الخام: {e}"))?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    let mut hash_sample = Vec::new();

    while total < max_bytes {
        let to_read = ((max_bytes - total) as usize).min(buf.len());
        let n = reader
            .read(&mut buf[..to_read])
            .map_err(|e| format!("خطأ قراءة قطاع القرص: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("خطأ كتابة ملف الصورة: {e}"))?;
        if hash_sample.len() < 1024 * 1024 {
            let take = (1024 * 1024 - hash_sample.len()).min(n);
            hash_sample.extend_from_slice(&buf[..take]);
        }
        total += n as u64;
    }
    out.flush().map_err(|e| format!("خطأ إنهاء الملف: {e}"))?;
    let digest = sha256_hex(&hash_sample);
    let source = match source_drive.as_bytes() {
        [letter] if letter.is_ascii_alphabetic() => {
            format!("وحدة {}:", char::from(letter.to_ascii_uppercase()))
        }
        _ => "المصدر".to_owned(),
    };
    let output = dest_img_path.display();
    let message_ar = if total == 0 {
        format!("ما اتكتبش أي بايت من {source} (0 بايت). ملف الصورة: {output}")
    } else {
        format!(
            "صورة خام جزئية من {source} ({total} بايت). اكتمال المصدر مش متحقق منه. الحفظ: {output}"
        )
    };
    Ok(ByteBackupOutcome {
        output_path: dest_img_path.to_path_buf(),
        bytes_imaged: total,
        sha256: digest,
        message_ar,
    })
}

/// Creates a read-only byte-to-byte image snapshot of a Windows volume (e.g. `\\.\E:`)
/// capped safely by `max_bytes` so the user's destination drive is never exhausted.
pub fn create_volume_byte_backup(
    source_drive: &str,
    dest_img_path: &Path,
    max_bytes: u64,
) -> Result<ByteBackupOutcome, String> {
    let drv = source_drive
        .trim()
        .trim_end_matches(&[':', '\\', '/'][..])
        .to_ascii_uppercase();
    #[cfg(windows)]
    {
        let raw_path = format!(r"\\.\{drv}:");
        let file = File::open(&raw_path).map_err(|e| {
            format!("تعذّر فتح القرص {drv}: للقراءة الخام (يتطلب تشغيل فضّي كمسؤول): {e}")
        })?;
        create_byte_backup_from_reader(file, &drv, dest_img_path, max_bytes)
    }
    #[cfg(not(windows))]
    {
        let _ = (drv, dest_img_path, max_bytes);
        Err("النسخ الخام لقطاع القرص متاح على نظام Windows فقط".into())
    }
}

/// Copies eligible files (up to `max_file_bytes` each) into `<StorageRoot>\recovery_vault`.
/// Preexisting entries skipped by length alone are not verified copies.
pub fn snapshot_folders_to_vault(
    storage: &StorageRoot,
    sources: &[(String, PathBuf)],
    max_file_bytes: u64,
) -> Result<VaultSnapshotSummary, String> {
    let vault_dir = storage.root.join("recovery_vault");
    fs::create_dir_all(&vault_dir).map_err(|e| format!("تعذّر إنشاء خزنة الحماية: {e}"))?;
    let mut counts = VaultMirrorCounts::default();

    for (tag, src) in sources {
        if !src.exists() {
            continue;
        }
        let dst = vault_dir.join(tag);
        let _ = fs::create_dir_all(&dst);
        mirror_bounded(src, &dst, max_file_bytes, &mut counts, 0);
    }

    let mut message_ar = if counts.copied_files == 0 {
        "ما اتنسخش أي ملف للخزنة.".to_string()
    } else {
        format!("اتنسخ {} ملف للخزنة.", counts.copied_files)
    };
    if counts.same_length_unverified_entries > 0 {
        message_ar.push_str(&format!(
            " اتخطّينا {} عنصر موجود بنفس الحجم من غير مقارنة المحتوى.",
            counts.same_length_unverified_entries
        ));
    }
    Ok(VaultSnapshotSummary {
        copied_files: counts.copied_files,
        copied_bytes: counts.copied_bytes,
        same_length_unverified_entries: counts.same_length_unverified_entries,
        vault_dir,
        message_ar,
    })
}

#[derive(Default)]
struct VaultMirrorCounts {
    copied_files: u64,
    copied_bytes: u64,
    same_length_unverified_entries: u64,
}

fn mirror_bounded(
    src: &Path,
    dst: &Path,
    max_file_bytes: u64,
    counts: &mut VaultMirrorCounts,
    depth: usize,
) {
    if depth > 6 || counts.copied_files + counts.same_length_unverified_entries >= 2_500 {
        return;
    }
    let Ok(rd) = fs::read_dir(src) else {
        return;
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
            let _ = fs::create_dir_all(&dp);
            mirror_bounded(&sp, &dp, max_file_bytes, counts, depth + 1);
        } else if m.is_file() && m.len() <= max_file_bytes {
            let same_length = fs::metadata(&dp)
                .map(|dm| dm.len() == m.len())
                .unwrap_or(false);
            if same_length {
                counts.same_length_unverified_entries += 1;
            } else if let Ok(copied_bytes) = fs::copy(&sp, &dp) {
                counts.copied_files += 1;
                counts.copied_bytes += copied_bytes;
            }
        }
    }
}

#[cfg(windows)]
fn query_disks_health_windows() -> Vec<DiskHealthInfo> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    type Handle = isize;
    const INVALID_HANDLE_VALUE: Handle = -1;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
    const IOCTL_DISK_GET_LENGTH_INFO: u32 = 0x0007_405C;
    const IOCTL_STORAGE_PREDICT_FAILURE: u32 = 0x002D_1100;

    #[repr(C)]
    struct StoragePropertyQuery {
        property_id: u32,
        query_type: u32,
        additional: [u8; 4],
    }

    #[repr(C)]
    struct StoragePredictFailure {
        predict_failure: u32,
        vendor_specific: [u8; 512],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            sec: *mut core::ffi::c_void,
            disp: u32,
            flags: u32,
            tpl: Handle,
        ) -> Handle;
        fn DeviceIoControl(
            dev: Handle,
            code: u32,
            in_buf: *const core::ffi::c_void,
            in_len: u32,
            out_buf: *mut core::ffi::c_void,
            out_len: u32,
            returned: *mut u32,
            overlapped: *mut core::ffi::c_void,
        ) -> i32;
        fn CloseHandle(h: Handle) -> i32;
    }

    let mut out = Vec::new();
    for idx in 0..8u32 {
        let dev = format!(r"\\.\PhysicalDrive{idx}");
        let w: Vec<u16> = OsStr::new(&dev).encode_wide().chain(Some(0)).collect();
        // Access 0 allows querying storage property even without full write rights;
        // try GENERIC_READ first for SMART predict failure, fall back to 0.
        let mut h = unsafe {
            CreateFileW(
                w.as_ptr(),
                0x8000_0000,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null_mut(),
                OPEN_EXISTING,
                0,
                0,
            )
        };
        if h == INVALID_HANDLE_VALUE {
            h = unsafe {
                CreateFileW(
                    w.as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null_mut(),
                    OPEN_EXISTING,
                    0,
                    0,
                )
            };
        }
        if h == INVALID_HANDLE_VALUE {
            continue;
        }

        // 1. Model name from STORAGE_DEVICE_DESCRIPTOR
        let query = StoragePropertyQuery {
            property_id: 0,
            query_type: 0,
            additional: [0; 4],
        };
        let mut desc = vec![0u8; 1024];
        let mut ret = 0u32;
        let mut model = format!("PhysicalDrive{idx}");
        if unsafe {
            DeviceIoControl(
                h,
                IOCTL_STORAGE_QUERY_PROPERTY,
                (&query as *const StoragePropertyQuery).cast::<core::ffi::c_void>(),
                std::mem::size_of::<StoragePropertyQuery>() as u32,
                desc.as_mut_ptr().cast::<core::ffi::c_void>(),
                desc.len() as u32,
                &mut ret,
                std::ptr::null_mut(),
            )
        } != 0
            && ret >= 36
        {
            let prod_off = u32::from_le_bytes([desc[16], desc[17], desc[18], desc[19]]) as usize;
            if prod_off > 0 && prod_off < ret as usize {
                let end = desc[prod_off..ret as usize]
                    .iter()
                    .position(|&b| b == 0)
                    .map(|p| prod_off + p)
                    .unwrap_or(ret as usize);
                let s = String::from_utf8_lossy(&desc[prod_off..end])
                    .trim()
                    .to_string();
                if !s.is_empty() {
                    model = s;
                }
            }
        }

        // 2. Disk length
        let mut len_bytes = [0u8; 8];
        let mut ret_len = 0u32;
        let size_bytes = if unsafe {
            DeviceIoControl(
                h,
                IOCTL_DISK_GET_LENGTH_INFO,
                std::ptr::null(),
                0,
                len_bytes.as_mut_ptr().cast::<core::ffi::c_void>(),
                8,
                &mut ret_len,
                std::ptr::null_mut(),
            )
        } != 0
        {
            u64::from_le_bytes(len_bytes)
        } else {
            0
        };

        // 3. S.M.A.R.T. Predict Failure
        let mut smart = StoragePredictFailure {
            predict_failure: 0,
            vendor_specific: [0u8; 512],
        };
        let mut ret_smart = 0u32;
        let smart_ok = unsafe {
            DeviceIoControl(
                h,
                IOCTL_STORAGE_PREDICT_FAILURE,
                std::ptr::null(),
                0,
                (&mut smart as *mut StoragePredictFailure).cast::<core::ffi::c_void>(),
                std::mem::size_of::<StoragePredictFailure>() as u32,
                &mut ret_smart,
                std::ptr::null_mut(),
            )
        } != 0;

        unsafe { CloseHandle(h) };

        let status = DiskHealthStatus::from_probe_result(
            smart_ok,
            ret_smart,
            std::mem::size_of::<StoragePredictFailure>() as u32,
            smart.predict_failure != 0,
        );

        out.push(DiskHealthInfo {
            index: idx,
            device_path: dev,
            model,
            size_bytes,
            status,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn smart_prediction_treats_missing_or_short_reply_as_unavailable() {
        use DiskHealthStatus::*;
        assert_eq!(
            DiskHealthStatus::from_probe_result(false, 8, 8, false),
            Unavailable
        );
        assert_eq!(
            DiskHealthStatus::from_probe_result(true, 7, 8, true),
            Unavailable
        );
        assert_eq!(
            DiskHealthStatus::from_probe_result(true, 8, 8, false),
            NoWarning
        );
        assert_eq!(
            DiskHealthStatus::from_probe_result(true, 8, 8, true),
            Warning
        );
    }

    #[test]
    fn byte_backup_and_vault_work_and_block_c_or_same_drive() {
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
            "fadda_ddtools_test_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&base).unwrap();
        let img = base.join("disk.img");
        let payload = vec![0xABu8; 4097];
        let out = create_byte_backup_from_reader(&payload[..], "E", &img, 4096).unwrap();
        assert_eq!(out.bytes_imaged, 4096);
        assert_eq!(out.output_path, img);
        assert_eq!(fs::read(&img).unwrap(), payload[..4096]);
        assert_eq!(
            out.message_ar,
            format!(
                "صورة خام جزئية من وحدة E: (4096 بايت). اكتمال المصدر مش متحقق منه. الحفظ: {}",
                img.display()
            )
        );

        let short_img = base.join("short.img");
        let short = create_byte_backup_from_reader(&payload[..17], "E", &short_img, 4096).unwrap();
        assert_eq!(short.bytes_imaged, 17);
        assert_eq!(short.output_path, short_img);
        assert_eq!(fs::read(&short_img).unwrap(), payload[..17]);
        assert!(short
            .message_ar
            .contains("(17 بايت). اكتمال المصدر مش متحقق منه."));

        let empty_img = base.join("empty.img");
        let empty = create_byte_backup_from_reader(&[][..], "E", &empty_img, 4096).unwrap();
        assert_eq!(empty.bytes_imaged, 0);
        assert_eq!(empty.output_path, empty_img);
        assert_eq!(fs::metadata(&empty_img).unwrap().len(), 0);
        assert_eq!(
            empty.message_ar,
            format!(
                "ما اتكتبش أي بايت من وحدة E: (0 بايت). ملف الصورة: {}",
                empty_img.display()
            )
        );

        // Must block C: and same-drive
        assert!(
            create_byte_backup_from_reader(&payload[..], "E", Path::new(r"C:\bad.img"), 4096)
                .is_err()
        );
        assert!(
            create_byte_backup_from_reader(&payload[..], "E", Path::new(r"E:\same.img"), 4096)
                .is_err()
        );

        // Recovery Vault mirror test
        let src = base.join("docs");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("contract.pdf"), b"%PDF-1.7 important").unwrap();
        let storage = StorageRoot {
            root: base.join("storage"),
        };
        let vs =
            snapshot_folders_to_vault(&storage, &[("Documents".into(), src)], 10 * 1024 * 1024)
                .unwrap();
        assert_eq!(vs.copied_files, 1);
        assert!(storage
            .root
            .join("recovery_vault/Documents/contract.pdf")
            .exists());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn vault_counts_copies_separately_from_unverified_same_length_entries() {
        let tmp = std::env::temp_dir();
        let root = if tmp.to_string_lossy().to_ascii_uppercase().starts_with("C:") {
            let parent = std::env::current_dir()
                .unwrap()
                .join("target")
                .join("fadda_test_tmp");
            fs::create_dir_all(&parent).unwrap();
            parent
        } else {
            tmp
        };
        let base = root.join(format!(
            "fadda_vault_counts_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&base).unwrap();
        let src = base.join("source");
        let storage = StorageRoot {
            root: base.join("storage"),
        };
        let dst = storage.root.join("recovery_vault/Documents");
        fs::create_dir(&src).unwrap();
        fs::create_dir_all(&dst).unwrap();

        fs::write(src.join("new.txt"), b"new file").unwrap();
        fs::write(src.join("same-length.txt"), b"new").unwrap();
        fs::write(dst.join("same-length.txt"), b"old").unwrap();
        fs::write(src.join("different-length.txt"), b"replacement").unwrap();
        fs::write(dst.join("different-length.txt"), b"old").unwrap();

        let sources = [("Documents".into(), src.clone())];
        let first = snapshot_folders_to_vault(&storage, &sources, 1024).unwrap();
        assert_eq!(first.copied_files, 2);
        assert_eq!(first.copied_bytes, 19);
        assert_eq!(first.same_length_unverified_entries, 1);
        assert!(first.message_ar.contains("اتنسخ 2 ملف"));
        assert!(first.message_ar.contains("1 عنصر موجود بنفس الحجم"));
        assert!(first.message_ar.contains("من غير مقارنة المحتوى"));
        assert_eq!(fs::read(dst.join("new.txt")).unwrap(), b"new file");
        assert_eq!(fs::read(dst.join("same-length.txt")).unwrap(), b"old");
        assert_eq!(
            fs::read(dst.join("different-length.txt")).unwrap(),
            b"replacement"
        );

        let second = snapshot_folders_to_vault(&storage, &sources, 1024).unwrap();
        assert_eq!(second.copied_files, 0);
        assert_eq!(second.copied_bytes, 0);
        assert_eq!(second.same_length_unverified_entries, 3);
        assert!(second.message_ar.contains("ما اتنسخش أي ملف"));
        assert_eq!(fs::read(dst.join("same-length.txt")).unwrap(), b"old");
        assert_eq!(fs::read(src.join("same-length.txt")).unwrap(), b"new");

        fs::remove_dir_all(&base).unwrap();
    }
}
