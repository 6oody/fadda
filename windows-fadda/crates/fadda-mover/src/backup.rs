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
    let f = File::create(&tmp_path).map_err(|e| format!("تعذّر إنشاء ملف النسخة: {e}"))?;
    let mut w = BufWriter::with_capacity(64 * 1024, f);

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
        let data =
            fs::read(src_path).map_err(|e| format!("تعذّر قراءة {}: {e}", src_path.display()))?;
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
    drop(w);
    fs::rename(&tmp_path, dest_archive_path)
        .map_err(|e| format!("تعذّر تثبيت ملف النسخة النهائي: {e}"))?;

    Ok(BackupOutcome {
        archive_path: dest_archive_path.to_path_buf(),
        files_processed: files.len() as u64,
        total_bytes,
        message_ar: format!(
            "اتحفظت نسخة ملفات محلية غير مشفّرة ({} ملف). فضّي ما بعتهاش لجهاز تاني، ومش بتثبّت برامج.",
            files.len()
        ),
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
        "اتحفظ {entry_count} ملف. بيانات كل ملف طابقت بصمته في الأرشيف قبل الحفظ. الناتج ما اتقراش تاني. الحفظ: {}",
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
            "اتحفظ 2 ملف. بيانات كل ملف طابقت بصمته في الأرشيف قبل الحفظ. الناتج ما اتقراش تاني. الحفظ: fixture-restore"
        );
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
            "اتحفظت نسخة ملفات محلية غير مشفّرة (2 ملف). فضّي ما بعتهاش لجهاز تاني، ومش بتثبّت برامج."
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
