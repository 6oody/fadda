//! Backup & Restore Image Transfer (EaseUS PCTrans "Backup & Restore" replacement).
//!
//! Unencrypted `.faddabak` v1 archive format. The stored checksums are
//! compared against archive payloads before restore writes, not used to
//! authenticate the backup or verify the saved destination.
//!
//!   magic: [u8; 8] = b"FADDBAK1"
//!   version: u32 = 1
//!   created_unix: u64
//!   label_len: u32, label_utf8
//!   entry_count: u64
//!   repeated entry_count times:
//!     rel_path_len: u32, rel_path_utf8 (forward-slash normalized)
//!     file_len: u64
//!     sha256_hex: [u8; 64]
//!     raw_bytes: [u8; file_len]
//!
//! Archive I/O uses 64 KiB buffers, but Create and Restore currently hold each
//! member payload in memory in full. Both operations refuse `C:` destinations.

use fadda_core::{sha256_hex, StorageRoot};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const BACKUP_MAGIC: &[u8; 8] = b"FADDBAK1";
const BACKUP_VERSION: u32 = 1;

#[derive(Debug, Clone)]
pub struct BackupArchiveSummary {
    pub archive_path: PathBuf,
    pub label: String,
    pub created_unix: u64,
    pub entry_count: u64,
    pub archive_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct BackupOutcome {
    pub archive_path: PathBuf,
    pub files_processed: u64,
    pub total_bytes: u64,
    pub message_ar: String,
}

/// Restore result detail, independent of the language or wording of the message.
#[derive(Debug)]
pub enum ArchiveRestoreError {
    DestinationOccupied(String),
    Other(String),
}

impl ArchiveRestoreError {
    pub fn into_message_ar(self) -> String {
        match self {
            Self::DestinationOccupied(message) | Self::Other(message) => message,
        }
    }
}

impl From<String> for ArchiveRestoreError {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

impl From<&str> for ArchiveRestoreError {
    fn from(message: &str) -> Self {
        Self::Other(message.into())
    }
}

/// Earlier destination write calls that completed in this attempt only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveRestoreWritePrefix {
    pub files_written: u64,
    pub logical_bytes: u64,
}

/// Which current member step stopped, not proof of a durable destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveRestoreStopPhase {
    ChecksumMismatchBeforeLeaf,
    WriteFailedAfterLeafOpened,
}

/// Counted prior writes minted only inside this restore implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveRestoreStopEvidence {
    phase: ArchiveRestoreStopPhase,
    completed: ArchiveRestoreWritePrefix,
}

impl ArchiveRestoreStopEvidence {
    pub fn phase(self) -> ArchiveRestoreStopPhase {
        self.phase
    }
    pub fn completed_prefix(self) -> ArchiveRestoreWritePrefix {
        self.completed
    }
}

/// Additive detail for a native restore receipt. A legacy error has no counted evidence.
#[derive(Debug)]
pub struct ArchiveRestoreWriteFailure {
    error: ArchiveRestoreError,
    written_before_stop: Option<ArchiveRestoreWritePrefix>,
    stop_evidence: Option<ArchiveRestoreStopEvidence>,
}

impl ArchiveRestoreWriteFailure {
    fn other_with_stop_evidence(
        message: String,
        phase: ArchiveRestoreStopPhase,
        completed: ArchiveRestoreWritePrefix,
    ) -> Self {
        Self {
            error: ArchiveRestoreError::Other(message),
            written_before_stop: None,
            stop_evidence: Some(ArchiveRestoreStopEvidence { phase, completed }),
        }
    }

    pub fn into_native_parts(
        self,
    ) -> (
        ArchiveRestoreError,
        Option<ArchiveRestoreWritePrefix>,
        Option<ArchiveRestoreStopEvidence>,
    ) {
        (self.error, self.written_before_stop, self.stop_evidence)
    }

    pub fn into_parts(self) -> (ArchiveRestoreError, Option<ArchiveRestoreWritePrefix>) {
        (self.error, self.written_before_stop)
    }

    pub fn into_error(self) -> ArchiveRestoreError {
        self.error
    }
}

impl From<ArchiveRestoreError> for ArchiveRestoreWriteFailure {
    fn from(error: ArchiveRestoreError) -> Self {
        Self {
            error,
            written_before_stop: None,
            stop_evidence: None,
        }
    }
}

impl From<String> for ArchiveRestoreWriteFailure {
    fn from(message: String) -> Self {
        ArchiveRestoreError::Other(message).into()
    }
}

impl From<&str> for ArchiveRestoreWriteFailure {
    fn from(message: &str) -> Self {
        ArchiveRestoreError::Other(message.into()).into()
    }
}

fn is_c_drive_path(p: &Path) -> bool {
    let s = p.to_string_lossy();
    s.chars()
        .next()
        .is_some_and(|c| c.eq_ignore_ascii_case(&'c'))
        && s.as_bytes().get(1) == Some(&b':')
}

/// Default non-`C:` backup directory (`<StorageRoot>\backups`).
pub fn backups_dir(storage: &StorageRoot) -> PathBuf {
    storage.root.join("backups")
}

/// Lists existing `.faddabak` archives in `<StorageRoot>\backups` by reading their lightweight headers.
pub fn list_backups(storage: &StorageRoot) -> Vec<BackupArchiveSummary> {
    let dir = backups_dir(storage);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("faddabak"))
        {
            if let Ok(sum) = inspect_backup_archive(&p) {
                out.push(sum);
            }
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.created_unix));
    out
}

/// Reads only the header of a `.faddabak` file without scanning payload bytes.
pub fn inspect_backup_archive(archive_path: &Path) -> Result<BackupArchiveSummary, String> {
    let meta = fs::metadata(archive_path).map_err(|e| format!("تعذّر قراءة ملف النسخة: {e}"))?;
    let mut f = File::open(archive_path).map_err(|e| format!("تعذّر فتح ملف النسخة: {e}"))?;
    let mut magic = [0u8; 8];
    f.read_exact(&mut magic)
        .map_err(|_| "ملف النسخة الاحتياطية غير مكتمل".to_string())?;
    if &magic != BACKUP_MAGIC {
        return Err("هذا الملف ليس نسخة احتياطية صالحة من فضّي (.faddabak)".into());
    }
    let ver = read_u32(&mut f)?;
    if ver != BACKUP_VERSION {
        return Err(format!("إصدار نسخة غير مدعوم: {ver}"));
    }
    let created_unix = read_u64(&mut f)?;
    let label_len = read_u32(&mut f)? as usize;
    if label_len > 4096 {
        return Err("ترويسة ملف النسخة تالفة".into());
    }
    let mut label_buf = vec![0u8; label_len];
    f.read_exact(&mut label_buf)
        .map_err(|_| "تعذّر قراءة اسم النسخة".to_string())?;
    let label = String::from_utf8_lossy(&label_buf).into_owned();
    let entry_count = read_u64(&mut f)?;
    Ok(BackupArchiveSummary {
        archive_path: archive_path.to_path_buf(),
        label,
        created_unix,
        entry_count,
        archive_bytes: meta.len(),
    })
}

#[derive(Debug, PartialEq, Eq)]
struct ObservedSourceLengthMismatch {
    listed_bytes: u64,
    captured_bytes: u64,
}

impl ObservedSourceLengthMismatch {
    fn into_message_ar(self) -> String {
        let Self {
            listed_bytes,
            captured_bytes,
        } = self;
        format!(
            "حجم ملف وقت الحصر ({listed_bytes} بايت) مختلف عن حجم اللي اتقرا ({captured_bytes} بايت). حفظ النسخة الجديدة ما اكتملش."
        )
    }
}

fn validate_archive_capture_length(
    listed_bytes: u64,
    captured_bytes: u64,
) -> Result<u64, ObservedSourceLengthMismatch> {
    if listed_bytes == captured_bytes {
        Ok(captured_bytes)
    } else {
        Err(ObservedSourceLengthMismatch {
            listed_bytes,
            captured_bytes,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArchiveCreateStop {
    StageOccupied,
    StageCreateFailed,
    CaptureStopped,
    FinalOccupied,
    PublicationUnconfirmed,
}

fn archive_create_stop_message(stage: ArchiveCreateStop, detail: &str) -> String {
    let summary = match stage {
        ArchiveCreateStop::StageOccupied => {
            "الملف المؤقت موجود؛ ما اتبدّلش.\nما حاولناش تثبيت النسخة."
        }
        ArchiveCreateStop::StageCreateFailed => {
            "تعذّر إنشاء ملف مؤقت جديد.\nما حاولناش تثبيت النسخة."
        }
        ArchiveCreateStop::CaptureStopped => {
            "ما حاولناش تثبيت النسخة.\nقد يبقى ملف مؤقت؛ ما حاولناش نحذفه."
        }
        ArchiveCreateStop::FinalOccupied => {
            "اسم النسخة موجود؛ ما اتبدّلش.\nقد يبقى ملف مؤقت؛ ما حاولناش نحذفه."
        }
        ArchiveCreateStop::PublicationUnconfirmed => {
            "تثبيت النسخة غير مؤكّد.\nقد يبقى ملف مؤقت؛ ما حاولناش نحذفه."
        }
    };
    // The typed occupancy result is precise without relying on OS error wording.
    if matches!(
        stage,
        ArchiveCreateStop::StageOccupied | ArchiveCreateStop::FinalOccupied
    ) {
        summary.into()
    } else {
        format!("{summary}\n{detail}")
    }
}

fn stage_create_failure(error: &io::Error) -> ArchiveCreateStop {
    if error.kind() == io::ErrorKind::AlreadyExists {
        ArchiveCreateStop::StageOccupied
    } else {
        ArchiveCreateStop::StageCreateFailed
    }
}

fn publication_failure(error: &io::Error) -> ArchiveCreateStop {
    if error.kind() == io::ErrorKind::AlreadyExists {
        ArchiveCreateStop::FinalOccupied
    } else {
        ArchiveCreateStop::PublicationUnconfirmed
    }
}

// The Windows handle-based rename accepts full names, including stream names.
// Restrict this new API to ordinary absolute drive paths; never broaden the
// existing C: guard or reinterpret relative, UNC, verbatim or stream names.
#[cfg(windows)]
fn windows_archive_target_name(path: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};
    if !path.is_absolute()
        || !matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "ordinary absolute drive path required",
        ));
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.len() < 4
        || wide.len() > 32767
        || wide.contains(&0)
        || wide.iter().skip(2).any(|&c| c == u16::from(b':'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid archive destination name",
        ));
    }
    Ok(wide)
}

#[cfg(windows)]
fn open_archive_stage(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const DELETE: u32 = 0x0001_0000;
    // DELETE access is exclusively for renaming this just-created file by its
    // retained handle. Never request it on an existing leaf or delete a path.
    File::options()
        .write(true)
        .create_new(true)
        .access_mode(GENERIC_WRITE | DELETE)
        .share_mode(0)
        .open(path)
}

#[cfg(not(windows))]
fn open_archive_stage(path: &Path) -> io::Result<File> {
    File::create_new(path)
}

/// Windows: rename precisely the still-open, exclusively created stage. The
/// documented FileRenameInfo contract refuses an existing target when
/// ReplaceIfExists is FALSE. Never retry using a replace-capable API.
/// https://learn.microsoft.com/windows/win32/api/winbase/ns-winbase-file_rename_info
/// Returns false (no retained temporary link from this operation).
#[cfg(windows)]
fn publish_archive_stage(file: &File, _stage_path: &Path, destination: &Path) -> io::Result<bool> {
    use std::ffi::c_void;
    use std::mem::{offset_of, size_of};
    use std::os::windows::io::AsRawHandle;
    use std::ptr;

    const FILE_RENAME_INFO_CLASS: i32 = 3;
    // FILE_RENAME_INFO's union occupies a DWORD. Class 3 interprets its
    // first BOOLEAN as ReplaceIfExists: zero. The tail is UTF-16.
    #[repr(C)]
    struct FileRenameInfo {
        replace_if_exists_or_flags: u32,
        root_directory: *mut c_void,
        file_name_length: u32,
        file_name: [u16; 1],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn SetFileInformationByHandle(
            h_file: *mut c_void,
            file_information_class: i32,
            lp_file_information: *const c_void,
            dw_buffer_size: u32,
        ) -> i32;
    }

    let name = windows_archive_target_name(destination)?;
    let name_bytes = name.len() * size_of::<u16>();
    let name_offset = offset_of!(FileRenameInfo, file_name);
    // Include initialized room for a terminator, while FileNameLength excludes it.
    let buffer_bytes =
        (name_offset + name_bytes + size_of::<u16>()).max(size_of::<FileRenameInfo>());
    let mut storage = vec![0usize; buffer_bytes.div_ceil(size_of::<usize>())];
    let base = storage.as_mut_ptr().cast::<u8>();
    let header = base.cast::<FileRenameInfo>();
    // SAFETY: pointer-aligned zeroed storage covers the fixed repr(C) header
    // and the entire initialized UTF-16 tail including its zero terminator.
    // FileNameLength and buffer size fit u32 (validated <= 32,767 code units).
    // The File owns the live handle; no replacement or delete operation is requested.
    let ok = unsafe {
        ptr::addr_of_mut!((*header).replace_if_exists_or_flags).write(0);
        ptr::addr_of_mut!((*header).root_directory).write(ptr::null_mut());
        ptr::addr_of_mut!((*header).file_name_length).write(name_bytes as u32);
        ptr::copy_nonoverlapping(
            name.as_ptr(),
            base.add(name_offset).cast::<u16>(),
            name.len(),
        );
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FILE_RENAME_INFO_CLASS,
            base.cast::<c_void>(),
            buffer_bytes as u32,
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(false)
    }
}

/// Non-Windows development builds cannot use the Windows handle rename.
/// Publish a new hard link without replacing an existing final and leave the
/// temporary alias untouched rather than perform path-based cleanup.
#[cfg(not(windows))]
fn publish_archive_stage(_file: &File, stage_path: &Path, destination: &Path) -> io::Result<bool> {
    fs::hard_link(stage_path, destination)?;
    Ok(true)
}

const ARCHIVE_V1_FOLDER_SCOPE_NOTE: &str =
    "المجلدات الفاضية مش محفوظة في الأرشيف؛ دي مش نسخة مطابقة للمجلدات.";

fn archive_creation_receipt(files: usize, retained_alias: bool) -> String {
    let mut message = format!(
        "اتحفظت نسخة ملفات محلية غير مشفّرة ({files} ملف). فضّي ما بعتهاش لجهاز تاني، ومش بتثبّت برامج."
    );
    if retained_alias {
        message.push_str(" النسخة المؤقتة قد تبقى باسم تاني؛ فضّي ما حاولش يحذفها.");
    }
    message.push('\n');
    message.push_str(ARCHIVE_V1_FOLDER_SCOPE_NOTE);
    message
}

/// Creates an unencrypted `.faddabak` archive with per-file checksums into a non-`C:` archive path.
pub fn create_backup_archive(
    sources: &[(String, PathBuf)],
    dest_archive_path: &Path,
    label: &str,
) -> Result<BackupOutcome, String> {
    if is_c_drive_path(dest_archive_path) {
        return Err("ممنوع حفظ النسخة الاحتياطية على القرص C: — اختر قرصاً آخر".into());
    }
    if sources.is_empty() {
        return Err("لم يتم تحديد أي مجلد للنسخ الاحتياطي".into());
    }
    #[cfg(windows)]
    windows_archive_target_name(dest_archive_path)
        .map_err(|e| format!("مسار النسخة النهائية غير مدعوم: {e}"))?;

    // Collect regular files first so we can write exact entry_count in the header.
    let mut files: Vec<(String, PathBuf, u64)> = Vec::new();
    for (root_tag, src) in sources {
        if !src.exists() {
            continue;
        }
        collect_files_recursive(src, src, root_tag, &mut files);
    }
    if files.is_empty() {
        return Err("المجلدات المحددة فارغة — لا توجد ملفات للنسخ الاحتياطي".into());
    }

    if let Some(parent) = dest_archive_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("تعذّر إنشاء مجلد النسخ: {e}"))?;
    }

    let tmp_path = dest_archive_path.with_extension("faddabak.tmp");
    let f = open_archive_stage(&tmp_path)
        .map_err(|e| archive_create_stop_message(stage_create_failure(&e), &e.to_string()))?;
    let mut w = BufWriter::with_capacity(64 * 1024, f);

    let captured = (|| -> Result<u64, String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        w.write_all(BACKUP_MAGIC)
            .map_err(|e| format!("خطأ كتابة الترويسة: {e}"))?;
        w.write_all(&BACKUP_VERSION.to_le_bytes())
            .map_err(|e| format!("خطأ كتابة الإصدار: {e}"))?;
        w.write_all(&now.to_le_bytes())
            .map_err(|e| format!("خطأ كتابة التاريخ: {e}"))?;
        let lbl_bytes = label.as_bytes();
        w.write_all(&(lbl_bytes.len() as u32).to_le_bytes())
            .map_err(|e| format!("خطأ كتابة الاسم: {e}"))?;
        w.write_all(lbl_bytes)
            .map_err(|e| format!("خطأ كتابة الاسم: {e}"))?;
        w.write_all(&(files.len() as u64).to_le_bytes())
            .map_err(|e| format!("خطأ كتابة العدد: {e}"))?;

        let mut total_bytes = 0u64;
        let mut buf = vec![0u8; 64 * 1024];
        for (rel_path, src_path, listed_bytes) in &files {
            let data = fs::read(src_path)
                .map_err(|e| format!("تعذّر قراءة {}: {e}", src_path.display()))?;
            // Compare observed lengths only. Equality doesn't establish that the
            // source contents were unchanged or that capture was a snapshot.
            let captured_bytes = validate_archive_capture_length(*listed_bytes, data.len() as u64)
                .map_err(ObservedSourceLengthMismatch::into_message_ar)?;
            let digest = sha256_hex(&data);
            let rel_b = rel_path.as_bytes();
            w.write_all(&(rel_b.len() as u32).to_le_bytes())
                .map_err(|e| format!("خطأ كتابة المسار: {e}"))?;
            w.write_all(rel_b)
                .map_err(|e| format!("خطأ كتابة المسار: {e}"))?;
            w.write_all(&captured_bytes.to_le_bytes())
                .map_err(|e| format!("خطأ كتابة الحجم: {e}"))?;
            w.write_all(digest.as_bytes())
                .map_err(|e| format!("خطأ كتابة SHA-256: {e}"))?;
            // Stream out in 64 KB chunks
            for chunk in data.chunks(buf.len()) {
                buf[..chunk.len()].copy_from_slice(chunk);
                w.write_all(&buf[..chunk.len()])
                    .map_err(|e| format!("خطأ كتابة البيانات: {e}"))?;
            }
            total_bytes += captured_bytes;
        }

        w.flush().map_err(|e| format!("خطأ إنهاء الملف: {e}"))?;
        Ok(total_bytes)
    })();
    let total_bytes = captured.map_err(|detail| {
        archive_create_stop_message(ArchiveCreateStop::CaptureStopped, &detail)
    })?;
    // Keep the still-open stage identity through Windows publication. On any
    // failure, drop the writer naturally; do not delete/reopen the temp path.
    let retained_alias = publish_archive_stage(w.get_ref(), &tmp_path, dest_archive_path)
        .map_err(|e| archive_create_stop_message(publication_failure(&e), &e.to_string()))?;
    drop(w);

    Ok(BackupOutcome {
        archive_path: dest_archive_path.to_path_buf(),
        files_processed: files.len() as u64,
        total_bytes,
        message_ar: archive_creation_receipt(files.len(), retained_alias),
    })
}

/// Restores all files from a `.faddabak` archive into `dest_dir` (must NOT be on `C:`),
/// verifying SHA-256 on every extracted file. Existing outputs are not replaced.
/// Earlier files may remain when a later entry fails; this is not an atomic import.
pub fn restore_backup_archive(
    archive_path: &Path,
    dest_dir: &Path,
) -> Result<BackupOutcome, String> {
    restore_backup_archive_reported(archive_path, dest_dir)
        .map_err(ArchiveRestoreError::into_message_ar)
}

/// Same restoration path, with a typed distinction for the existing output-file refusal.
pub fn restore_backup_archive_reported(
    archive_path: &Path,
    dest_dir: &Path,
) -> Result<BackupOutcome, ArchiveRestoreError> {
    restore_backup_archive_with_write_prefix(archive_path, dest_dir)
        .map_err(ArchiveRestoreWriteFailure::into_error)
}

/// Same restore operation, with the completed write prefix if destination creation is refused.
pub fn restore_backup_archive_with_write_prefix(
    archive_path: &Path,
    dest_dir: &Path,
) -> Result<BackupOutcome, ArchiveRestoreWriteFailure> {
    if is_c_drive_path(dest_dir) {
        return Err("ممنوع الاستعادة المباشرة على القرص C: — اختر قرصاً آخر".into());
    }
    let f = File::open(archive_path).map_err(|e| format!("تعذّر فتح النسخة: {e}"))?;
    let mut r = BufReader::with_capacity(64 * 1024, f);

    let mut magic = [0u8; 8];
    r.read_exact(&mut magic)
        .map_err(|_| "ملف النسخة غير مكتمل".to_string())?;
    if &magic != BACKUP_MAGIC {
        return Err("ملف غير صالح (.faddabak)".into());
    }
    let ver = read_u32(&mut r)?;
    if ver != BACKUP_VERSION {
        return Err(format!("إصدار نسخة غير مدعوم: {ver}").into());
    }
    let _created_unix = read_u64(&mut r)?;
    let label_len = read_u32(&mut r)? as usize;
    if label_len > 4096 {
        return Err("ترويسة تالفة".into());
    }
    let mut lbl = vec![0u8; label_len];
    r.read_exact(&mut lbl)
        .map_err(|_| "ترويسة تالفة".to_string())?;
    let entry_count = read_u64(&mut r)?;
    if let Some(outcome) = zero_entry_restore_outcome(entry_count, dest_dir) {
        return Ok(outcome);
    }

    fs::create_dir_all(dest_dir).map_err(|e| format!("تعذّر إنشاء مجلد الاستعادة: {e}"))?;

    let mut total_bytes = 0u64;
    for files_written in 0..entry_count {
        // Prior iterations reached write_all(Ok), not destination readback.
        let completed = ArchiveRestoreWritePrefix {
            files_written,
            logical_bytes: total_bytes,
        };
        let rel_len = read_u32(&mut r)? as usize;
        if rel_len == 0 || rel_len > 4096 {
            return Err("مسار غير صالح داخل النسخة".into());
        }
        let mut rel_b = vec![0u8; rel_len];
        r.read_exact(&mut rel_b)
            .map_err(|_| "نهاية غير متوقعة للملف".to_string())?;
        let rel = String::from_utf8_lossy(&rel_b).into_owned();
        let safe_rel = sanitize_relative_path(&rel)?;

        let file_len = read_u64(&mut r)?;
        let mut hash_b = [0u8; 64];
        r.read_exact(&mut hash_b)
            .map_err(|_| "تعذّر قراءة بصمة SHA-256".to_string())?;
        let expected_hash = String::from_utf8_lossy(&hash_b).into_owned();

        let mut data = vec![0u8; file_len as usize];
        r.read_exact(&mut data)
            .map_err(|_| format!("بيانات ناقصة للملف {rel}"))?;

        let actual_hash = sha256_hex(&data);
        if actual_hash != expected_hash {
            return Err(ArchiveRestoreWriteFailure::other_with_stop_evidence(
                format!("فشل التحقق من سلامة الملف {rel} (SHA-256 غير مطابق)"),
                ArchiveRestoreStopPhase::ChecksumMismatchBeforeLeaf,
                completed,
            ));
        }

        let target = dest_dir.join(&safe_rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("تعذّر إنشاء مجلد فرعي: {e}"))?;
        }
        // The kernel must decide whether the leaf is new; do not check existence
        // and then open it in a mode that can truncate an existing file.
        let mut output = File::create_new(&target).map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                // Every earlier iteration reached the successful write_all below.
                // The refused leaf and later entries have not been written in this attempt.
                ArchiveRestoreWriteFailure {
                    error: ArchiveRestoreError::DestinationOccupied(format!("توقفت الاستعادة: المسار {rel} موجود بالفعل ولم يُستبدل. قد تكون ملفات حُفظت قبله. راجع مجلد الاستعادة الحالي.")),
                    written_before_stop: Some(ArchiveRestoreWritePrefix {
                        files_written,
                        logical_bytes: total_bytes,
                    }),
                    stop_evidence: None,
                }
            } else {
                ArchiveRestoreWriteFailure::from(format!("تعذّر إنشاء ملف لاستخراج {rel}: {e}"))
            }
        })?;
        output.write_all(&data).map_err(|e| {
            ArchiveRestoreWriteFailure::other_with_stop_evidence(
                format!("تعذّرت كتابة الملف المستخرج {rel}: {e}"),
                ArchiveRestoreStopPhase::WriteFailedAfterLeafOpened,
                completed,
            )
        })?;
        total_bytes += file_len;
    }

    Ok(BackupOutcome {
        archive_path: dest_dir.to_path_buf(),
        files_processed: entry_count,
        total_bytes,
        message_ar: format_restore_receipt(entry_count, dest_dir),
    })
}

fn zero_entry_restore_outcome(
    entry_count: u64,
    requested_destination: &Path,
) -> Option<BackupOutcome> {
    // No destination is created for this outcome. The path field is retained
    // for callers of the existing restore API; it is not a saved-file receipt.
    (entry_count == 0).then(|| BackupOutcome {
        archive_path: requested_destination.to_path_buf(),
        files_processed: 0,
        total_bytes: 0,
        message_ar: "مفيش ملفات مسجّلة للاستعادة.".into(),
    })
}

fn format_restore_receipt(entry_count: u64, dest_dir: &Path) -> String {
    format!(
        "اتحفظ {entry_count} ملف. بيانات كل ملف طابقت بصمته في الأرشيف قبل الحفظ. الناتج ما اتقراش تاني. الحفظ: {}\n{ARCHIVE_V1_FOLDER_SCOPE_NOTE}",
        dest_dir.display()
    )
}

fn sanitize_relative_path(rel: &str) -> Result<PathBuf, String> {
    let mut out = PathBuf::new();
    for seg in rel.split(['/', '\\']) {
        if seg.is_empty() || seg == "." || seg == ".." || seg.contains(':') {
            return Err(format!("مسار غير آمن داخل النسخة: {rel}"));
        }
        out.push(seg);
    }
    if out.as_os_str().is_empty() {
        return Err("مسار فارغ داخل النسخة".into());
    }
    Ok(out)
}

fn collect_files_recursive(
    base: &Path,
    cur: &Path,
    root_tag: &str,
    out: &mut Vec<(String, PathBuf, u64)>,
) {
    let Ok(meta) = fs::symlink_metadata(cur) else {
        return;
    };
    if meta.file_type().is_symlink() {
        return;
    }
    if meta.is_file() {
        let rel = cur
            .strip_prefix(base)
            .ok()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let entry_rel = if rel.is_empty() {
            format!(
                "{root_tag}/{}",
                cur.file_name().and_then(|n| n.to_str()).unwrap_or("file")
            )
        } else {
            format!("{root_tag}/{rel}")
        };
        out.push((entry_rel, cur.to_path_buf(), meta.len()));
        return;
    }
    if meta.is_dir() {
        if let Ok(rd) = fs::read_dir(cur) {
            for e in rd.flatten() {
                collect_files_recursive(base, &e.path(), root_tag, out);
            }
        }
    }
}

fn read_u32(r: &mut impl Read) -> Result<u32, String> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)
        .map_err(|e: io::Error| format!("خطأ قراءة البيانات: {e}"))?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64(r: &mut impl Read) -> Result<u64, String> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)
        .map_err(|e: io::Error| format!("خطأ قراءة البيانات: {e}"))?;
    Ok(u64::from_le_bytes(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_publication_stop_evidence_keeps_attempt_and_residue_distinct() {
        let occupied = io::Error::from(io::ErrorKind::AlreadyExists);
        let unknown = io::Error::from(io::ErrorKind::PermissionDenied);
        assert_eq!(
            stage_create_failure(&occupied),
            ArchiveCreateStop::StageOccupied
        );
        assert_eq!(
            stage_create_failure(&unknown),
            ArchiveCreateStop::StageCreateFailed
        );
        assert_eq!(
            publication_failure(&occupied),
            ArchiveCreateStop::FinalOccupied
        );
        assert_eq!(
            publication_failure(&unknown),
            ArchiveCreateStop::PublicationUnconfirmed
        );

        let stage = archive_create_stop_message(ArchiveCreateStop::StageOccupied, "not used");
        let final_stop = archive_create_stop_message(ArchiveCreateStop::FinalOccupied, "not used");
        let capture =
            archive_create_stop_message(ArchiveCreateStop::CaptureStopped, "synthetic detail");
        let unconfirmed = archive_create_stop_message(
            ArchiveCreateStop::PublicationUnconfirmed,
            "synthetic detail",
        );
        assert!(stage.contains("ما حاولناش تثبيت النسخة."));
        assert!(capture.contains("ما حاولناش تثبيت النسخة."));
        assert!(final_stop.contains("اسم النسخة موجود؛ ما اتبدّلش."));
        assert!(!final_stop.contains("ما حاولناش تثبيت النسخة."));
        assert!(unconfirmed.contains("تثبيت النسخة غير مؤكّد."));
        assert!(!unconfirmed.contains("ما اتبدّلش"));
        for receipt in [final_stop, capture.clone(), unconfirmed.clone()] {
            assert!(receipt.contains("قد يبقى ملف مؤقت؛ ما حاولناش نحذفه."));
        }
        assert!(capture.ends_with("synthetic detail"));
        assert!(unconfirmed.ends_with("synthetic detail"));
        assert!(!is_c_drive_path(Path::new("D:\\Fixture")));
        assert!(is_c_drive_path(Path::new("C:\\Fixture")));
        assert!(
            create_backup_archive(&[], Path::new("C:\\Fixture.faddabak"), "fixture")
                .unwrap_err()
                .contains("القرص C:")
        );
    }

    #[cfg(windows)]
    #[test]
    fn archive_handle_publication_accepts_only_ordinary_absolute_target_name() {
        assert!(windows_archive_target_name(Path::new(r"H:\Archive\نسخة.faddabak")).is_ok());
        assert!(windows_archive_target_name(Path::new("relative.faddabak")).is_err());
        assert!(
            windows_archive_target_name(Path::new(r"\\server\share\archive.faddabak")).is_err()
        );
        assert!(windows_archive_target_name(Path::new(r"\\?\H:\archive.faddabak")).is_err());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires explicitly authorized, disposable hosted runner scratch"]
    fn hosted_archive_publication_preserves_occupied_names_and_publishes_fresh() {
        // No fallback to another volume or to a user machine. The workflow
        // authorizes only its own RUNNER_TEMP and creates fresh inert files.
        use std::os::windows::fs::MetadataExt;
        assert_eq!(
            std::env::var("RUNNER_ENVIRONMENT").as_deref(),
            Ok("github-hosted")
        );
        let temp = PathBuf::from(std::env::var_os("RUNNER_TEMP").expect("hosted temp"));
        let approved = PathBuf::from(
            std::env::var_os("FADDA_ARCHIVE_PUBLICATION_FIXTURE_ROOT")
                .expect("explicit fixture root"),
        );
        assert_eq!(temp, approved);
        assert!(!is_c_drive_path(&temp), "owned non-C fixture unavailable");
        let metadata = fs::symlink_metadata(&temp).unwrap();
        assert!(metadata.is_dir() && metadata.file_attributes() & 0x400 == 0);
        assert!(temp.parent().is_some());
        let base = temp.join(format!(
            "fadda-archive-publish-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        // Exclusive directory creation; never reuse or remove any fixture name.
        fs::create_dir(&base).unwrap();
        let write_new = |path: &Path, content: &[u8]| {
            let mut file = File::create_new(path).unwrap();
            file.write_all(content).unwrap();
        };
        let source = base.join("notes.txt");
        write_new(&source, b"synthetic source only");
        let inputs = [("Selected".into(), source.clone())];

        // Refused stage creation leaves its existing contents intact.
        let stage_conflict = base.join("stage-conflict.faddabak");
        let existing_stage = stage_conflict.with_extension("faddabak.tmp");
        write_new(&existing_stage, b"existing temporary sentinel");
        let error = create_backup_archive(&inputs, &stage_conflict, "fixture").unwrap_err();
        assert!(error.contains("الملف المؤقت موجود؛ ما اتبدّلش."));
        assert_eq!(
            fs::read(&existing_stage).unwrap(),
            b"existing temporary sentinel"
        );
        assert!(!stage_conflict.exists());

        // Refused final publication leaves original final bytes untouched.
        let occupied = base.join("occupied.faddabak");
        write_new(&occupied, b"existing final sentinel");
        let error = create_backup_archive(&inputs, &occupied, "fixture").unwrap_err();
        assert!(error.contains("اسم النسخة موجود؛ ما اتبدّلش."), "{error}");
        assert!(error.contains("قد يبقى ملف مؤقت؛ ما حاولناش نحذفه."));
        assert_eq!(fs::read(&occupied).unwrap(), b"existing final sentinel");
        let staged = occupied.with_extension("faddabak.tmp");
        // Only this independently owned fixture observes actual residue.
        assert_eq!(inspect_backup_archive(&staged).unwrap().entry_count, 1);

        // Healthy, absent final publishes the exact archive and consumes its stage name.
        let fresh = base.join("نسخة جديدة.faddabak");
        let outcome = create_backup_archive(&inputs, &fresh, "fixture").unwrap();
        assert_eq!(outcome.archive_path, fresh);
        assert_eq!((outcome.files_processed, outcome.total_bytes), (1, 21));
        assert_eq!(inspect_backup_archive(&fresh).unwrap().entry_count, 1);
        assert!(!fresh.with_extension("faddabak.tmp").exists());
        assert_eq!(fs::read(&source).unwrap(), b"synthetic source only");
        // The hosted runner disposes of its uniquely created directory.
    }

    #[test]
    fn zero_declared_archive_entries_have_a_neutral_restore_outcome() {
        let requested = Path::new("synthetic-restore-target");
        let outcome = zero_entry_restore_outcome(0, requested).expect("zero entries is a no-op");
        assert_eq!(outcome.archive_path, requested);
        assert_eq!((outcome.files_processed, outcome.total_bytes), (0, 0));
        assert_eq!(outcome.message_ar, "مفيش ملفات مسجّلة للاستعادة.");

        // One ordinary file remains an entry even if its payload is empty.
        assert!(zero_entry_restore_outcome(1, requested).is_none());
    }

    #[test]
    fn archive_capture_length_accepts_equal_observations_including_empty() {
        for bytes in [0, 4] {
            assert_eq!(validate_archive_capture_length(bytes, bytes), Ok(bytes));
        }
    }

    #[test]
    fn archive_capture_length_rejects_grow_and_shrink_with_exact_observations() {
        for (listed_bytes, captured_bytes) in [(4, 6), (6, 4), (4, 0), (0, 4)] {
            let mismatch = validate_archive_capture_length(listed_bytes, captured_bytes)
                .expect_err("observed sizes differ");
            assert_eq!(
                mismatch,
                ObservedSourceLengthMismatch {
                    listed_bytes,
                    captured_bytes,
                },
            );
            assert_eq!(
                mismatch.into_message_ar(),
                format!(
                    "حجم ملف وقت الحصر ({listed_bytes} بايت) مختلف عن حجم اللي اتقرا ({captured_bytes} بايت). حفظ النسخة الجديدة ما اكتملش."
                ),
            );
        }
    }

    fn non_c_test_dir(prefix: &str) -> PathBuf {
        let tmp = std::env::temp_dir();
        let root = if tmp.to_string_lossy().to_ascii_uppercase().starts_with("C:") {
            std::env::current_dir()
                .unwrap_or(tmp)
                .join("target")
                .join("fadda_test_tmp")
        } else {
            tmp
        };
        root.join(format!(
            "{prefix}_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn restore_api_does_not_create_destination_for_zero_entries_but_restores_an_empty_file() {
        let base = non_c_test_dir("fadda_zero_archive_api");
        fs::create_dir_all(&base).unwrap();

        // A valid v1 header with no file records, not a damaged/truncated archive.
        let no_entries = base.join("no-entries.faddabak");
        let zero_destination = base.join("must-remain-absent");
        let label = b"no entries";
        let mut bytes = Vec::new();
        bytes.extend_from_slice(BACKUP_MAGIC);
        bytes.extend_from_slice(&BACKUP_VERSION.to_le_bytes());
        bytes.extend_from_slice(&1u64.to_le_bytes()); // Fixed archive creation time.
        bytes.extend_from_slice(&(label.len() as u32).to_le_bytes());
        bytes.extend_from_slice(label);
        bytes.extend_from_slice(&0u64.to_le_bytes());
        fs::write(&no_entries, &bytes).unwrap();
        assert_eq!(inspect_backup_archive(&no_entries).unwrap().entry_count, 0);

        assert!(!zero_destination.exists());
        let no_output = restore_backup_archive(&no_entries, &zero_destination).unwrap();
        assert!(
            !zero_destination.exists(),
            "a zero-entry restore must not create its destination"
        );
        assert_eq!(fs::read(&no_entries).unwrap(), bytes);
        assert_eq!(no_output.archive_path, zero_destination);
        assert_eq!((no_output.files_processed, no_output.total_bytes), (0, 0));
        assert_eq!(no_output.message_ar, "مفيش ملفات مسجّلة للاستعادة.");

        let source = base.join("source");
        let stored_empty = base.join("one-file.faddabak");
        let destination = base.join("restore-one");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("empty.txt"), []).unwrap();
        let create = create_backup_archive(
            &[("Selected".into(), source)],
            &stored_empty,
            "one empty file",
        )
        .unwrap();
        assert_eq!((create.files_processed, create.total_bytes), (1, 0));
        let stored_before_restore = fs::read(&stored_empty).unwrap();
        let restored = restore_backup_archive(&stored_empty, &destination).unwrap();
        assert_eq!(restored.archive_path, destination);
        assert_eq!((restored.files_processed, restored.total_bytes), (1, 0));
        let result = destination.join("Selected/empty.txt");
        assert!(result.is_file());
        assert!(fs::read(result).unwrap().is_empty());
        assert_eq!(fs::read(stored_empty).unwrap(), stored_before_restore);

        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn archive_import_stops_at_an_occupied_leaf_without_replacing_it() {
        let base = non_c_test_dir("fadda_import_conflict");
        let source = base.join("source");
        let dest = base.join("restore");
        let archive = base.join("selected.faddabak");
        let fresh = base.join("fresh-retry");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(dest.join("Selected")).unwrap();

        let first = source.join("fresh.txt");
        let second = source.join("existing.txt");
        let third = source.join("later.txt");
        fs::write(&first, b"new from archive").unwrap();
        fs::write(&second, b"archive copy").unwrap();
        fs::write(&third, b"later archive data").unwrap();
        let occupied = dest.join("Selected/existing.txt");
        fs::write(&occupied, b"existing destination contents").unwrap();

        create_backup_archive(
            &[
                ("Selected".into(), first),
                ("Selected".into(), second),
                ("Selected".into(), third),
            ],
            &archive,
            "conflict-only fixture",
        )
        .unwrap();

        let archive_before = fs::read(&archive).unwrap();
        let error = restore_backup_archive(&archive, &dest).unwrap_err();
        assert_eq!(
            error,
            "توقفت الاستعادة: المسار Selected/existing.txt موجود بالفعل ولم يُستبدل. قد تكون ملفات حُفظت قبله. راجع مجلد الاستعادة الحالي."
        );
        assert_eq!(
            fs::read(&occupied).unwrap(),
            b"existing destination contents"
        );
        assert_eq!(
            fs::read(dest.join("Selected/fresh.txt")).unwrap(),
            b"new from archive"
        );

        assert!(!dest.join("Selected/later.txt").exists());

        assert!(!fresh.exists());
        let restored = restore_backup_archive(&archive, &fresh).unwrap();
        assert_eq!(restored.files_processed, 3);
        assert_eq!(restored.archive_path, fresh);
        assert!(restored.message_ar.contains("الناتج ما اتقراش تاني."));
        for (leaf, expected) in [
            ("fresh.txt", b"new from archive".as_slice()),
            ("existing.txt", b"archive copy".as_slice()),
            ("later.txt", b"later archive data".as_slice()),
        ] {
            assert_eq!(
                fs::read(fresh.join("Selected").join(leaf)).unwrap(),
                expected
            );
        }
        assert_eq!(
            fs::read(&occupied).unwrap(),
            b"existing destination contents"
        );
        assert!(!dest.join("Selected/later.txt").exists());
        assert_eq!(fs::read(&archive).unwrap(), archive_before);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn counted_generic_stop_keeps_legacy_conversion_untyped() {
        // Inert descriptors; no archive, writer or filesystem.
        let mock_stop = |lengths: [u64; 3], fail_at: usize, phase| {
            let mut completed = ArchiveRestoreWritePrefix {
                files_written: 0,
                logical_bytes: 0,
            };
            for (i, len) in lengths.into_iter().enumerate() {
                if i == fail_at {
                    return ArchiveRestoreWriteFailure::other_with_stop_evidence(
                        "synthetic stop".into(),
                        phase,
                        completed,
                    );
                }
                // Represents a prior, completed write_all call only.
                completed.files_written += 1;
                completed.logical_bytes += len;
            }
            unreachable!("fixture stops before completing all members")
        };

        for (lengths, fail_at, expected_bytes) in [
            ([7u64, 11, 13], 0usize, 0u64),
            ([7, 11, 13], 1, 7),
            ([0, 11, 13], 1, 0),
        ] {
            for phase in [
                ArchiveRestoreStopPhase::ChecksumMismatchBeforeLeaf,
                ArchiveRestoreStopPhase::WriteFailedAfterLeafOpened,
            ] {
                let (legacy_error, legacy_prefix) = mock_stop(lengths, fail_at, phase).into_parts();
                assert!(
                    matches!(legacy_error, ArchiveRestoreError::Other(s) if s == "synthetic stop")
                );
                assert_eq!(legacy_prefix, None);
                let (error, legacy_prefix, evidence) =
                    mock_stop(lengths, fail_at, phase).into_native_parts();
                assert!(matches!(error, ArchiveRestoreError::Other(s) if s == "synthetic stop"));
                assert_eq!(legacy_prefix, None);
                let evidence = evidence.unwrap();
                assert_eq!(evidence.phase(), phase);
                assert_eq!(
                    evidence.completed_prefix(),
                    ArchiveRestoreWritePrefix {
                        files_written: fail_at as u64,
                        logical_bytes: expected_bytes,
                    }
                );
            }
        }
        let (_, prefix, evidence) =
            ArchiveRestoreWriteFailure::from("legacy failure").into_native_parts();
        assert_eq!(prefix, None);
        assert_eq!(evidence, None);
    }

    #[test]
    fn archive_restore_receipt_distinguishes_checked_input_from_unread_output() {
        assert_eq!(
            format_restore_receipt(2, Path::new("fixture-restore")),
            "اتحفظ 2 ملف. بيانات كل ملف طابقت بصمته في الأرشيف قبل الحفظ. الناتج ما اتقراش تاني. الحفظ: fixture-restore\nالمجلدات الفاضية مش محفوظة في الأرشيف؛ دي مش نسخة مطابقة للمجلدات."
        );
    }

    #[test]
    fn archive_v1_positive_receipts_explicitly_exclude_folder_clone() {
        const NOTE: &str = "المجلدات الفاضية مش محفوظة في الأرشيف؛ دي مش نسخة مطابقة للمجلدات.";
        for retained_alias in [false, true] {
            let receipt = archive_creation_receipt(2, retained_alias);
            assert!(receipt.starts_with("اتحفظت نسخة ملفات محلية غير مشفّرة (2 ملف)."));
            assert!(receipt.ends_with(NOTE));
            assert_eq!(
                receipt.contains("النسخة المؤقتة قد تبقى باسم تاني"),
                retained_alias
            );
            assert!(!receipt.contains("كل المجلدات"));
        }
        let destination = Path::new("synthetic-restore");
        let restore = format_restore_receipt(2, destination);
        assert!(restore.contains("اتحفظ 2 ملف."));
        assert!(restore.contains("الناتج ما اتقراش تاني."));
        assert!(restore.ends_with(NOTE));
        let empty = zero_entry_restore_outcome(0, destination).unwrap();
        assert_eq!(empty.files_processed, 0);
        assert_eq!(empty.message_ar, "مفيش ملفات مسجّلة للاستعادة.");
        assert!(!empty.message_ar.contains(NOTE));
    }

    #[test]
    fn backup_and_restore_roundtrip_verifies_sha256_and_blocks_c() {
        let base = non_c_test_dir("fadda_bak_test");
        let src = base.join("docs");
        let dst = base.join("restored");
        let archive = base.join("test.faddabak");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.txt"), b"hello fadda backup").unwrap();
        fs::write(src.join("sub/b.bin"), vec![42u8; 8192]).unwrap();

        let created = create_backup_archive(
            &[("Documents".into(), src.clone())],
            &archive,
            "نسخة المستندات",
        )
        .unwrap();
        assert_eq!(created.files_processed, 2);
        assert_eq!(
            created.message_ar,
            archive_creation_receipt(2, !cfg!(windows))
        );

        let info = inspect_backup_archive(&archive).unwrap();
        assert_eq!(info.entry_count, 2);
        assert_eq!(info.label, "نسخة المستندات");

        let restored = restore_backup_archive(&archive, &dst).unwrap();
        assert_eq!(restored.files_processed, 2);
        assert_eq!(restored.message_ar, format_restore_receipt(2, &dst));
        assert!(!restored.message_ar.contains("ما بعتهاش لجهاز تاني"));
        assert_eq!(
            fs::read(dst.join("Documents/a.txt")).unwrap(),
            b"hello fadda backup"
        );
        assert_eq!(
            fs::read(dst.join("Documents/sub/b.bin")).unwrap(),
            vec![42u8; 8192]
        );

        // C: must always be blocked
        assert!(
            create_backup_archive(&[("x".into(), src)], Path::new(r"C:\bad.faddabak"), "x")
                .is_err()
        );
        assert!(restore_backup_archive(&archive, Path::new(r"C:\restored")).is_err());

        let _ = fs::remove_dir_all(&base);
    }
}

/// Inert future destination-authority contract only. This module does not
/// issue, inspect, open, or retain real Windows handles; production Archive
/// paths and the existing guard are deliberately unchanged.
#[cfg(test)]
mod archive_destination_contract {
    use super::{
        ArchiveRestoreError, ArchiveRestoreStopPhase, ArchiveRestoreWriteFailure,
        ArchiveRestoreWritePrefix,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Operation {
        Create,
        Restore,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum DriveClass {
        Fixed,
        Removable,
        Remote,
        Unknown,
    }

    // All identities and scopes below are abstract fixture values, never
    // drive paths, handles, actual file IDs, volume serials, or user data.
    #[derive(Clone, Copy, Debug)]
    struct FixtureEvidence {
        confirmed: bool,
        native_issued: bool,
        expired: bool,
        consumed: bool,
        review_id: u64,
        request_review_id: u64,
        operation: Operation,
        requested_operation: Operation,
        reviewed_letter: char,
        requested_letter: char,
        ordinary_direct_root: bool,
        drive_class: DriveClass,
        ntfs_verified: bool,
        ordinary_data_volume: bool,
        protected_other: bool,
        device_identity_verified: bool,
        reviewed_volume: u64,
        actual_volume: Option<u64>,
        windows_volume: Option<u64>,
        c_volume: Option<u64>,
        held_root_volume: Option<u64>,
        held_parent_volume: Option<u64>,
        reviewed_parent: u64,
        held_parent: Option<u64>,
        parent_retained: bool,
        ancestry_bound: bool,
        no_reparse: bool,
        reviewed_scope: u64,
        requested_scope: u64,
        reviewed_leaf: u64,
        requested_leaf: u64,
        exact_member_component: bool,
        current_mapping: bool,
    }

    const BASE: FixtureEvidence = FixtureEvidence {
        confirmed: true,
        native_issued: true,
        expired: false,
        consumed: false,
        review_id: 1,
        request_review_id: 1,
        operation: Operation::Create,
        requested_operation: Operation::Create,
        reviewed_letter: 'G',
        requested_letter: 'G',
        ordinary_direct_root: true,
        drive_class: DriveClass::Fixed,
        ntfs_verified: true,
        ordinary_data_volume: true,
        protected_other: false,
        device_identity_verified: true,
        reviewed_volume: 10,
        actual_volume: Some(10),
        windows_volume: Some(20),
        c_volume: Some(21),
        held_root_volume: Some(10),
        held_parent_volume: Some(10),
        reviewed_parent: 101,
        held_parent: Some(101),
        parent_retained: true,
        ancestry_bound: true,
        no_reparse: true,
        reviewed_scope: 201,
        requested_scope: 201,
        reviewed_leaf: 301,
        requested_leaf: 301,
        exact_member_component: true,
        current_mapping: true,
    };

    // Test-only, non-copyable symbolic token; never usable by a real writer.
    #[derive(Debug, PartialEq, Eq)]
    struct FixtureAuthority(Operation);

    fn admit(e: FixtureEvidence) -> Option<FixtureAuthority> {
        let actual = e.actual_volume?;
        let windows = e.windows_volume?;
        let c = e.c_volume?;
        if e.confirmed
            && e.native_issued
            && !e.expired
            && !e.consumed
            && e.review_id == e.request_review_id
            && e.operation == e.requested_operation
            && e.reviewed_letter == 'G'
            && e.requested_letter == e.reviewed_letter
            && e.ordinary_direct_root
            && e.drive_class == DriveClass::Fixed
            && e.ntfs_verified
            && e.ordinary_data_volume
            && !e.protected_other
            && e.device_identity_verified
            && actual != windows
            && actual != c
            && e.reviewed_volume == actual
            && e.held_root_volume == Some(actual)
            && e.held_parent_volume == Some(actual)
            && e.held_parent == Some(e.reviewed_parent)
            && e.parent_retained
            && e.ancestry_bound
            && e.no_reparse
            && e.reviewed_scope == e.requested_scope
            && e.reviewed_leaf == e.requested_leaf
            && e.exact_member_component
            && e.current_mapping
        {
            Some(FixtureAuthority(e.operation))
        } else {
            None
        }
    }

    fn restore_authority() -> Option<FixtureAuthority> {
        admit(FixtureEvidence {
            operation: Operation::Restore,
            requested_operation: Operation::Restore,
            ..BASE
        })
    }

    #[test]
    fn reviewed_destination_requires_exact_operation_and_bound_local_identity() {
        assert_eq!(admit(BASE), Some(FixtureAuthority(Operation::Create)));
        assert_eq!(
            restore_authority(),
            Some(FixtureAuthority(Operation::Restore))
        );

        // Change one witness at a time. Missing/ambiguous evidence is not
        // replaced by a guessed identity or another destination.
        macro_rules! deny {
            ($field:ident => $value:expr) => {
                assert!(
                    admit(FixtureEvidence {
                        $field: $value,
                        ..BASE
                    })
                    .is_none(),
                    "{}",
                    stringify!($field)
                );
            };
        }
        deny!(confirmed => false);
        deny!(native_issued => false);
        deny!(expired => true);
        deny!(consumed => true);
        deny!(request_review_id => 2);
        deny!(requested_operation => Operation::Restore);
        deny!(requested_letter => 'H');
        deny!(ordinary_direct_root => false);
        deny!(drive_class => DriveClass::Remote);
        deny!(drive_class => DriveClass::Removable);
        deny!(drive_class => DriveClass::Unknown);
        deny!(ntfs_verified => false);
        deny!(ordinary_data_volume => false);
        deny!(protected_other => true);
        deny!(device_identity_verified => false);
        deny!(actual_volume => None);
        deny!(windows_volume => None);
        deny!(c_volume => None);
        deny!(windows_volume => Some(10));
        deny!(c_volume => Some(10));
        deny!(held_root_volume => Some(11));
        deny!(held_parent_volume => Some(11));
        deny!(held_parent => Some(102));
        deny!(held_parent => None);
        deny!(parent_retained => false);
        deny!(ancestry_bound => false);
        deny!(no_reparse => false);
        deny!(requested_scope => 202);
        deny!(requested_leaf => 302);
        deny!(exact_member_component => false);
        deny!(current_mapping => false);
        assert!(admit(FixtureEvidence {
            reviewed_letter: 'H',
            requested_letter: 'H',
            ..BASE
        })
        .is_none());
        assert!(admit(FixtureEvidence {
            actual_volume: Some(11),
            held_root_volume: Some(11),
            held_parent_volume: Some(11),
            ..BASE
        })
        .is_none());
    }

    // Symbolic requested effects and receipts, not a writer, OS mock or
    // injection seam. Only the held contract can use these test-only values.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Effect {
        RequestExclusiveStage,
        WriteStage,
        PublishNoReplace,
        RequestExclusiveLeaf,
        WriteLeaf,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Receipt {
        NotStarted,
        StageOccupied,
        StageResidueUnknown,
        PublicationNotAttempted,
        FinalOccupied,
        Created,
        NoFiles,
        ParentAuthorityLost,
        DestinationOccupied,
        ChecksumStop,
        WriteStop,
        SavedUnread,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum CreatePhase {
        StageOccupied,
        CaptureStopped,
        BindingLost,
        FinalOccupied,
        Complete,
    }

    fn modeled_create(
        authority: Option<FixtureAuthority>,
        phase: CreatePhase,
    ) -> (&'static [Effect], Receipt) {
        use Effect::*;
        if authority != Some(FixtureAuthority(Operation::Create)) {
            return (&[], Receipt::NotStarted);
        }
        match phase {
            CreatePhase::StageOccupied => (&[RequestExclusiveStage], Receipt::StageOccupied),
            CreatePhase::CaptureStopped => (
                &[RequestExclusiveStage, WriteStage],
                Receipt::StageResidueUnknown,
            ),
            CreatePhase::BindingLost => (
                &[RequestExclusiveStage, WriteStage],
                Receipt::PublicationNotAttempted,
            ),
            CreatePhase::FinalOccupied => (
                &[RequestExclusiveStage, WriteStage, PublishNoReplace],
                Receipt::FinalOccupied,
            ),
            CreatePhase::Complete => (
                &[RequestExclusiveStage, WriteStage, PublishNoReplace],
                Receipt::Created,
            ),
        }
    }

    #[test]
    fn create_contract_refuses_fallback_and_keeps_publication_no_replace() {
        use CreatePhase::*;
        use Effect::*;
        assert_eq!(
            modeled_create(None, Complete),
            (&[][..], Receipt::NotStarted)
        );
        assert_eq!(
            modeled_create(restore_authority(), Complete),
            (&[][..], Receipt::NotStarted)
        );
        assert_eq!(
            modeled_create(admit(BASE), StageOccupied),
            (&[RequestExclusiveStage][..], Receipt::StageOccupied)
        );
        assert_eq!(
            modeled_create(admit(BASE), CaptureStopped),
            (
                &[RequestExclusiveStage, WriteStage][..],
                Receipt::StageResidueUnknown
            )
        );
        assert_eq!(
            modeled_create(admit(BASE), BindingLost),
            (
                &[RequestExclusiveStage, WriteStage][..],
                Receipt::PublicationNotAttempted
            )
        );
        assert_eq!(
            modeled_create(admit(BASE), FinalOccupied),
            (
                &[RequestExclusiveStage, WriteStage, PublishNoReplace][..],
                Receipt::FinalOccupied
            )
        );
        assert_eq!(
            modeled_create(admit(BASE), Complete),
            (
                &[RequestExclusiveStage, WriteStage, PublishNoReplace][..],
                Receipt::Created
            )
        );
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum RestorePhase {
        ZeroMembers,
        ParentAuthorityLostBeforeLeaf,
        ChecksumMismatch,
        LeafOccupied,
        WriteFailed,
        Complete,
    }

    fn modeled_restore(
        authority: Option<FixtureAuthority>,
        phase: RestorePhase,
    ) -> (&'static [Effect], Receipt) {
        use Effect::*;
        if authority != Some(FixtureAuthority(Operation::Restore)) {
            return (&[], Receipt::NotStarted);
        }
        match phase {
            RestorePhase::ZeroMembers => (&[], Receipt::NoFiles),
            RestorePhase::ParentAuthorityLostBeforeLeaf => (&[], Receipt::ParentAuthorityLost),
            RestorePhase::ChecksumMismatch => (&[], Receipt::ChecksumStop),
            RestorePhase::LeafOccupied => (&[RequestExclusiveLeaf], Receipt::DestinationOccupied),
            RestorePhase::WriteFailed => (&[RequestExclusiveLeaf, WriteLeaf], Receipt::WriteStop),
            RestorePhase::Complete => (&[RequestExclusiveLeaf, WriteLeaf], Receipt::SavedUnread),
        }
    }

    #[test]
    fn restore_contract_stops_before_leaf_and_preserves_zero_member_no_output() {
        use Effect::*;
        use RestorePhase::*;
        assert_eq!(
            modeled_restore(None, Complete),
            (&[][..], Receipt::NotStarted)
        );
        assert_eq!(
            modeled_restore(admit(BASE), Complete),
            (&[][..], Receipt::NotStarted)
        );
        assert_eq!(
            modeled_restore(restore_authority(), ZeroMembers),
            (&[][..], Receipt::NoFiles)
        );
        assert_eq!(
            modeled_restore(restore_authority(), ParentAuthorityLostBeforeLeaf),
            (&[][..], Receipt::ParentAuthorityLost)
        );
        assert_eq!(
            modeled_restore(restore_authority(), ChecksumMismatch),
            (&[][..], Receipt::ChecksumStop)
        );
        assert_eq!(
            modeled_restore(restore_authority(), LeafOccupied),
            (&[RequestExclusiveLeaf][..], Receipt::DestinationOccupied)
        );
        assert_eq!(
            modeled_restore(restore_authority(), WriteFailed),
            (&[RequestExclusiveLeaf, WriteLeaf][..], Receipt::WriteStop)
        );
        assert_eq!(
            modeled_restore(restore_authority(), Complete),
            (&[RequestExclusiveLeaf, WriteLeaf][..], Receipt::SavedUnread)
        );
    }

    // Pure projection into existing receipt constructors. Authority loss is
    // not a new typed phase or permission to invent a counted write prefix.
    fn modeled_failure(
        receipt: Receipt,
        prior: ArchiveRestoreWritePrefix,
    ) -> Option<ArchiveRestoreWriteFailure> {
        match receipt {
            Receipt::NotStarted => Some("destination not verified; restore not started".into()),
            Receipt::ParentAuthorityLost => {
                Some("stopped before next leaf; earlier outputs may remain".into())
            }
            Receipt::DestinationOccupied => Some(ArchiveRestoreWriteFailure {
                error: ArchiveRestoreError::DestinationOccupied("occupied".into()),
                written_before_stop: Some(prior),
                stop_evidence: None,
            }),
            Receipt::ChecksumStop => Some(ArchiveRestoreWriteFailure::other_with_stop_evidence(
                "checksum stop".into(),
                ArchiveRestoreStopPhase::ChecksumMismatchBeforeLeaf,
                prior,
            )),
            Receipt::WriteStop => Some(ArchiveRestoreWriteFailure::other_with_stop_evidence(
                "write stop".into(),
                ArchiveRestoreStopPhase::WriteFailedAfterLeafOpened,
                prior,
            )),
            _ => None,
        }
    }

    #[test]
    fn authority_failure_preserves_existing_typed_receipt_boundaries() {
        let prior = ArchiveRestoreWritePrefix {
            files_written: 2,
            logical_bytes: 17,
        };
        // An arbitrary prior-count argument must not fabricate typed evidence
        // for a prewrite or new later-authority stop.
        for receipt in [Receipt::NotStarted, Receipt::ParentAuthorityLost] {
            let (error, prefix, evidence) =
                modeled_failure(receipt, prior).unwrap().into_native_parts();
            assert!(matches!(error, ArchiveRestoreError::Other(_)));
            assert!(prefix.is_none());
            assert!(evidence.is_none());
        }
        let (error, prefix, evidence) = modeled_failure(Receipt::DestinationOccupied, prior)
            .unwrap()
            .into_native_parts();
        assert!(matches!(error, ArchiveRestoreError::DestinationOccupied(_)));
        assert_eq!(prefix, Some(prior));
        assert!(evidence.is_none());

        for (receipt, phase) in [
            (
                Receipt::ChecksumStop,
                ArchiveRestoreStopPhase::ChecksumMismatchBeforeLeaf,
            ),
            (
                Receipt::WriteStop,
                ArchiveRestoreStopPhase::WriteFailedAfterLeafOpened,
            ),
        ] {
            let (error, prefix, evidence) = modeled_failure(receipt, prior)
                .unwrap()
                .into_native_parts();
            assert!(matches!(error, ArchiveRestoreError::Other(_)));
            assert!(prefix.is_none());
            let evidence = evidence.unwrap();
            assert_eq!(evidence.phase(), phase);
            assert_eq!(evidence.completed_prefix(), prior);
        }
        assert!(modeled_failure(Receipt::NoFiles, prior).is_none());
        assert!(modeled_failure(Receipt::SavedUnread, prior).is_none());
    }
}
