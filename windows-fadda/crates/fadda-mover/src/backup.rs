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

/// Observation of one listing pass only; not proof of an atomic snapshot,
/// a readable directory now, header authenticity, or archive integrity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupListObservation {
    UnknownLegacy,
    DirectoryUnavailable {
        directory: PathBuf,
        kind: io::ErrorKind,
    },
    Enumerated {
        directory: PathBuf,
        accepted_rows: usize,
        nonmatching_entries: u64,
        iterator_errors: u64,
        unread_headers: u64,
        unsupported_versions: u64,
        rejected_headers: u64,
    },
}

impl BackupListObservation {
    pub fn directory(&self) -> Option<&Path> {
        match self {
            Self::UnknownLegacy => None,
            Self::DirectoryUnavailable { directory, .. } | Self::Enumerated { directory, .. } => {
                Some(directory)
            }
        }
    }

    /// A consistency check for presentation, not identity or authority.
    pub fn agrees_with_row_count(&self, count: usize) -> bool {
        match self {
            Self::UnknownLegacy => true,
            Self::DirectoryUnavailable { .. } => count == 0,
            Self::Enumerated { accepted_rows, .. } => *accepted_rows == count,
        }
    }
}

/// Aggregate encoding observation of accepted header labels in one list pass.
/// Not a per-row identity, header authenticity, or restore capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackupHeaderLabelObservation {
    accepted_rows: usize,
    replacement_display_rows: usize,
}

impl BackupHeaderLabelObservation {
    pub fn accepted_rows(self) -> usize {
        self.accepted_rows
    }

    pub fn replacement_display_rows(self) -> usize {
        self.replacement_display_rows
    }
}

/// Same rows and the observation from their existing listing pass.
#[derive(Debug, Clone)]
pub struct BackupListReport {
    rows: Vec<BackupArchiveSummary>,
    observation: BackupListObservation,
    label_observation: Option<BackupHeaderLabelObservation>,
}

impl BackupListReport {
    pub fn legacy(rows: Vec<BackupArchiveSummary>) -> Self {
        Self {
            rows,
            observation: BackupListObservation::UnknownLegacy,
            label_observation: None,
        }
    }

    pub fn into_parts(self) -> (Vec<BackupArchiveSummary>, BackupListObservation) {
        (self.rows, self.observation)
    }

    pub fn into_parts_with_label_observation(
        self,
    ) -> (
        Vec<BackupArchiveSummary>,
        BackupListObservation,
        Option<BackupHeaderLabelObservation>,
    ) {
        (self.rows, self.observation, self.label_observation)
    }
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

/// A handled failure before the current member's write_all call. This is
/// independent of the existing checksum/post-open phases and does not prove
/// absence of a leaf, absence of created directories, or durability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveRestorePreLeafStopPhase {
    MemberInputRejectedBeforeLeaf,
    ParentPreparationFailed,
    LeafOpenFailed,
}

/// Prior write calls that completed before a handled pre-leaf failure.
/// Minted only by the restore implementation; not a destination authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveRestorePreLeafStopEvidence {
    phase: ArchiveRestorePreLeafStopPhase,
    completed: ArchiveRestoreWritePrefix,
}

impl ArchiveRestorePreLeafStopEvidence {
    pub fn phase(self) -> ArchiveRestorePreLeafStopPhase {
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
    preleaf_stop_evidence: Option<ArchiveRestorePreLeafStopEvidence>,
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
            preleaf_stop_evidence: None,
        }
    }

    fn other_with_preleaf_stop_evidence(
        message: String,
        phase: ArchiveRestorePreLeafStopPhase,
        completed: ArchiveRestoreWritePrefix,
    ) -> Self {
        Self {
            error: ArchiveRestoreError::Other(message),
            written_before_stop: None,
            stop_evidence: None,
            preleaf_stop_evidence: Some(ArchiveRestorePreLeafStopEvidence { phase, completed }),
        }
    }

    /// Additive receiver for the handled pre-leaf prefix. The older receiver
    /// retains its exact three-part shape and its original meaning.
    pub fn into_native_parts_with_preleaf(
        self,
    ) -> (
        ArchiveRestoreError,
        Option<ArchiveRestoreWritePrefix>,
        Option<ArchiveRestoreStopEvidence>,
        Option<ArchiveRestorePreLeafStopEvidence>,
    ) {
        (
            self.error,
            self.written_before_stop,
            self.stop_evidence,
            self.preleaf_stop_evidence,
        )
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
            preleaf_stop_evidence: None,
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

/// Lists existing `.faddabak` archives with the legacy rows-only API.
pub fn list_backups(storage: &StorageRoot) -> Vec<BackupArchiveSummary> {
    list_backups_observed(storage).into_parts().0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeaderRejectionKind {
    Unread,
    Unsupported,
    Rejected,
}

#[derive(Debug)]
struct HeaderRejection {
    kind: HeaderRejectionKind,
    message: String,
}

impl HeaderRejection {
    fn new(kind: HeaderRejectionKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    fn unread(message: impl Into<String>) -> Self {
        Self::new(HeaderRejectionKind::Unread, message)
    }
}

#[derive(Debug)]
struct ObservedBackupHeader {
    summary: BackupArchiveSummary,
    replacement_display: bool,
}

enum BackupListEntry {
    Nonmatching,
    IteratorError,
    Header(Result<ObservedBackupHeader, HeaderRejection>),
}

fn collect_backup_list(
    directory: PathBuf,
    entries: impl IntoIterator<Item = BackupListEntry>,
) -> BackupListReport {
    let mut rows = Vec::new();
    let mut replacement_display_rows = 0;
    let mut nonmatching_entries = 0u64;
    let mut iterator_errors = 0u64;
    let mut unread_headers = 0u64;
    let mut unsupported_versions = 0u64;
    let mut rejected_headers = 0u64;
    for entry in entries {
        match entry {
            BackupListEntry::Nonmatching => {
                nonmatching_entries = nonmatching_entries.saturating_add(1);
            }
            BackupListEntry::IteratorError => {
                iterator_errors = iterator_errors.saturating_add(1);
            }
            BackupListEntry::Header(Ok(header)) => {
                replacement_display_rows += usize::from(header.replacement_display);
                rows.push(header.summary);
            }
            BackupListEntry::Header(Err(error)) => {
                let count = match error.kind {
                    HeaderRejectionKind::Unread => &mut unread_headers,
                    HeaderRejectionKind::Unsupported => &mut unsupported_versions,
                    HeaderRejectionKind::Rejected => &mut rejected_headers,
                };
                *count = (*count).saturating_add(1);
            }
        }
    }
    // Preserve the exact legacy sort and tie order.
    rows.sort_by_key(|row| std::cmp::Reverse(row.created_unix));
    let accepted_rows = rows.len();
    BackupListReport {
        rows,
        observation: BackupListObservation::Enumerated {
            directory,
            accepted_rows,
            nonmatching_entries,
            iterator_errors,
            unread_headers,
            unsupported_versions,
            rejected_headers,
        },
        label_observation: Some(BackupHeaderLabelObservation {
            accepted_rows,
            replacement_display_rows,
        }),
    }
}

/// One existing directory traversal and header inspection per matching entry.
/// No additional traversal, metadata probe, retry, or payload read.
pub fn list_backups_observed(storage: &StorageRoot) -> BackupListReport {
    let directory = backups_dir(storage);
    match fs::read_dir(&directory) {
        Err(error) => BackupListReport {
            rows: Vec::new(),
            observation: BackupListObservation::DirectoryUnavailable {
                directory,
                kind: error.kind(),
            },
            label_observation: None,
        },
        Ok(rd) => collect_backup_list(
            directory,
            rd.map(|entry| match entry {
                Err(_) => BackupListEntry::IteratorError,
                Ok(entry) => {
                    let path = entry.path();
                    if path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("faddabak"))
                    {
                        BackupListEntry::Header(inspect_backup_archive_observed(&path))
                    } else {
                        BackupListEntry::Nonmatching
                    }
                }
            }),
        ),
    }
}

/// Reads only the header of a `.faddabak` file without scanning payload bytes.
pub fn inspect_backup_archive(archive_path: &Path) -> Result<BackupArchiveSummary, String> {
    inspect_backup_archive_observed(archive_path)
        .map(|header| header.summary)
        .map_err(|failure| failure.message)
}

fn inspect_backup_archive_observed(
    archive_path: &Path,
) -> Result<ObservedBackupHeader, HeaderRejection> {
    let meta = fs::metadata(archive_path)
        .map_err(|e| HeaderRejection::unread(format!("تعذّر قراءة ملف النسخة: {e}")))?;
    let mut f = File::open(archive_path)
        .map_err(|e| HeaderRejection::unread(format!("تعذّر فتح ملف النسخة: {e}")))?;
    read_backup_header(&mut f, archive_path, meta.len())
}

/// Existing header reads, split out for in-memory evidence. Keep legacy
/// acceptance, error wording and read order exactly as before.
fn read_backup_header(
    f: &mut impl Read,
    archive_path: &Path,
    archive_bytes: u64,
) -> Result<ObservedBackupHeader, HeaderRejection> {
    let mut magic = [0u8; 8];
    f.read_exact(&mut magic)
        .map_err(|_| HeaderRejection::unread("ملف النسخة الاحتياطية غير مكتمل"))?;
    if &magic != BACKUP_MAGIC {
        return Err(HeaderRejection::new(
            HeaderRejectionKind::Rejected,
            "هذا الملف ليس نسخة احتياطية صالحة من فضّي (.faddabak)",
        ));
    }
    let ver = read_u32(f).map_err(HeaderRejection::unread)?;
    if ver != BACKUP_VERSION {
        return Err(HeaderRejection::new(
            HeaderRejectionKind::Unsupported,
            format!("إصدار نسخة غير مدعوم: {ver}"),
        ));
    }
    let created_unix = read_u64(f).map_err(HeaderRejection::unread)?;
    let label_len = read_u32(f).map_err(HeaderRejection::unread)? as usize;
    if label_len > 4096 {
        return Err(HeaderRejection::new(
            HeaderRejectionKind::Rejected,
            "ترويسة ملف النسخة تالفة",
        ));
    }
    let mut label_buf = vec![0u8; label_len];
    f.read_exact(&mut label_buf)
        .map_err(|_| HeaderRejection::unread("تعذّر قراءة اسم النسخة"))?;
    let label = String::from_utf8_lossy(&label_buf);
    // The existing conversion borrows valid UTF-8 (including literal U+FFFD)
    // and owns a replacement display only for invalid UTF-8.
    let replacement_display = matches!(&label, std::borrow::Cow::Owned(_));
    let label = label.into_owned();
    let entry_count = read_u64(f).map_err(HeaderRejection::unread)?;
    Ok(ObservedBackupHeader {
        summary: BackupArchiveSummary {
            archive_path: archive_path.to_path_buf(),
            label,
            created_unix,
            entry_count,
            archive_bytes,
        },
        replacement_display,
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

/// Counts from completed ordinary-file observation only, not unique paths,
/// target contents, all reparse points, or an exhaustive filesystem census.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct ArchiveSourceOmissionObservation {
    roots_without_members: usize,
    skipped_symlink_entries: usize,
    skipped_other_entries: usize,
}

impl ArchiveSourceOmissionObservation {
    fn note_completed_root(&mut self, before: usize, after: usize) {
        if before == after {
            self.roots_without_members = self.roots_without_members.saturating_add(1);
        }
    }

    fn note_skipped_symlink(&mut self) {
        self.skipped_symlink_entries = self.skipped_symlink_entries.saturating_add(1);
    }

    fn note_skipped_other(&mut self) {
        self.skipped_other_entries = self.skipped_other_entries.saturating_add(1);
    }
}

fn archive_creation_receipt_with_omissions(
    files: usize,
    retained_alias: bool,
    observation: ArchiveSourceOmissionObservation,
) -> String {
    let mut message = archive_creation_receipt(files, retained_alias);
    for (label, count) in [
        (
            "مصادر لم تسجّل ملفات عادية",
            observation.roots_without_members,
        ),
        (
            "روابط رمزية مرصودة لم تُضمّ",
            observation.skipped_symlink_entries,
        ),
        (
            "عناصر أخرى مرصودة غير عادية لم تُضمّ",
            observation.skipped_other_entries,
        ),
    ] {
        if count > 0 {
            message.push('\n');
            message.push_str(&format!("{label}: {count}."));
        }
    }
    message
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchiveSourceWalkPhase {
    Metadata,
    OpenDirectory,
    DirectoryEntry,
    MemberText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ArchiveSourceWalkFailure {
    phase: ArchiveSourceWalkPhase,
    kind: io::ErrorKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchiveSourcePreflightFailure {
    Observation {
        source_index: usize,
        error: ArchiveSourceWalkFailure,
    },
    NoEligibleFiles,
}

const ARCHIVE_NO_ELIGIBLE_FILES_AR: &str =
    "مفيش ملفات عادية في المصادر اللي اتحصرت. إنشاء النسخة ما بدأش.";

fn archive_source_observation<T>(
    phase: ArchiveSourceWalkPhase,
    result: io::Result<T>,
) -> Result<T, ArchiveSourceWalkFailure> {
    result.map_err(|error| ArchiveSourceWalkFailure {
        phase,
        kind: error.kind(),
    })
}

/// Propagate errors even when they arrive after earlier successful entries.
fn visit_archive_source_entries<T>(
    entries: impl IntoIterator<Item = io::Result<T>>,
    mut visit: impl FnMut(T) -> Result<(), ArchiveSourceWalkFailure>,
) -> Result<(), ArchiveSourceWalkFailure> {
    for entry in entries {
        visit(archive_source_observation(
            ArchiveSourceWalkPhase::DirectoryEntry,
            entry,
        )?)?;
    }
    Ok(())
}

/// Give the writer a plan only after every explicitly supplied root completed
/// its ordinary-file observation. An error consumes the partial in-memory list.
fn collect_archive_source_plan<S, T>(
    sources: &[S],
    mut collect: impl FnMut(&S, &mut Vec<T>) -> Result<(), ArchiveSourceWalkFailure>,
) -> Result<Vec<T>, ArchiveSourcePreflightFailure> {
    let mut files = Vec::new();
    for (source_index, source) in sources.iter().enumerate() {
        collect(source, &mut files).map_err(|error| {
            ArchiveSourcePreflightFailure::Observation {
                source_index,
                error,
            }
        })?;
    }
    if files.is_empty() {
        Err(ArchiveSourcePreflightFailure::NoEligibleFiles)
    } else {
        Ok(files)
    }
}

/// A failed or empty plan returns no omission observation for a success
/// receipt. Count only roots whose existing collector completed.
fn collect_archive_source_plan_with_omissions<S, T>(
    sources: &[S],
    mut collect: impl FnMut(
        &S,
        &mut Vec<T>,
        &mut ArchiveSourceOmissionObservation,
    ) -> Result<(), ArchiveSourceWalkFailure>,
) -> Result<(Vec<T>, ArchiveSourceOmissionObservation), ArchiveSourcePreflightFailure> {
    let mut observation = ArchiveSourceOmissionObservation::default();
    let files = collect_archive_source_plan(sources, |source, files| {
        let before = files.len();
        collect(source, files, &mut observation)?;
        observation.note_completed_root(before, files.len());
        Ok(())
    })?;
    Ok((files, observation))
}

fn archive_source_stop_message(
    tag: &str,
    source_number: usize,
    failure: ArchiveSourceWalkFailure,
) -> String {
    let source = match tag {
        "documents" => "المستندات",
        "desktop" => "سطح المكتب",
        "pictures" => "الصور",
        _ => "المصدر المحدد",
    };
    let step = match failure.phase {
        ArchiveSourceWalkPhase::Metadata => "تعذّرت قراءة بيانات ملف أو مجلد",
        ArchiveSourceWalkPhase::OpenDirectory => "تعذّر فتح مجلد للحصر",
        ArchiveSourceWalkPhase::DirectoryEntry => "تعذّرت قراءة عنصر أثناء الحصر",
        ArchiveSourceWalkPhase::MemberText => "تعذّر تمثيل مسار ملف في النسخة من غير تغيير اسمه",
    };
    let reason = match (failure.phase, failure.kind) {
        (ArchiveSourceWalkPhase::MemberText, _) => "صيغة الاسم أو المسار مش مدعومة",
        (_, io::ErrorKind::NotFound) => "المسار مش موجود وقت الحصر",
        (_, io::ErrorKind::PermissionDenied) => "الصلاحيات ما سمحتش بالقراءة",
        _ => "القراءة ما اكتملتش",
    };
    format!(
        "حصر ملفات {source} (المصدر رقم {source_number}) ما اكتملش.\n{step}: {reason}.\nإنشاء النسخة ما بدأش."
    )
}

// Match the existing v1 header and member readers' UTF-8 byte limits.
// This is a serialization check, not validation of Windows path identity.
const ARCHIVE_V1_SERIALIZED_TEXT_LIMIT: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchiveSerializationLengthFailure {
    Label { bytes: usize },
    Member { ordinal: usize, bytes: usize },
}

impl ArchiveSerializationLengthFailure {
    fn into_message_ar(self) -> String {
        match self {
            Self::Label { bytes } => format!(
                "اسم النسخة أطول من الحد.\n{bytes} بايت؛ الحد {ARCHIVE_V1_SERIALIZED_TEXT_LIMIT} بايت.\nإنشاء النسخة ما بدأش."
            ),
            Self::Member { ordinal, bytes: 0 } => format!(
                "مسار الملف رقم {ordinal} فارغ.\nإنشاء النسخة ما بدأش."
            ),
            Self::Member { ordinal, bytes } => format!(
                "مسار الملف رقم {ordinal} أطول من الحد.\n{bytes} بايت؛ الحد {ARCHIVE_V1_SERIALIZED_TEXT_LIMIT} بايت.\nإنشاء النسخة ما بدأش."
            ),
        }
    }
}

/// Reject a plan the current v1 reader cannot consume by length. Inspect only
/// the already-collected strings; no source payload, path probe, truncation,
/// renaming, or claim of complete path/format compatibility.
fn validate_archive_serialization_lengths<'a>(
    label: &str,
    rel_paths: impl IntoIterator<Item = &'a str>,
) -> Result<(), ArchiveSerializationLengthFailure> {
    let bytes = label.len();
    if bytes > ARCHIVE_V1_SERIALIZED_TEXT_LIMIT {
        return Err(ArchiveSerializationLengthFailure::Label { bytes });
    }
    for (index, rel_path) in rel_paths.into_iter().enumerate() {
        let bytes = rel_path.len();
        if !(1..=ARCHIVE_V1_SERIALIZED_TEXT_LIMIT).contains(&bytes) {
            return Err(ArchiveSerializationLengthFailure::Member {
                ordinal: index + 1,
                bytes,
            });
        }
    }
    Ok(())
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

    // Complete the ordinary-file observation of every supplied root before
    // creating a directory or temporary archive. Never publish a partial plan.
    let (files, omissions) = collect_archive_source_plan_with_omissions(
        sources,
        |(root_tag, src), files, observation| {
            collect_files_recursive(src, src, root_tag, files, observation)
        },
    )
    .map_err(|failure| match failure {
        ArchiveSourcePreflightFailure::Observation {
            source_index,
            error,
        } => archive_source_stop_message(&sources[source_index].0, source_index + 1, error),
        ArchiveSourcePreflightFailure::NoEligibleFiles => ARCHIVE_NO_ELIGIBLE_FILES_AR.to_owned(),
    })?;

    // The source observation succeeded. Refuse any reader-incompatible byte
    // length before a destination/stage mutation or source payload read.
    validate_archive_serialization_lengths(
        label,
        files.iter().map(|(rel_path, _, _)| rel_path.as_str()),
    )
    .map_err(ArchiveSerializationLengthFailure::into_message_ar)?;

    // Apply the same ordinary-Windows member text contract as Restore.
    // The completed plan and its strings are already in memory.
    validate_archive_member_lexical_plan(files.iter().map(|(rel_path, _, _)| rel_path.as_str()))
        .map_err(ArchiveMemberLexicalPlanFailure::into_message_ar)?;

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
        message_ar: archive_creation_receipt_with_omissions(files.len(), retained_alias, omissions),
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
        let RestoreArchiveMember {
            rel,
            safe_rel,
            file_len,
            data,
        } = read_restore_archive_member(&mut r, completed)?;

        let target = dest_dir.join(&safe_rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| archive_restore_parent_setup_failure(e, completed))?;
        }
        // The kernel must decide whether the leaf is new; do not check existence
        // and then open it in a mode that can truncate an existing file.
        let mut output = File::create_new(&target)
            .map_err(|e| archive_restore_leaf_open_failure(&rel, e, completed))?;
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

struct RestoreArchiveMember {
    rel: String,
    safe_rel: PathBuf,
    file_len: u64,
    data: Vec<u8>,
}

/// Existing current-member reads and validations with counted prior writes.
/// No filesystem operation here. Keep checksum failure's established phase,
/// exact messages, and read order; a handled error cannot enter leaf creation.
fn read_restore_archive_member(
    r: &mut impl Read,
    completed: ArchiveRestoreWritePrefix,
) -> Result<RestoreArchiveMember, ArchiveRestoreWriteFailure> {
    let failed = |message| {
        ArchiveRestoreWriteFailure::other_with_preleaf_stop_evidence(
            message,
            ArchiveRestorePreLeafStopPhase::MemberInputRejectedBeforeLeaf,
            completed,
        )
    };
    let rel_len = read_u32(r).map_err(failed)? as usize;
    if rel_len == 0 || rel_len > 4096 {
        return Err(failed("مسار غير صالح داخل النسخة".into()));
    }
    let mut rel_b = vec![0u8; rel_len];
    r.read_exact(&mut rel_b)
        .map_err(|_| failed("نهاية غير متوقعة للملف".into()))?;
    // The v1 member name is UTF-8, not a lossy filename suggestion.
    // Refuse invalid bytes before interpreting a destination name.
    let rel = String::from_utf8(rel_b)
        .map_err(|_| failed("ترميز مسار الملف غير صالح داخل النسخة".into()))?;
    let safe_rel = sanitize_relative_path(&rel).map_err(failed)?;

    let file_len = read_u64(r).map_err(failed)?;
    let mut hash_b = [0u8; 64];
    r.read_exact(&mut hash_b)
        .map_err(|_| failed("تعذّر قراءة بصمة SHA-256".into()))?;
    let expected_hash = String::from_utf8_lossy(&hash_b).into_owned();

    let mut data = vec![0u8; file_len as usize];
    r.read_exact(&mut data)
        .map_err(|_| failed(format!("بيانات ناقصة للملف {rel}")))?;

    let actual_hash = sha256_hex(&data);
    if actual_hash != expected_hash {
        return Err(ArchiveRestoreWriteFailure::other_with_stop_evidence(
            format!("فشل التحقق من سلامة الملف {rel} (SHA-256 غير مطابق)"),
            ArchiveRestoreStopPhase::ChecksumMismatchBeforeLeaf,
            completed,
        ));
    }
    Ok(RestoreArchiveMember {
        rel,
        safe_rel,
        file_len,
        data,
    })
}

/// Directory creation may already have created ancestors before failing.
/// Preserve the backend error and count only prior completed write calls.
fn archive_restore_parent_setup_failure(
    e: io::Error,
    completed: ArchiveRestoreWritePrefix,
) -> ArchiveRestoreWriteFailure {
    ArchiveRestoreWriteFailure::other_with_preleaf_stop_evidence(
        format!("تعذّر إنشاء مجلد فرعي: {e}"),
        ArchiveRestorePreLeafStopPhase::ParentPreparationFailed,
        completed,
    )
}

/// Pure mapping of the existing create-new error; no existence check/retry.
/// Collision leaves and other open failures retain their original wording.
fn archive_restore_leaf_open_failure(
    rel: &str,
    e: io::Error,
    completed: ArchiveRestoreWritePrefix,
) -> ArchiveRestoreWriteFailure {
    if e.kind() == io::ErrorKind::AlreadyExists {
        // Earlier iterations reached write_all(Ok). The refused leaf and
        // later entries have not been written in this attempt.
        ArchiveRestoreWriteFailure {
            error: ArchiveRestoreError::DestinationOccupied(format!("توقفت الاستعادة: المسار {rel} موجود بالفعل ولم يُستبدل. قد تكون ملفات حُفظت قبله. راجع مجلد الاستعادة الحالي.")),
            written_before_stop: Some(completed),
            stop_evidence: None,
            preleaf_stop_evidence: None,
        }
    } else {
        ArchiveRestoreWriteFailure::other_with_preleaf_stop_evidence(
            format!("تعذّر إنشاء ملف لاستخراج {rel}: {e}"),
            ArchiveRestorePreLeafStopPhase::LeafOpenFailed,
            completed,
        )
    }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchiveMemberLexicalFailure {
    ExistingSyntax,
    UnsupportedWindowsComponent,
}

const ARCHIVE_UNSUPPORTED_MEMBER_COMPONENT_AR: &str =
    "مسار الملف يحتوي اسم ملف أو مجلد غير مدعوم في ويندوز داخل النسخة";

/// Check documented ordinary Windows filename restrictions without trimming,
/// replacing, or claiming that other names are valid on a particular volume.
/// This is only a lexical v1 member contract, not path identity.
fn archive_windows_component_supported(seg: &str) -> bool {
    if seg.starts_with(' ')
        || seg.ends_with(' ')
        || seg.ends_with('.')
        || seg
            .chars()
            .any(|c| c <= '\u{1f}' || matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return false;
    }
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "COM¹", "COM²", "COM³", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7",
        "LPT8", "LPT9", "LPT¹", "LPT²", "LPT³",
    ];
    let stem = seg.split('.').next().unwrap_or_default();
    !RESERVED
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
}

fn validate_archive_member_lexical(rel: &str) -> Result<(), ArchiveMemberLexicalFailure> {
    // Preserve the existing syntax check and its error precedence even when a
    // different component in the same member is newly unsupported.
    if rel
        .split(['/', '\\'])
        .any(|seg| seg.is_empty() || seg == "." || seg == ".." || seg.contains(':'))
    {
        return Err(ArchiveMemberLexicalFailure::ExistingSyntax);
    }
    if rel
        .split(['/', '\\'])
        .any(|seg| !archive_windows_component_supported(seg))
    {
        return Err(ArchiveMemberLexicalFailure::UnsupportedWindowsComponent);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ArchiveMemberLexicalPlanFailure {
    ordinal: usize,
    reason: ArchiveMemberLexicalFailure,
}

impl ArchiveMemberLexicalPlanFailure {
    fn into_message_ar(self) -> String {
        let ordinal = self.ordinal;
        match self.reason {
            ArchiveMemberLexicalFailure::ExistingSyntax => format!(
                "مسار الملف رقم {ordinal} غير صالح داخل النسخة.\nإنشاء النسخة ما بدأش."
            ),
            ArchiveMemberLexicalFailure::UnsupportedWindowsComponent => format!(
                "مسار الملف رقم {ordinal} يحتوي اسم ملف أو مجلد غير مدعوم في ويندوز.\nإنشاء النسخة ما بدأش."
            ),
        }
    }
}

/// Check only the completed plan's already serialized strings.
fn validate_archive_member_lexical_plan<'a>(
    rel_paths: impl IntoIterator<Item = &'a str>,
) -> Result<(), ArchiveMemberLexicalPlanFailure> {
    for (index, rel) in rel_paths.into_iter().enumerate() {
        validate_archive_member_lexical(rel).map_err(|reason| ArchiveMemberLexicalPlanFailure {
            ordinal: index + 1,
            reason,
        })?;
    }
    Ok(())
}

fn sanitize_relative_path(rel: &str) -> Result<PathBuf, String> {
    match validate_archive_member_lexical(rel) {
        Ok(()) => {}
        Err(ArchiveMemberLexicalFailure::ExistingSyntax) => {
            return Err(format!("مسار غير آمن داخل النسخة: {rel}"));
        }
        Err(ArchiveMemberLexicalFailure::UnsupportedWindowsComponent) => {
            return Err(ARCHIVE_UNSUPPORTED_MEMBER_COMPONENT_AR.into());
        }
    }
    let mut out = PathBuf::new();
    for seg in rel.split(['/', '\\']) {
        out.push(seg);
    }
    if out.as_os_str().is_empty() {
        return Err("مسار فارغ داخل النسخة".into());
    }
    Ok(out)
}

/// Serialize only an already-observed member path, without replacing an
/// unrepresentable name or inventing a basename. This is not path identity
/// or authorization, and it does not inspect the filesystem.
fn archive_member_serialized_text(
    base: &Path,
    cur: &Path,
    root_tag: &str,
) -> Result<String, ArchiveSourceWalkFailure> {
    let rejected = ArchiveSourceWalkFailure {
        phase: ArchiveSourceWalkPhase::MemberText,
        kind: io::ErrorKind::InvalidData,
    };
    let relative = cur.strip_prefix(base).map_err(|_| rejected)?;
    if relative.as_os_str().is_empty() {
        // The explicitly supplied source can itself be an ordinary file.
        let name = cur
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .ok_or(rejected)?;
        return Ok(format!("{root_tag}/{name}"));
    }
    let rel = relative.to_str().ok_or(rejected)?;
    Ok(format!("{root_tag}/{}", rel.replace('\\', "/")))
}

fn collect_files_recursive(
    base: &Path,
    cur: &Path,
    root_tag: &str,
    out: &mut Vec<(String, PathBuf, u64)>,
    observation: &mut ArchiveSourceOmissionObservation,
) -> Result<(), ArchiveSourceWalkFailure> {
    let meta =
        archive_source_observation(ArchiveSourceWalkPhase::Metadata, fs::symlink_metadata(cur))?;
    if meta.file_type().is_symlink() {
        observation.note_skipped_symlink();
        return Ok(());
    }
    if meta.is_file() {
        let entry_rel = archive_member_serialized_text(base, cur, root_tag)?;
        out.push((entry_rel, cur.to_path_buf(), meta.len()));
        return Ok(());
    }
    if meta.is_dir() {
        let rd =
            archive_source_observation(ArchiveSourceWalkPhase::OpenDirectory, fs::read_dir(cur))?;
        visit_archive_source_entries(rd, |entry| {
            collect_files_recursive(base, &entry.path(), root_tag, out, observation)
        })?;
    } else {
        observation.note_skipped_other();
    }
    Ok(())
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
    fn archive_list_header_categories_preserve_existing_messages_and_read_boundary() {
        let header = |version: u32, declared_label_len: u32, label: &[u8]| {
            let mut bytes = BACKUP_MAGIC.to_vec();
            bytes.extend(version.to_le_bytes());
            bytes.extend(12u64.to_le_bytes());
            bytes.extend(declared_label_len.to_le_bytes());
            bytes.extend(label);
            bytes.extend(3u64.to_le_bytes());
            bytes
        };
        let path = Path::new("synthetic.faddabak");
        let parse = |bytes: &[u8]| read_backup_header(&mut io::Cursor::new(bytes), path, 777);
        let exact = header(BACKUP_VERSION, 2, &[0xff, b'a']);
        let mut trailing = exact.clone();
        trailing.extend(b"unread synthetic payload");
        let mut reader = io::Cursor::new(trailing.as_slice());
        let observed = read_backup_header(&mut reader, path, 777).unwrap();
        assert!(observed.replacement_display);
        let row = observed.summary;
        assert_eq!(reader.position(), exact.len() as u64);
        assert_eq!(
            row.label,
            String::from_utf8_lossy(&[0xff, b'a']).into_owned()
        );
        assert_eq!(
            (row.created_unix, row.entry_count, row.archive_bytes),
            (12, 3, 777)
        );
        let empty = parse(&header(BACKUP_VERSION, 0, &[])).unwrap();
        assert_eq!(empty.summary.label, "");
        assert!(!empty.replacement_display);

        let short = parse(b"x").unwrap_err();
        assert_eq!(short.kind, HeaderRejectionKind::Unread);
        assert_eq!(short.message, "ملف النسخة الاحتياطية غير مكتمل");
        let wrong = parse(b"NOTFDBAK").unwrap_err();
        assert_eq!(wrong.kind, HeaderRejectionKind::Rejected);
        assert_eq!(
            wrong.message,
            "هذا الملف ليس نسخة احتياطية صالحة من فضّي (.faddabak)"
        );
        let missing_version = parse(BACKUP_MAGIC).unwrap_err();
        assert_eq!(missing_version.kind, HeaderRejectionKind::Unread);
        assert_eq!(
            missing_version.message,
            read_u32(&mut io::Cursor::new(&[] as &[u8])).unwrap_err()
        );
        let unsupported = parse(&header(9, 0, &[])).unwrap_err();
        assert_eq!(unsupported.kind, HeaderRejectionKind::Unsupported);
        assert_eq!(unsupported.message, "إصدار نسخة غير مدعوم: 9");
        let long = parse(&header(BACKUP_VERSION, 4097, &[])).unwrap_err();
        assert_eq!(long.kind, HeaderRejectionKind::Rejected);
        assert_eq!(long.message, "ترويسة ملف النسخة تالفة");
        let truncated_label = parse(&header(BACKUP_VERSION, 20, b"x")).unwrap_err();
        assert_eq!(truncated_label.kind, HeaderRejectionKind::Unread);
        assert_eq!(truncated_label.message, "تعذّر قراءة اسم النسخة");
        let missing_count = parse(&exact[..exact.len() - 8]).unwrap_err();
        assert_eq!(missing_count.kind, HeaderRejectionKind::Unread);
        assert_eq!(
            missing_count.message,
            read_u64(&mut io::Cursor::new(&[] as &[u8])).unwrap_err()
        );
    }

    #[test]
    fn archive_header_label_observation_distinguishes_replacements_from_literal_unicode() {
        let header = |label: &[u8], include_count: bool| {
            let mut bytes = BACKUP_MAGIC.to_vec();
            bytes.extend(BACKUP_VERSION.to_le_bytes());
            bytes.extend(12u64.to_le_bytes());
            bytes.extend((label.len() as u32).to_le_bytes());
            bytes.extend(label);
            if include_count {
                bytes.extend(3u64.to_le_bytes());
            }
            bytes
        };
        let parse = |name: &str, label: &[u8], complete: bool| {
            let bytes = header(label, complete);
            let mut reader = io::Cursor::new(bytes.as_slice());
            let parsed = read_backup_header(&mut reader, Path::new(name), 777);
            if complete {
                assert_eq!(reader.position(), bytes.len() as u64);
            }
            parsed
        };
        let invalid = parse("first-tie", &[0xff, b'a'], true).unwrap();
        let literal = parse("second-tie", "�a".as_bytes(), true).unwrap();
        assert_eq!(invalid.summary.label, literal.summary.label);
        assert!(invalid.replacement_display);
        assert!(!literal.replacement_display);

        let mut entries = vec![
            BackupListEntry::Header(Ok(invalid)),
            BackupListEntry::Header(Ok(literal)),
            BackupListEntry::Header(parse("unread", &[0xff], false)),
        ];
        for (name, label) in [("arabic", "نسخة"), ("emoji", "😀"), ("empty", "")] {
            let row = parse(name, label.as_bytes(), true).unwrap();
            assert_eq!(row.summary.label, label);
            assert!(!row.replacement_display);
            entries.push(BackupListEntry::Header(Ok(row)));
        }
        let directory = PathBuf::from("synthetic-search");
        let (rows, observation, labels) =
            collect_backup_list(directory.clone(), entries).into_parts_with_label_observation();
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].archive_path, Path::new("first-tie"));
        assert_eq!(rows[1].archive_path, Path::new("second-tie"));
        let labels = labels.unwrap();
        assert_eq!(labels.accepted_rows(), 5);
        assert_eq!(labels.replacement_display_rows(), 1);
        assert!(matches!(
            observation,
            BackupListObservation::Enumerated {
                accepted_rows: 5,
                unread_headers: 1,
                ..
            }
        ));
        let (legacy_rows, legacy_observation, legacy_labels) =
            BackupListReport::legacy(rows).into_parts_with_label_observation();
        assert_eq!(legacy_rows.len(), 5);
        assert_eq!(legacy_observation, BackupListObservation::UnknownLegacy);
        assert!(legacy_labels.is_none());

        let (_, _, empty_labels) =
            collect_backup_list(directory, []).into_parts_with_label_observation();
        let empty_labels = empty_labels.unwrap();
        assert_eq!(empty_labels.accepted_rows(), 0);
        assert_eq!(empty_labels.replacement_display_rows(), 0);
    }

    #[test]
    fn archive_list_observation_keeps_sort_ties_rows_and_skip_categories_independent() {
        let dir = PathBuf::from("synthetic-search");
        let row = |name: &str, created_unix| ObservedBackupHeader {
            summary: BackupArchiveSummary {
                archive_path: PathBuf::from(name),
                label: name.into(),
                created_unix,
                entry_count: 1,
                archive_bytes: 2,
            },
            replacement_display: false,
        };
        let failure =
            |kind| BackupListEntry::Header(Err(HeaderRejection::new(kind, "synthetic message")));
        let entries = [
            BackupListEntry::Header(Ok(row("first-tie", 2))),
            BackupListEntry::Nonmatching,
            BackupListEntry::IteratorError,
            failure(HeaderRejectionKind::Unread),
            BackupListEntry::Header(Ok(row("newer", 3))),
            failure(HeaderRejectionKind::Unsupported),
            BackupListEntry::Header(Ok(row("second-tie", 2))),
            failure(HeaderRejectionKind::Rejected),
            BackupListEntry::Nonmatching,
        ];
        let (rows, observation) = collect_backup_list(dir.clone(), entries).into_parts();
        assert_eq!(
            rows.iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            ["newer", "first-tie", "second-tie"]
        );
        assert_eq!(
            observation,
            BackupListObservation::Enumerated {
                directory: dir.clone(),
                accepted_rows: 3,
                nonmatching_entries: 2,
                iterator_errors: 1,
                unread_headers: 1,
                unsupported_versions: 1,
                rejected_headers: 1,
            }
        );
        assert!(observation.agrees_with_row_count(3));
        assert!(!observation.agrees_with_row_count(0));
        let (legacy, unknown) = BackupListReport::legacy(rows).into_parts();
        assert_eq!(legacy.len(), 3);
        assert_eq!(unknown, BackupListObservation::UnknownLegacy);

        let (empty, observed_empty) = collect_backup_list(dir.clone(), []).into_parts();
        assert!(empty.is_empty());
        assert_eq!(
            observed_empty,
            BackupListObservation::Enumerated {
                directory: dir.clone(),
                accepted_rows: 0,
                nonmatching_entries: 0,
                iterator_errors: 0,
                unread_headers: 0,
                unsupported_versions: 0,
                rejected_headers: 0,
            }
        );
        for kind in [io::ErrorKind::NotFound, io::ErrorKind::PermissionDenied] {
            let failed = BackupListObservation::DirectoryUnavailable {
                directory: dir.clone(),
                kind,
            };
            assert_ne!(failed, observed_empty);
            assert!(failed.agrees_with_row_count(0));
            assert!(!failed.agrees_with_row_count(1));
        }
    }

    #[test]
    fn archive_restore_member_preleaf_errors_keep_count_and_legacy_text() {
        let rel = b"Selected/file.bin";
        let mut name = (rel.len() as u32).to_le_bytes().to_vec();
        name.extend(rel);
        let mut metadata = name.clone();
        metadata.extend(3u64.to_le_bytes());
        let mut complete_header = metadata.clone();
        complete_header.extend(sha256_hex(b"abc").as_bytes());
        let mut truncated_payload = complete_header.clone();
        truncated_payload.extend(b"a");

        let invalid_name = [1u32.to_le_bytes().as_slice(), b"."].concat();
        let short_name = [3u32.to_le_bytes().as_slice(), b"x"].concat();
        let short_header = [metadata.as_slice(), b"short"].concat();
        let read_u32_error = read_u32(&mut io::Cursor::new(&[] as &[u8])).unwrap_err();
        let read_u64_error = read_u64(&mut io::Cursor::new(&[] as &[u8])).unwrap_err();
        let cases = [
            (vec![], read_u32_error),
            (
                0u32.to_le_bytes().to_vec(),
                "مسار غير صالح داخل النسخة".into(),
            ),
            (
                4097u32.to_le_bytes().to_vec(),
                "مسار غير صالح داخل النسخة".into(),
            ),
            (short_name, "نهاية غير متوقعة للملف".into()),
            (invalid_name, sanitize_relative_path(".").unwrap_err()),
            (name, read_u64_error),
            (short_header, "تعذّر قراءة بصمة SHA-256".into()),
            (
                truncated_payload,
                "بيانات ناقصة للملف Selected/file.bin".into(),
            ),
        ];
        for (files_written, logical_bytes) in [(0, 0), (1, 0), (2, 19)] {
            let completed = ArchiveRestoreWritePrefix {
                files_written,
                logical_bytes,
            };
            for (bytes, expected) in &cases {
                let fail = || {
                    read_restore_archive_member(&mut io::Cursor::new(bytes), completed)
                        .err()
                        .expect("fabricated handled current member error")
                };
                let (error, old_prefix, old_stop, new_stop) =
                    fail().into_native_parts_with_preleaf();
                assert!(matches!(
                    error,
                    ArchiveRestoreError::Other(message) if message == *expected
                ));
                assert_eq!(old_prefix, None);
                assert_eq!(old_stop, None);
                let evidence = new_stop.unwrap();
                assert_eq!(
                    evidence.phase(),
                    ArchiveRestorePreLeafStopPhase::MemberInputRejectedBeforeLeaf
                );
                assert_eq!(evidence.completed_prefix(), completed);

                // Existing library consumption remains rows/receipt-compatible:
                // these previously generic errors still have no old evidence.
                let (legacy_error, prefix, stop) = fail().into_native_parts();
                assert_eq!(legacy_error.into_message_ar(), *expected);
                assert_eq!((prefix, stop), (None, None));
                let (legacy_error, prefix) = fail().into_parts();
                assert_eq!(legacy_error.into_message_ar(), *expected);
                assert_eq!(prefix, None);
                assert_eq!(fail().into_error().into_message_ar(), *expected);
            }
        }

        let completed = ArchiveRestoreWritePrefix {
            files_written: 1,
            logical_bytes: 7,
        };
        let mut good = complete_header.clone();
        good.extend(b"abc");
        let member_boundary = good.len() as u64;
        good.extend(b"next synthetic member");
        let mut reader = io::Cursor::new(good);
        let member = read_restore_archive_member(&mut reader, completed).unwrap();
        assert_eq!(reader.position(), member_boundary);
        assert_eq!(member.data, b"abc");
        assert_eq!(member.file_len, 3);
        assert_eq!(member.rel, "Selected/file.bin");

        let mut wrong = complete_header;
        wrong.extend(b"xyz");
        let (error, prefix, old, extra) =
            read_restore_archive_member(&mut io::Cursor::new(wrong), completed)
                .err()
                .unwrap()
                .into_native_parts_with_preleaf();
        assert_eq!(
            error.into_message_ar(),
            "فشل التحقق من سلامة الملف Selected/file.bin (SHA-256 غير مطابق)"
        );
        assert_eq!(prefix, None);
        assert_eq!(extra, None);
        let old = old.unwrap();
        assert_eq!(
            old.phase(),
            ArchiveRestoreStopPhase::ChecksumMismatchBeforeLeaf
        );
        assert_eq!(old.completed_prefix(), completed);
    }

    #[test]
    fn archive_restore_rejects_malformed_utf8_member_before_payload_with_counted_prefix() {
        let names: [&[u8]; 4] = [
            b"Selected/\xff.bin",
            b"Selected/\xc0\xaf.bin",
            b"Selected/\xed\xa0\x80.bin",
            b"Selected/\xe2\x82",
        ];
        let expected = "ترميز مسار الملف غير صالح داخل النسخة";
        for name in names {
            let mut bytes = (name.len() as u32).to_le_bytes().to_vec();
            bytes.extend(name);
            let name_boundary = bytes.len() as u64;
            // Complete valid payload hash and bytes are deliberately present.
            // Refusal must not depend on a later checksum or read failure.
            bytes.extend(3u64.to_le_bytes());
            bytes.extend(sha256_hex(b"abc").as_bytes());
            bytes.extend(b"abc");
            for (files_written, logical_bytes) in [(0, 0), (1, 0), (2, 19)] {
                let completed = ArchiveRestoreWritePrefix {
                    files_written,
                    logical_bytes,
                };
                let fail = || {
                    let mut reader = io::Cursor::new(bytes.as_slice());
                    let failure = read_restore_archive_member(&mut reader, completed)
                        .err()
                        .expect("malformed synthetic member name must be refused");
                    assert_eq!(reader.position(), name_boundary);
                    failure
                };
                let (error, old_prefix, old_stop, new_stop) =
                    fail().into_native_parts_with_preleaf();
                assert!(
                    matches!(error, ArchiveRestoreError::Other(message) if message == expected)
                );
                assert_eq!((old_prefix, old_stop), (None, None));
                let evidence = new_stop.unwrap();
                assert_eq!(
                    evidence.phase(),
                    ArchiveRestorePreLeafStopPhase::MemberInputRejectedBeforeLeaf
                );
                assert_eq!(evidence.completed_prefix(), completed);

                let (legacy_error, prefix, stop) = fail().into_native_parts();
                assert_eq!(legacy_error.into_message_ar(), expected);
                assert_eq!((prefix, stop), (None, None));
                let (legacy_error, prefix) = fail().into_parts();
                assert_eq!(legacy_error.into_message_ar(), expected);
                assert_eq!(prefix, None);
                assert_eq!(fail().into_error().into_message_ar(), expected);
            }
        }
    }

    #[test]
    fn archive_restore_keeps_valid_unicode_member_exact_and_stops_at_boundary() {
        let completed = ArchiveRestoreWritePrefix {
            files_written: 1,
            logical_bytes: 0,
        };
        for leaf in ["عربي.txt", "ملف😀.txt", "literal�.txt", "اسم�😀.txt"] {
            let rel = format!("Selected/{leaf}");
            let mut bytes = (rel.len() as u32).to_le_bytes().to_vec();
            bytes.extend(rel.as_bytes());
            bytes.extend(3u64.to_le_bytes());
            bytes.extend(sha256_hex(b"abc").as_bytes());
            bytes.extend(b"abc");
            let member_boundary = bytes.len() as u64;
            bytes.extend(b"unread next synthetic member");
            let mut reader = io::Cursor::new(bytes);
            let member = read_restore_archive_member(&mut reader, completed).unwrap();
            assert_eq!(reader.position(), member_boundary);
            assert_eq!(member.rel, rel);
            assert_eq!(member.safe_rel, Path::new("Selected").join(leaf));
            assert_eq!(member.file_len, 3);
            assert_eq!(member.data, b"abc");
        }
    }

    #[test]
    fn archive_member_lexical_contract_preserves_ordinary_and_existing_syntax_precedence() {
        let ordinary = [
            "Selected/file.txt",
            "Selected/.temp",
            "Selected/a..b",
            "Selected/my file.txt",
            "Selected/عربي.txt",
            "Selected/ملف😀.txt",
            "Selected/literal�.txt",
            "Selected/sub folder/اسم.ملف",
            "Selected/COM10.txt",
            "Selected/LPT10",
            "Selected/COM0",
            "Selected/xCON.txt",
            "Selected/name .txt",
            "Selected/space ",
            "Selected/اسم　",
            "Selected/a'b.txt",
            "Selected/(a)[b].txt",
            "Selected/Name.with.ext",
            "Selected\\file.txt",
        ];
        for rel in ordinary {
            assert_eq!(validate_archive_member_lexical(rel), Ok(()));
            let parsed = sanitize_relative_path(rel).unwrap();
            let actual: Vec<_> = parsed
                .components()
                .map(|component| component.as_os_str().to_str().unwrap())
                .collect();
            let expected: Vec<_> = rel.split(['/', '\\']).collect();
            assert_eq!(actual, expected);
        }
        assert_eq!(validate_archive_member_lexical_plan(ordinary), Ok(()));

        let old_invalid = [
            "",
            ".",
            "..",
            "Selected//file.txt",
            "/Selected/file.txt",
            "Selected/file.txt/",
            "Selected/./file.txt",
            "Selected/../file.txt",
            "Selected/a:b.txt",
            "Selected/<bad/..",
            "Selected/con/",
            "Selected/leading /x:y",
            "Selected\\..\\file.txt",
        ];
        for rel in old_invalid {
            assert_eq!(
                validate_archive_member_lexical(rel),
                Err(ArchiveMemberLexicalFailure::ExistingSyntax)
            );
            assert_eq!(
                sanitize_relative_path(rel),
                Err(format!("مسار غير آمن داخل النسخة: {rel}"))
            );
        }
    }

    #[test]
    fn archive_member_lexical_contract_refuses_documented_windows_components_without_renaming() {
        let unsupported = [
            "Selected/a\u{0}b",
            "Selected/a\u{1}b",
            "Selected/a\u{1f}b",
            "Selected/a<b",
            "Selected/a>b",
            "Selected/a\"b",
            "Selected/a|b",
            "Selected/a?b",
            "Selected/a*b",
            "Selected/ lead.txt",
            "Selected/tail.txt ",
            "Selected/tail.txt.",
            "Selected/ ",
            "Selected/ lead/leaf",
            "Selected/ends./leaf",
            "Selected/CON",
            "Selected/prn",
            "Selected/AuX",
            "Selected/nul",
            "Selected/CON.txt",
            "Selected/NUL.tar.gz",
            "Selected/COM1",
            "Selected/com9.txt",
            "Selected/LPT1.txt",
            "Selected/LPT9.txt",
            "Selected/COM¹.txt",
            "Selected/COM²",
            "Selected/COM³",
            "Selected/LPT¹",
            "Selected/LPT²",
            "Selected/LPT³",
            "Selected/con/leaf",
        ];
        for rel in unsupported {
            assert_eq!(
                validate_archive_member_lexical(rel),
                Err(ArchiveMemberLexicalFailure::UnsupportedWindowsComponent)
            );
            assert_eq!(
                sanitize_relative_path(rel),
                Err(ARCHIVE_UNSUPPORTED_MEMBER_COMPONENT_AR.into())
            );
            let mut bytes = (rel.len() as u32).to_le_bytes().to_vec();
            bytes.extend(rel.as_bytes());
            let name_boundary = bytes.len() as u64;
            bytes.extend(3u64.to_le_bytes());
            bytes.extend(sha256_hex(b"abc").as_bytes());
            bytes.extend(b"abc");
            for (files_written, logical_bytes) in [(0, 0), (1, 0), (2, 19)] {
                let completed = ArchiveRestoreWritePrefix {
                    files_written,
                    logical_bytes,
                };
                let mut reader = io::Cursor::new(bytes.as_slice());
                let failure = read_restore_archive_member(&mut reader, completed)
                    .err()
                    .expect("unsupported synthetic member must be refused");
                assert_eq!(reader.position(), name_boundary);
                let (error, old_prefix, old_stop, new_stop) =
                    failure.into_native_parts_with_preleaf();
                assert!(matches!(
                    error,
                    ArchiveRestoreError::Other(message)
                        if message == ARCHIVE_UNSUPPORTED_MEMBER_COMPONENT_AR
                ));
                assert_eq!((old_prefix, old_stop), (None, None));
                let evidence = new_stop.unwrap();
                assert_eq!(
                    evidence.phase(),
                    ArchiveRestorePreLeafStopPhase::MemberInputRejectedBeforeLeaf
                );
                assert_eq!(evidence.completed_prefix(), completed);
            }
        }
    }

    #[test]
    fn archive_member_lexical_plan_refuses_later_member_before_creation() {
        for (rel, reason, expected) in [
            (
                "Selected/con/",
                ArchiveMemberLexicalFailure::ExistingSyntax,
                "مسار الملف رقم 2 غير صالح داخل النسخة.\nإنشاء النسخة ما بدأش.",
            ),
            (
                "Selected/CON",
                ArchiveMemberLexicalFailure::UnsupportedWindowsComponent,
                "مسار الملف رقم 2 يحتوي اسم ملف أو مجلد غير مدعوم في ويندوز.\nإنشاء النسخة ما بدأش.",
            ),
        ] {
            let mut visited = Vec::new();
            let mut reached_next_step = false;
            let result = validate_archive_member_lexical_plan(
                ["Selected/file.txt", rel, "Selected/a..b"]
                    .into_iter()
                    .inspect(|name| visited.push(*name)),
            )
            .inspect(|_| reached_next_step = true);
            let failure = result.unwrap_err();
            assert_eq!(
                failure,
                ArchiveMemberLexicalPlanFailure { ordinal: 2, reason }
            );
            assert_eq!(failure.into_message_ar(), expected);
            assert_eq!(visited, vec!["Selected/file.txt", rel]);
            assert!(!reached_next_step);
        }
    }

    #[test]
    fn archive_restore_preleaf_destination_errors_preserve_collision_and_old_projections() {
        let rel = "Selected/file.bin";
        let prefix = ArchiveRestoreWritePrefix {
            files_written: 1,
            logical_bytes: 7,
        };
        for kind in [io::ErrorKind::PermissionDenied, io::ErrorKind::Other] {
            let expected_parent = format!("تعذّر إنشاء مجلد فرعي: {}", io::Error::from(kind));
            let expected_open = format!("تعذّر إنشاء ملف لاستخراج {rel}: {}", io::Error::from(kind));
            for (failure, phase, expected) in [
                (
                    archive_restore_parent_setup_failure(io::Error::from(kind), prefix),
                    ArchiveRestorePreLeafStopPhase::ParentPreparationFailed,
                    expected_parent,
                ),
                (
                    archive_restore_leaf_open_failure(rel, io::Error::from(kind), prefix),
                    ArchiveRestorePreLeafStopPhase::LeafOpenFailed,
                    expected_open,
                ),
            ] {
                let (error, old_prefix, old_stop, new_stop) =
                    failure.into_native_parts_with_preleaf();
                assert!(
                    matches!(error, ArchiveRestoreError::Other(message) if message == expected)
                );
                assert_eq!((old_prefix, old_stop), (None, None));
                assert_eq!(new_stop.unwrap().phase(), phase);
                assert_eq!(new_stop.unwrap().completed_prefix(), prefix);
            }
        }

        let already = archive_restore_leaf_open_failure(
            rel,
            io::Error::from(io::ErrorKind::AlreadyExists),
            prefix,
        );
        let (error, completed, old_stop, preleaf) = already.into_native_parts_with_preleaf();
        assert!(matches!(
            error,
            ArchiveRestoreError::DestinationOccupied(message)
                if message == format!("توقفت الاستعادة: المسار {rel} موجود بالفعل ولم يُستبدل. قد تكون ملفات حُفظت قبله. راجع مجلد الاستعادة الحالي.")
        ));
        assert_eq!(completed, Some(prefix));
        assert_eq!((old_stop, preleaf), (None, None));

        // Existing post-open evidence still uses only its old phase slot
        // even when consumed through the additive native accessor.
        let (error, completed, old_stop, preleaf) =
            ArchiveRestoreWriteFailure::other_with_stop_evidence(
                "synthetic post-open error".into(),
                ArchiveRestoreStopPhase::WriteFailedAfterLeafOpened,
                prefix,
            )
            .into_native_parts_with_preleaf();
        assert_eq!(error.into_message_ar(), "synthetic post-open error");
        assert_eq!((completed, preleaf), (None, None));
        let old_stop = old_stop.unwrap();
        assert_eq!(
            old_stop.phase(),
            ArchiveRestoreStopPhase::WriteFailedAfterLeafOpened
        );
        assert_eq!(old_stop.completed_prefix(), prefix);

        let (error, completed, old_stop, preleaf) =
            ArchiveRestoreWriteFailure::from("legacy").into_native_parts_with_preleaf();
        assert_eq!(error.into_message_ar(), "legacy");
        assert_eq!((completed, old_stop, preleaf), (None, None, None));
    }

    #[test]
    fn archive_serialization_preflight_checks_utf8_byte_boundaries_in_existing_plan() {
        fn arabic_bytes(n: usize) -> String {
            format!("{}{}", "ع".repeat(n / 2), "a".repeat(n % 2))
        }
        fn emoji_bytes(n: usize) -> String {
            format!(
                "{}{}{}",
                "🙂".repeat(n / 4),
                "ع".repeat((n % 4) / 2),
                "a".repeat(n % 2)
            )
        }
        let make_values: [fn(usize) -> String; 2] = [arabic_bytes, emoji_bytes];
        for make in make_values {
            for bytes in [4095usize, 4096, 4097] {
                let label = make(bytes);
                // A relative member includes its existing source-tag prefix.
                let rel = format!("tag/{}", make(bytes - 4));
                assert_eq!(label.len(), bytes);
                assert_eq!(rel.len(), bytes);
                assert!(label.chars().count() < bytes);
                assert!(rel.chars().count() < bytes);
                if bytes <= 4096 {
                    assert_eq!(
                        validate_archive_serialization_lengths(&label, [rel.as_str()]),
                        Ok(())
                    );
                } else {
                    assert_eq!(
                        validate_archive_serialization_lengths(&label, ["a"]),
                        Err(ArchiveSerializationLengthFailure::Label { bytes })
                    );
                    assert_eq!(
                        validate_archive_serialization_lengths("", [rel.as_str()]),
                        Err(ArchiveSerializationLengthFailure::Member { ordinal: 1, bytes })
                    );
                }
            }
        }
        // Empty header labels are supported; empty member paths are not.
        assert_eq!(validate_archive_serialization_lengths("", ["a"]), Ok(()));
        assert_eq!(
            validate_archive_serialization_lengths("", ["", "tag/ok"]),
            Err(ArchiveSerializationLengthFailure::Member {
                ordinal: 1,
                bytes: 0,
            })
        );
    }

    #[test]
    fn archive_serialization_preflight_refuses_later_member_and_preserves_explicit_no_start_note() {
        use std::cell::Cell;
        // Inert strings only. A valid first member cannot turn a partially
        // validated plan into an allowed plan when a later member is oversized.
        let oversized = format!("tag/{}a", "🙂".repeat(1023));
        assert_eq!(oversized.len(), 4097);
        let visited = Cell::new(0);
        let result = validate_archive_serialization_lengths(
            "اسم صالح",
            ["tag/first", oversized.as_str(), "tag/third"]
                .into_iter()
                .inspect(|_| visited.set(visited.get() + 1)),
        );
        assert_eq!(visited.get(), 2);
        let failure = result.unwrap_err();
        assert_eq!(
            failure,
            ArchiveSerializationLengthFailure::Member {
                ordinal: 2,
                bytes: 4097,
            }
        );
        let message = failure.into_message_ar();
        assert_eq!(
            message,
            "مسار الملف رقم 2 أطول من الحد.\n4097 بايت؛ الحد 4096 بايت.\nإنشاء النسخة ما بدأش."
        );
        assert!(!message.contains(&oversized));

        let visited = Cell::new(0);
        let label = "ع".repeat(2049);
        let failure = validate_archive_serialization_lengths(
            &label,
            ["tag/first"]
                .into_iter()
                .inspect(|_| visited.set(visited.get() + 1)),
        )
        .unwrap_err();
        assert_eq!(visited.get(), 0);
        assert_eq!(
            failure,
            ArchiveSerializationLengthFailure::Label { bytes: 4098 }
        );
        assert_eq!(
            failure.into_message_ar(),
            "اسم النسخة أطول من الحد.\n4098 بايت؛ الحد 4096 بايت.\nإنشاء النسخة ما بدأش."
        );
        assert_eq!(
            ArchiveSerializationLengthFailure::Member {
                ordinal: 1,
                bytes: 0
            }
            .into_message_ar(),
            "مسار الملف رقم 1 فارغ.\nإنشاء النسخة ما بدأش."
        );
    }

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
    fn archive_source_observation_keeps_unknown_error_distinct_from_empty() {
        for (phase, step) in [
            (
                ArchiveSourceWalkPhase::Metadata,
                "تعذّرت قراءة بيانات ملف أو مجلد",
            ),
            (ArchiveSourceWalkPhase::OpenDirectory, "تعذّر فتح مجلد للحصر"),
        ] {
            for (kind, reason) in [
                (io::ErrorKind::NotFound, "المسار مش موجود وقت الحصر"),
                (
                    io::ErrorKind::PermissionDenied,
                    "الصلاحيات ما سمحتش بالقراءة",
                ),
                (io::ErrorKind::Other, "القراءة ما اكتملتش"),
            ] {
                let observed = archive_source_observation::<u8>(
                    phase,
                    Err(io::Error::new(kind, "synthetic private detail")),
                )
                .unwrap_err();
                assert_eq!(observed, ArchiveSourceWalkFailure { phase, kind });
                let receipt = archive_source_stop_message("desktop", 2, observed);
                assert!(receipt.contains("سطح المكتب"));
                assert!(receipt.contains("المصدر رقم 2"));
                assert!(receipt.contains(step));
                assert!(receipt.contains(reason));
                assert!(receipt.contains("إنشاء النسخة ما بدأش."));
                assert!(!receipt.contains("synthetic private detail"));
                assert!(!receipt.contains(ARCHIVE_NO_ELIGIBLE_FILES_AR));
            }
            assert_eq!(archive_source_observation(phase, Ok(0)), Ok(0));
        }
        let error = ArchiveSourceWalkFailure {
            phase: ArchiveSourceWalkPhase::DirectoryEntry,
            kind: io::ErrorKind::PermissionDenied,
        };
        let generic = archive_source_stop_message("private-root-label", 3, error);
        assert!(generic.contains("المصدر المحدد"));
        assert!(generic.contains("المصدر رقم 3"));
        assert!(!generic.contains("private-root-label"));
    }

    #[test]
    fn archive_source_entry_iterator_propagates_early_late_and_nested_errors() {
        for error_index in 0..3 {
            let mut visited = Vec::new();
            let items = (0..3).map(|index| {
                if index == error_index {
                    Err(io::Error::from(io::ErrorKind::PermissionDenied))
                } else {
                    Ok(index)
                }
            });
            let failure = visit_archive_source_entries(items, |index| {
                visited.push(index);
                Ok(())
            })
            .unwrap_err();
            assert_eq!(
                failure,
                ArchiveSourceWalkFailure {
                    phase: ArchiveSourceWalkPhase::DirectoryEntry,
                    kind: io::ErrorKind::PermissionDenied,
                }
            );
            assert_eq!(visited, (0..error_index).collect::<Vec<_>>());
        }

        let mut visited = Vec::new();
        let nested = ArchiveSourceWalkFailure {
            phase: ArchiveSourceWalkPhase::OpenDirectory,
            kind: io::ErrorKind::NotFound,
        };
        let result = visit_archive_source_entries([Ok(1), Ok(2), Ok(3)], |index| {
            visited.push(index);
            if index == 2 {
                Err(nested)
            } else {
                Ok(())
            }
        });
        assert_eq!(result, Err(nested));
        assert_eq!(visited, vec![1, 2]);

        let mut visited = Vec::new();
        assert_eq!(
            visit_archive_source_entries([Ok(2), Ok(4)], |index| {
                visited.push(index);
                Ok(())
            }),
            Ok(())
        );
        assert_eq!(visited, vec![2, 4]);
    }

    #[test]
    fn archive_member_serialization_preserves_valid_names_and_refuses_fabricated_fallback() {
        let base = Path::new("synthetic-root");
        for leaf in ["plain.txt", "عربي.txt", "ملف😀.txt", "literal�.txt"] {
            let nested = base.join("فرعي").join(leaf);
            assert_eq!(
                archive_member_serialized_text(base, &nested, "documents"),
                Ok(format!("documents/فرعي/{leaf}"))
            );
            assert_eq!(
                archive_member_serialized_text(&nested, &nested, "documents"),
                Ok(format!("documents/{leaf}"))
            );
        }
        let rejected = ArchiveSourceWalkFailure {
            phase: ArchiveSourceWalkPhase::MemberText,
            kind: io::ErrorKind::InvalidData,
        };
        let unrelated = Path::new("synthetic-other/valid.txt");
        assert_eq!(
            archive_member_serialized_text(base, unrelated, "documents"),
            Err(rejected)
        );
        let no_name = Path::new("");
        assert_eq!(
            archive_member_serialized_text(no_name, no_name, "documents"),
            Err(rejected)
        );
    }

    #[cfg(windows)]
    #[test]
    fn archive_member_serialization_rejects_invalid_utf16_and_consumes_partial_plan() {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;

        let base = Path::new("synthetic-root");
        let rejected = ArchiveSourceWalkFailure {
            phase: ArchiveSourceWalkPhase::MemberText,
            kind: io::ErrorKind::InvalidData,
        };
        for lone in [0xd800u16, 0xdc00u16] {
            let invalid = OsString::from_wide(&[u16::from(b'a'), lone, u16::from(b'b')]);
            let bad_leaf = base.join(&invalid);
            let bad_parent = bad_leaf.join("valid.txt");
            for (observed_base, observed_member) in [
                (base, bad_leaf.as_path()),
                (base, bad_parent.as_path()),
                (bad_leaf.as_path(), bad_leaf.as_path()),
            ] {
                assert_eq!(
                    archive_member_serialized_text(observed_base, observed_member, "documents"),
                    Err(rejected)
                );
            }

            let good = base.join("literal�.txt");
            let not_visited = base.join("later.txt");
            let selected = [good, bad_parent, not_visited];
            let mut visited = 0;
            let mut reached_next_step = false;
            let result = collect_archive_source_plan(&selected, |member, files| {
                visited += 1;
                files.push(archive_member_serialized_text(base, member, "documents")?);
                Ok(())
            })
            .inspect(|_| reached_next_step = true);
            assert_eq!(
                result,
                Err(ArchiveSourcePreflightFailure::Observation {
                    source_index: 1,
                    error: rejected,
                })
            );
            assert_eq!(visited, 2);
            assert!(!reached_next_step);
            let receipt = archive_source_stop_message("documents", 2, rejected);
            assert_eq!(
                receipt,
                "حصر ملفات المستندات (المصدر رقم 2) ما اكتملش.\nتعذّر تمثيل مسار ملف في النسخة من غير تغيير اسمه: صيغة الاسم أو المسار مش مدعومة.\nإنشاء النسخة ما بدأش."
            );
        }
    }

    #[test]
    fn archive_source_omission_receipt_counts_completed_roots_and_existing_skip_branches() {
        let sources = [(2usize, 0, 0), (0, 2, 0), (0, 0, 3), (1, 1, 0)];
        let (files, observed) =
            collect_archive_source_plan_with_omissions(&sources, |root, files, observation| {
                for _ in 0..root.0 {
                    files.push(0u64);
                }
                for _ in 0..root.1 {
                    observation.note_skipped_symlink();
                }
                for _ in 0..root.2 {
                    observation.note_skipped_other();
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(files.len(), 3);
        assert_eq!(
            observed,
            ArchiveSourceOmissionObservation {
                roots_without_members: 2,
                skipped_symlink_entries: 3,
                skipped_other_entries: 3,
            }
        );
        for retained_alias in [false, true] {
            let original = archive_creation_receipt(3, retained_alias);
            assert_eq!(
                archive_creation_receipt_with_omissions(
                    3,
                    retained_alias,
                    ArchiveSourceOmissionObservation::default(),
                ),
                original
            );
            assert_eq!(
                archive_creation_receipt_with_omissions(3, retained_alias, observed),
                format!(
                    "{original}\nمصادر لم تسجّل ملفات عادية: 2.\nروابط رمزية مرصودة لم تُضمّ: 3.\nعناصر أخرى مرصودة غير عادية لم تُضمّ: 3."
                )
            );
            for (single, note) in [
                (
                    ArchiveSourceOmissionObservation {
                        roots_without_members: 1,
                        ..ArchiveSourceOmissionObservation::default()
                    },
                    "مصادر لم تسجّل ملفات عادية: 1.",
                ),
                (
                    ArchiveSourceOmissionObservation {
                        skipped_symlink_entries: 1,
                        ..ArchiveSourceOmissionObservation::default()
                    },
                    "روابط رمزية مرصودة لم تُضمّ: 1.",
                ),
                (
                    ArchiveSourceOmissionObservation {
                        skipped_other_entries: 1,
                        ..ArchiveSourceOmissionObservation::default()
                    },
                    "عناصر أخرى مرصودة غير عادية لم تُضمّ: 1.",
                ),
            ] {
                assert_eq!(
                    archive_creation_receipt_with_omissions(3, retained_alias, single),
                    format!("{original}\n{note}")
                );
            }
        }
    }

    #[test]
    fn archive_source_omission_observation_never_admits_failed_or_empty_plan() {
        let failed = ArchiveSourceWalkFailure {
            phase: ArchiveSourceWalkPhase::Metadata,
            kind: io::ErrorKind::PermissionDenied,
        };
        let mut visited = Vec::new();
        let result =
            collect_archive_source_plan_with_omissions(&[0, 1, 2], |root, files, observation| {
                visited.push(*root);
                observation.note_skipped_symlink();
                files.push(1u64);
                if *root == 1 {
                    Err(failed)
                } else {
                    Ok(())
                }
            });
        assert_eq!(
            result,
            Err(ArchiveSourcePreflightFailure::Observation {
                source_index: 1,
                error: failed,
            })
        );
        assert_eq!(visited, vec![0, 1]);

        let empty: Result<(Vec<u64>, _), _> =
            collect_archive_source_plan_with_omissions(&[0, 1], |_, _, observation| {
                observation.note_skipped_other();
                Ok(())
            });
        assert_eq!(empty, Err(ArchiveSourcePreflightFailure::NoEligibleFiles));
    }

    #[test]
    fn archive_source_preflight_never_returns_partial_plan_after_root_error() {
        for stop_index in 0..3 {
            for phase in [
                ArchiveSourceWalkPhase::Metadata,
                ArchiveSourceWalkPhase::OpenDirectory,
                ArchiveSourceWalkPhase::DirectoryEntry,
            ] {
                let error = ArchiveSourceWalkFailure {
                    phase,
                    kind: io::ErrorKind::PermissionDenied,
                };
                let mut visited = Vec::new();
                let mut after_preflight = false;
                let rejected = collect_archive_source_plan(&[0, 1, 2], |root, files| {
                    visited.push(*root);
                    // An injected collector may already have observed an
                    // ordinary member before encountering an error.
                    files.push(*root);
                    if *root == stop_index {
                        Err(error)
                    } else {
                        Ok(())
                    }
                })
                .inspect(|_| {
                    after_preflight = true;
                });
                assert_eq!(
                    rejected,
                    Err(ArchiveSourcePreflightFailure::Observation {
                        source_index: stop_index,
                        error,
                    })
                );
                assert_eq!(visited, (0..=stop_index).collect::<Vec<_>>());
                assert!(!after_preflight);
            }
        }
    }

    #[test]
    fn archive_source_preflight_preserves_known_empty_and_zero_byte_file() {
        // Pure fixtures: no observations below name a real file or path.
        // A completed, empty/known-excluded scope yields no regular members.
        let no_files: Result<Vec<u64>, _> = collect_archive_source_plan(&[0, 1], |_, _| Ok(()));
        assert_eq!(
            no_files,
            Err(ArchiveSourcePreflightFailure::NoEligibleFiles)
        );
        assert_eq!(
            ARCHIVE_NO_ELIGIBLE_FILES_AR,
            "مفيش ملفات عادية في المصادر اللي اتحصرت. إنشاء النسخة ما بدأش."
        );

        let selected = [None, Some(0u64), None, Some(17u64)];
        let plan = collect_archive_source_plan(&selected, |source, files| {
            if let Some(bytes) = source {
                files.push(*bytes);
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(plan, vec![0, 17]);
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
