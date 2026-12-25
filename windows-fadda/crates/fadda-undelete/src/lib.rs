//! Read-Only NTFS Deleted-File Recovery Engine (Disk Drill replacement) for Fadda v1.8.
//!
//! Capabilities:
//! 1. **Quick Scan (MFT)**: Parses NTFS `$MFT` records whose in-use flag (`0x0001`) is cleared
//!    (including Shift+Delete and emptied Recycle Bin files). Recovers original filename,
//!    reconstructed folder path, size, timestamps, resident bytes or non-resident data runs,
//!    and checks `$Bitmap` (MFT record #6) to produce an honest recoverability verdict.
//! 2. **Deep Scan (Carving)**: Scans unallocated clusters (where `$Bitmap` bit == 0) for known
//!    file signatures (JPEG, PNG, GIF, BMP, WebP, PDF, ZIP/DOCX/XLSX/PPTX, 7z, RAR, GZIP,
//!    MP4/MOV, MP3, WAV, AVI, MKV/WebM, FLAC, OGG, EXE/DLL, SQLite). Carved files have no
//!    original name or folder and are named honestly by type + cluster offset.
//! 3. **Safety Guarantees**:
//!    - Scanning is strictly READ-ONLY (`GENERIC_READ` on `\\.\<Drive>:`; requires Administrator
//!      privileges on Windows and reports that clearly without silent failure).
//!    - Recovery NEVER writes to the same drive being scanned (refused with a plain Arabic reason).
//!    - Files whose clusters were overwritten (`Unrecoverable`) are NEVER falsely "recovered".
//!    - Scope: NTFS volumes (Shift+Delete & emptied Recycle Bin). Formatted-drive recovery is
//!      explicitly out of scope for v1.8.

#[cfg(test)]
mod deep_evidence_contract_fixture;
pub mod fat;
mod mft_stream;
pub mod signatures;
pub mod tools;

use mft_stream::MftStream;

pub use fat::{
    detect_filesystem_from_boot_sector, scan_exfat_image, scan_fat32_image, VolumeFilesystem,
};
pub use signatures::{
    format_hex_preview, match_extended_signature, preview_entry_summary, refine_zip_extension,
    EXTENDED_SIGNATURES,
};
pub use tools::{
    create_byte_backup_from_reader, create_volume_byte_backup, query_disks_health,
    snapshot_folders_to_vault, ByteBackupOutcome, DiskHealthInfo, DiskHealthStatus,
    VaultSnapshotSummary,
};

use fadda_core::crypto::sha256_hex;
use fadda_index::mft::{
    apply_usa_fixup, filetime_to_unix_secs, parse_data_runs, MFT_RECORD_INDEX_MASK,
    NTFS_ROOT_RECORD_INDEX,
};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

const ATTR_STANDARD_INFORMATION: u32 = 0x10;
const ATTR_FILE_NAME: u32 = 0x30;
const ATTR_DATA: u32 = 0x80;
const ATTR_END: u32 = 0xFFFF_FFFF;

const MFT_BITMAP_RECORD_INDEX: u64 = 6;
const FIRST_USER_MFT_RECORD: u64 = 16;

/// Honest recoverability classification based on `$Bitmap` cluster allocation status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recoverability {
    /// All data clusters are unallocated in `$Bitmap` (or payload is resident in MFT).
    Recoverable,
    /// Some clusters have been reallocated by newer files; partial recovery only.
    PartiallyOverwritten,
    /// All data clusters have been overwritten, or no data runs/payload remain.
    Unrecoverable,
}

impl Recoverability {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recoverable => "recoverable",
            Self::PartiallyOverwritten => "partially_overwritten",
            Self::Unrecoverable => "unrecoverable",
        }
    }

    pub fn label_ar(self) -> &'static str {
        match self {
            Self::Recoverable => "مرشّح للحفظ، مش مؤكد",
            Self::PartiallyOverwritten => "جزئي أو غير مؤكد",
            Self::Unrecoverable => "غير متاح للحفظ من نتائج الفحص",
        }
    }
}

/// Whether the candidate was discovered via MFT Quick Scan or unallocated Deep Carving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanSource {
    QuickMft,
    DeepCarve,
}

impl ScanSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::QuickMft => "quick_mft",
            Self::DeepCarve => "deep_carve",
        }
    }
}

/// How the file's payload can be read back from the source volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayloadLocation {
    /// Small file stored directly inside the MFT `$DATA` attribute.
    Resident(Vec<u8>),
    /// Non-resident NTFS data runs: list of `(lcn_start, cluster_count)`.
    DataRuns(Vec<(u64, u64)>),
    /// Contiguous carved byte span starting at `cluster_offset` in unallocated space.
    CarvedSpan {
        cluster_offset: u64,
        byte_length: u64,
    },
    /// No readable payload or runs found.
    Missing,
}

/// A deleted file candidate discovered by Quick Scan or Deep Scan.
#[derive(Debug, Clone)]
pub struct DeletedFileEntry {
    pub id: String,
    pub source_drive: String,
    pub mft_record: Option<u64>,
    pub name: String,
    /// Reconstructed original path for Quick MFT scan; `None` for Deep Carved files.
    pub original_path: Option<String>,
    pub extension: String,
    pub category: String,
    pub size_bytes: u64,
    pub modified_unix_secs: u64,
    pub scan_source: ScanSource,
    pub recoverability: Recoverability,
    pub total_clusters: u64,
    pub overwritten_clusters: u64,
    pub note_ar: String,
    pub payload: PayloadLocation,
}

/// Summary of an Undelete scan (Quick or Deep).
#[derive(Debug, Clone)]
pub struct UndeleteScanReport {
    pub drive_letter: String,
    pub scan_source: ScanSource,
    pub elapsed_ms: u64,
    pub records_or_clusters_scanned: u64,
    pub recoverable_count: usize,
    pub partial_count: usize,
    pub unrecoverable_count: usize,
    pub files: Vec<DeletedFileEntry>,
    pub scope_note_ar: String,
}

/// A Quick MFT scan stopped before all planned records were examined.
///
/// Retrieve this detail via `io::Error::get_ref` and `downcast_ref`. A failed
/// `read_exact_at` may have filled part of its buffer, but none of that
/// batch was examined or contributes to `records_scanned`.
#[derive(Debug)]
pub struct QuickScanIncomplete {
    pub records_scanned: u64,
    pub records_planned: u64,
    source: io::Error,
}

impl std::fmt::Display for QuickScanIncomplete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "فحص غير مكتمل: تم فحص {} من {} سجل MFT قبل تعذّر القراءة: {}",
            self.records_scanned, self.records_planned, self.source
        )
    }
}

impl std::error::Error for QuickScanIncomplete {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// Result of recovering a single deleted file to a different drive.
#[derive(Debug, Clone)]
pub struct RecoveryOutcome {
    pub entry_id: String,
    pub output_path: PathBuf,
    pub bytes_written: u64,
    pub sha256: String,
    pub recoverability: Recoverability,
    pub message_ar: String,
}

/// NTFS volume geometry required for MFT parsing and cluster reads.
#[derive(Debug, Clone, Copy)]
pub struct NtfsGeometry {
    pub bytes_per_sector: u32,
    pub bytes_per_cluster: u32,
    pub bytes_per_mft_record: u32,
    pub total_clusters: u64,
    pub mft_start_lcn: u64,
    pub mft_valid_bytes: u64,
}

/// Read-only raw volume abstraction (backed by `\\.\<Drive>:` on Windows, or in-memory slice in tests).
pub trait RawVolumeReader {
    fn geometry(&self) -> NtfsGeometry;
    fn read_exact_at(&self, byte_offset: u64, buf: &mut [u8]) -> io::Result<()>;
}

/// In-memory read-only volume image for deterministic unit & regression testing.
pub struct SliceVolumeReader<'a> {
    pub data: &'a [u8],
    pub geom: NtfsGeometry,
}

impl<'a> RawVolumeReader for SliceVolumeReader<'a> {
    fn geometry(&self) -> NtfsGeometry {
        self.geom
    }

    fn read_exact_at(&self, byte_offset: u64, buf: &mut [u8]) -> io::Result<()> {
        let start = byte_offset as usize;
        let end = start
            .checked_add(buf.len())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "offset overflow"))?;
        if end > self.data.len() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "read beyond volume image bounds",
            ));
        }
        buf.copy_from_slice(&self.data[start..end]);
        Ok(())
    }
}

/// Checks whether cluster `lcn` is marked allocated (bit = 1) in `$Bitmap`.
#[inline]
pub fn is_cluster_allocated(bitmap: &[u8], lcn: u64) -> bool {
    let byte_idx = (lcn / 8) as usize;
    let bit_idx = (lcn % 8) as u8;
    match bitmap.get(byte_idx) {
        Some(&b) => (b & (1u8 << bit_idx)) != 0,
        None => false,
    }
}

/// Evaluates honest recoverability for non-resident data runs against `$Bitmap`.
pub fn evaluate_runs_recoverability(
    runs: &[(u64, u64)],
    bitmap: &[u8],
) -> (Recoverability, u64, u64) {
    if runs.is_empty() {
        return (Recoverability::Unrecoverable, 0, 0);
    }
    let mut total: u64 = 0;
    let mut overwritten: u64 = 0;
    for &(lcn, count) in runs {
        // Sparse run (lcn == 0) has no allocated on-disk clusters to check
        if lcn == 0 {
            continue;
        }
        for offset in 0..count {
            total += 1;
            if is_cluster_allocated(bitmap, lcn + offset) {
                overwritten += 1;
            }
        }
    }
    if total == 0 {
        return (Recoverability::Unrecoverable, 0, 0);
    }
    let verdict = if overwritten == 0 {
        Recoverability::Recoverable
    } else if overwritten < total {
        Recoverability::PartiallyOverwritten
    } else {
        Recoverability::Unrecoverable
    };
    (verdict, total, overwritten)
}

/// Extract uppercase drive letter (`"C"`, `"G"`, etc.) from a Windows path, if present.
pub fn extract_drive_letter_opt(path: &Path) -> Option<String> {
    let s = path.to_string_lossy();
    let b = s.as_bytes();
    if b.len() >= 2 && b[1] == b':' && (b[0] as char).is_ascii_alphabetic() {
        Some((b[0] as char).to_ascii_uppercase().to_string())
    } else {
        None
    }
}

/// Enforces the mandatory Undelete safety rule: recovered files MUST be written to a
/// DIFFERENT drive than the source volume (and never to `C:` if `C:` is the source).
pub fn validate_recovery_destination(source_drive: &str, dest_dir: &Path) -> Result<(), String> {
    let src = source_drive
        .trim()
        .trim_end_matches(&[':', '\\', '/'][..])
        .to_ascii_uppercase();
    if src.is_empty() {
        return Err("حرف القرص المصدر غير صالح".into());
    }
    if let Some(dst_drive) = extract_drive_letter_opt(dest_dir) {
        if dst_drive == src {
            return Err(format!(
                "ممنوع استعادة الملفات على نفس القرص ({src}:) لأن الكتابة عليه ستدمر البيانات المحذوفة — اختر قرصاً آخر مثل G:"
            ));
        }
    }
    Ok(())
}

fn classify_extension(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "ico" | "tif" | "tiff" | "psd" => "image",
        "mp4" | "mov" | "avi" | "mkv" | "webm" | "wmv" | "flv" => "video",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" => "audio",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "rtf" | "txt" | "csv" | "md" => {
            "document"
        }
        "zip" | "7z" | "rar" | "gz" | "tar" | "xz" => "archive",
        "exe" | "dll" | "msi" | "bat" | "ps1" => "program",
        "db" | "sqlite" | "sqlite3" | "json" | "xml" => "data",
        _ => "other",
    }
}

struct ParsedMftRecord {
    record_idx: u64,
    in_use: bool,
    is_dir: bool,
    parent_frn: u64,
    name: Option<String>,
    modified_secs: u64,
    size_bytes: u64,
    payload: PayloadLocation,
    unsupported_unnamed_data: bool,
}

/// This reader handles ordinary allocated NTFS mapping pairs only. The
/// generic decoder skips sparse and some invalid runs; do not grant payload
/// eligibility to a stream containing those unsupported encodings.
fn ordinary_mapping_run_count(pairs: &[u8]) -> Option<usize> {
    let mut pos = 0;
    let mut count = 0usize;
    while pos < pairs.len() {
        let header = pairs[pos];
        pos += 1;
        if header == 0 {
            return (count != 0).then_some(count);
        }
        let length_size = usize::from(header & 0x0f);
        let offset_size = usize::from(header >> 4);
        if !(1..=8).contains(&length_size)
            || !(1..=8).contains(&offset_size)
            || length_size + offset_size > pairs.len() - pos
            || pairs[pos..pos + length_size].iter().all(|&byte| byte == 0)
        {
            return None;
        }
        pos += length_size + offset_size;
        count += 1;
    }
    None
}

fn parse_mft_record(record_idx: u64, raw: &[u8], sector_size: usize) -> Option<ParsedMftRecord> {
    if raw.len() < 48 || &raw[0..4] != b"FILE" {
        return None;
    }
    let mut rec = raw.to_vec();
    if !apply_usa_fixup(&mut rec, sector_size) {
        return None;
    }
    let flags = u16::from_le_bytes([rec[22], rec[23]]);
    let in_use = (flags & 0x0001) != 0;
    let is_dir = (flags & 0x0002) != 0;

    let mut attr_off = u16::from_le_bytes([rec[20], rec[21]]) as usize;
    let mut best_name: Option<(u8, String)> = None;
    let mut parent_frn: u64 = NTFS_ROOT_RECORD_INDEX;
    let mut modified_secs: u64 = 0;
    let mut size_bytes: u64 = 0;
    let mut payload = PayloadLocation::Missing;
    let mut unsupported_unnamed_data = false;

    while attr_off + 16 <= rec.len() {
        let attr_type = u32::from_le_bytes([
            rec[attr_off],
            rec[attr_off + 1],
            rec[attr_off + 2],
            rec[attr_off + 3],
        ]);
        if attr_type == ATTR_END || attr_type == 0 {
            break;
        }
        let attr_len = u32::from_le_bytes([
            rec[attr_off + 4],
            rec[attr_off + 5],
            rec[attr_off + 6],
            rec[attr_off + 7],
        ]) as usize;
        if attr_len < 16 || attr_off + attr_len > rec.len() {
            break;
        }
        let non_resident = rec[attr_off + 8];
        let name_len = rec[attr_off + 9];

        if attr_type == ATTR_STANDARD_INFORMATION && non_resident == 0 && attr_off + 24 <= rec.len()
        {
            let val_off = u16::from_le_bytes([rec[attr_off + 20], rec[attr_off + 21]]) as usize;
            let abs = attr_off + val_off;
            if abs + 16 <= attr_off + attr_len {
                let ft = u64::from_le_bytes(rec[abs + 8..abs + 16].try_into().ok()?);
                modified_secs = filetime_to_unix_secs(ft);
            }
        } else if attr_type == ATTR_FILE_NAME && non_resident == 0 && attr_off + 24 <= rec.len() {
            let val_off = u16::from_le_bytes([rec[attr_off + 20], rec[attr_off + 21]]) as usize;
            let abs = attr_off + val_off;
            if abs + 66 <= attr_off + attr_len {
                let p_ref =
                    u64::from_le_bytes(rec[abs..abs + 8].try_into().ok()?) & MFT_RECORD_INDEX_MASK;
                let fn_len = rec[abs + 64] as usize;
                let ns = rec[abs + 65];
                let name_bytes_end = abs + 66 + fn_len * 2;
                if name_bytes_end <= attr_off + attr_len {
                    let mut utf16 = Vec::with_capacity(fn_len);
                    for i in 0..fn_len {
                        let o = abs + 66 + i * 2;
                        utf16.push(u16::from_le_bytes([rec[o], rec[o + 1]]));
                    }
                    let decoded = String::from_utf16_lossy(&utf16);
                    // Prefer Win32 (1) or Win32+DOS (3) over POSIX (0) or DOS 8.3 (2)
                    let rank = match ns {
                        1 | 3 => 3u8,
                        0 => 2u8,
                        _ => 1u8,
                    };
                    if best_name.as_ref().map(|(r, _)| rank > *r).unwrap_or(true) {
                        best_name = Some((rank, decoded));
                        parent_frn = p_ref;
                    }
                    if modified_secs == 0 {
                        let ft = u64::from_le_bytes(rec[abs + 16..abs + 24].try_into().ok()?);
                        modified_secs = filetime_to_unix_secs(ft);
                    }
                }
            }
        } else if attr_type == ATTR_DATA && name_len == 0 {
            // Compression (0x00ff), encryption (0x4000), sparse allocation
            // (0x8000), and unknown nonzero attribute flags are unsupported
            // by this ordinary-stream extractor. Keep metadata, not a payload.
            // Latch refusal across later unnamed attributes in the same record.
            let attr = &rec[attr_off..attr_off + attr_len];
            let data_flags = u16::from_le_bytes([attr[12], attr[13]]);
            if data_flags != 0 {
                unsupported_unnamed_data = true;
            }
            match non_resident {
                0 if attr.len() >= 24 => {
                    let val_len = u32::from_le_bytes(attr[16..20].try_into().ok()?) as usize;
                    let val_off = u16::from_le_bytes([attr[20], attr[21]]) as usize;
                    size_bytes = val_len as u64;
                    if val_off < 24
                        || val_off
                            .checked_add(val_len)
                            .is_none_or(|end| end > attr.len())
                    {
                        unsupported_unnamed_data = true;
                    } else if !unsupported_unnamed_data {
                        payload =
                            PayloadLocation::Resident(attr[val_off..val_off + val_len].to_vec());
                    }
                }
                1 if attr.len() >= 64 => {
                    let runs_off = u16::from_le_bytes([attr[32], attr[33]]) as usize;
                    let compression_unit = u16::from_le_bytes([attr[34], attr[35]]);
                    size_bytes = u64::from_le_bytes(attr[48..56].try_into().ok()?);
                    if compression_unit != 0 || runs_off < 64 || runs_off >= attr.len() {
                        unsupported_unnamed_data = true;
                    } else if !unsupported_unnamed_data {
                        let pairs = &attr[runs_off..];
                        if let Some(count) = ordinary_mapping_run_count(pairs) {
                            let runs = parse_data_runs(pairs);
                            if runs.len() == count
                                && runs.iter().all(|&(lcn, len)| lcn > 0 && len > 0)
                            {
                                payload = PayloadLocation::DataRuns(runs);
                            } else {
                                unsupported_unnamed_data = true;
                            }
                        } else {
                            unsupported_unnamed_data = true;
                        }
                    }
                }
                _ => unsupported_unnamed_data = true,
            }
        }

        attr_off += attr_len;
    }

    if unsupported_unnamed_data {
        payload = PayloadLocation::Missing;
    }
    Some(ParsedMftRecord {
        record_idx,
        in_use,
        is_dir,
        parent_frn,
        name: best_name.map(|(_, s)| s),
        modified_secs,
        size_bytes,
        payload,
        unsupported_unnamed_data,
    })
}

/// Reads `$Bitmap` (MFT record #6) from the volume so Quick Scan and Deep Scan know
/// which clusters are currently allocated vs unallocated.
pub fn read_volume_bitmap(reader: &dyn RawVolumeReader) -> io::Result<Vec<u8>> {
    let stream = MftStream::open(reader)?;
    read_volume_bitmap_mapped(reader, &stream)
}

fn read_volume_bitmap_mapped(
    reader: &dyn RawVolumeReader,
    stream: &MftStream,
) -> io::Result<Vec<u8>> {
    let geom = reader.geometry();
    let rec_size = geom.bytes_per_mft_record as usize;
    let bitmap_rec_off = MFT_BITMAP_RECORD_INDEX * rec_size as u64;
    let mut rec_buf = vec![0u8; rec_size];
    stream.read_at(reader, bitmap_rec_off, &mut rec_buf)?;
    let Some(parsed) = parse_mft_record(
        MFT_BITMAP_RECORD_INDEX,
        &rec_buf,
        geom.bytes_per_sector as usize,
    ) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid $Bitmap MFT record",
        ));
    };

    match parsed.payload {
        PayloadLocation::Resident(bytes) => Ok(bytes),
        PayloadLocation::DataRuns(runs) => {
            let expected_bytes = parsed
                .size_bytes
                .min(geom.total_clusters.div_ceil(8).max(1))
                as usize;
            let mut out = Vec::with_capacity(expected_bytes);
            let csize = geom.bytes_per_cluster as usize;
            for (lcn, count) in runs {
                let run_bytes = (count as usize).saturating_mul(csize);
                let mut buf = vec![0u8; run_bytes];
                if lcn > 0 {
                    reader.read_exact_at(lcn * csize as u64, &mut buf)?;
                }
                let remaining = expected_bytes.saturating_sub(out.len());
                if remaining == 0 {
                    break;
                }
                out.extend_from_slice(&buf[..remaining.min(buf.len())]);
            }
            Ok(out)
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "$Bitmap has no $DATA stream",
        )),
    }
}

fn reconstruct_path(
    drive_letter: &str,
    parent_frn: u64,
    file_name: &str,
    dirs: &HashMap<u64, (u64, String)>,
) -> String {
    let mut parts = vec![file_name.to_string()];
    let mut cur = parent_frn;
    let mut depth = 0;
    while cur != NTFS_ROOT_RECORD_INDEX && depth < 64 {
        if let Some((next_parent, dir_name)) = dirs.get(&cur) {
            parts.push(dir_name.clone());
            if *next_parent == cur {
                break;
            }
            cur = *next_parent;
        } else {
            parts.push(format!("<DeletedDir_{cur}>"));
            break;
        }
        depth += 1;
    }
    parts.reverse();
    format!("{}:\\{}", drive_letter, parts.join("\\"))
}

/// Quick Scan (MFT): scans NTFS MFT records for deleted files (`in_use == false`),
/// reconstructs original paths, and checks `$Bitmap` for honest recoverability.
pub fn quick_scan_mft(
    reader: &dyn RawVolumeReader,
    drive_letter: &str,
    max_results: usize,
) -> io::Result<UndeleteScanReport> {
    let t0 = Instant::now();
    let geom = reader.geometry();
    let rec_size = geom.bytes_per_mft_record as usize;
    let total_records = geom
        .mft_valid_bytes
        .checked_div(rec_size as u64)
        .unwrap_or(0);
    let stream = MftStream::open(reader).map_err(|source| {
        io::Error::new(
            source.kind(),
            QuickScanIncomplete {
                records_scanned: 0,
                records_planned: total_records,
                source,
            },
        )
    })?;
    let drive_up = drive_letter
        .trim()
        .trim_end_matches(&[':', '\\', '/'][..])
        .to_ascii_uppercase();

    let bitmap = read_volume_bitmap_mapped(reader, &stream)
        .ok()
        .filter(|b| !b.is_empty());

    let mut dirs: HashMap<u64, (u64, String)> = HashMap::new();
    let mut deleted_raw: Vec<ParsedMftRecord> = Vec::new();

    // Stream MFT in 4 MB chunks (or exact valid size if smaller)
    let chunk_records = ((4 * 1024 * 1024) / rec_size).max(1) as u64;
    let mut idx: u64 = 0;
    while idx < total_records {
        let batch = (total_records - idx).min(chunk_records);
        let mut buf = vec![0u8; (batch as usize) * rec_size];
        stream
            .read_at(reader, idx * rec_size as u64, &mut buf)
            .map_err(|source| {
                io::Error::new(
                    source.kind(),
                    QuickScanIncomplete {
                        records_scanned: idx,
                        records_planned: total_records,
                        source,
                    },
                )
            })?;
        for b in 0..batch {
            let rec_idx = idx + b;
            let off = (b as usize) * rec_size;
            let Some(parsed) = parse_mft_record(
                rec_idx,
                &buf[off..off + rec_size],
                geom.bytes_per_sector as usize,
            ) else {
                continue;
            };
            if parsed.is_dir {
                if let Some(ref name) = parsed.name {
                    dirs.insert(rec_idx, (parsed.parent_frn, name.clone()));
                }
            } else if !parsed.in_use && rec_idx >= FIRST_USER_MFT_RECORD && parsed.name.is_some() {
                deleted_raw.push(parsed);
            }
        }
        idx += batch;
    }

    let mut files = Vec::new();
    let mut recoverable_count = 0usize;
    let mut partial_count = 0usize;
    let mut unrecoverable_count = 0usize;

    for rec in deleted_raw {
        let Some(name) = rec.name else { continue };
        let full_path = reconstruct_path(&drive_up, rec.parent_frn, &name, &dirs);
        let ext = Path::new(&name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let category = classify_extension(&ext).to_string();

        let (recoverability, total_clusters, overwritten_clusters, note_ar) = if rec
            .unsupported_unnamed_data
        {
            (
                Recoverability::Unrecoverable,
                0,
                0,
                "سجل الملف متاح للمراجعة، لكن طريقة تخزين بيانات NTFS غير مدعومة؛ الحفظ غير متاح من النتيجة دي.".into(),
            )
        } else {
            match &rec.payload {
                PayloadLocation::Resident(_) => (
                    Recoverability::Recoverable,
                    1,
                    0,
                    "بيانات المحتوى الأساسي موجودة في سجل MFT؛ ما اتقارنتش بالأصل.".to_string(),
                ),
                PayloadLocation::DataRuns(runs) => {
                    if let Some(ref bm) = bitmap {
                        let (verdict, total, ov) = evaluate_runs_recoverability(runs, bm);
                        let note = match verdict {
                        Recoverability::Recoverable => {
                            "خريطة التخصيص بتشير إن الكتل مش مستخدمة حاليًا؛ المحتوى ما اتقارنش بالأصل.".into()
                        }
                        Recoverability::PartiallyOverwritten => format!(
                            "خريطة التخصيص بتشير إن {ov} من {total} كتلة قيد الاستخدام؛ الناتج ممكن يكون ناقص."
                        ),
                        Recoverability::Unrecoverable => format!(
                            "خريطة التخصيص بتشير إن كل الكتل ({ov}/{total}) قيد الاستخدام؛ الاستخراج غير متاح."
                        ),
                    };
                        (verdict, total, ov, note)
                    } else {
                        let total: u64 = runs.iter().map(|(_, c)| *c).sum();
                        (
                            Recoverability::PartiallyOverwritten,
                            total,
                            0,
                            "تعذّرت قراءة $Bitmap؛ حالة الكتل والمحتوى مش مؤكدة.".into(),
                        )
                    }
                }
                _ => (
                    Recoverability::Unrecoverable,
                    0,
                    0,
                    "سجل MFT لا يحتوي على بيانات أو خريطة كلاسترات صالحة — غير قابل للاستعادة".into(),
                ),
            }
        };

        match recoverability {
            Recoverability::Recoverable => recoverable_count += 1,
            Recoverability::PartiallyOverwritten => partial_count += 1,
            Recoverability::Unrecoverable => unrecoverable_count += 1,
        }

        files.push(DeletedFileEntry {
            id: format!("mft-{}-{}", drive_up, rec.record_idx),
            source_drive: drive_up.clone(),
            mft_record: Some(rec.record_idx),
            name,
            original_path: Some(full_path),
            extension: ext,
            category,
            size_bytes: rec.size_bytes,
            modified_unix_secs: rec.modified_secs,
            scan_source: ScanSource::QuickMft,
            recoverability,
            total_clusters,
            overwritten_clusters,
            note_ar,
            payload: rec.payload,
        });
    }

    // Sort: Recoverable first, then Partial, then Unrecoverable; largest first inside each tier
    files.sort_by(|a, b| {
        let rank = |r: Recoverability| match r {
            Recoverability::Recoverable => 0u8,
            Recoverability::PartiallyOverwritten => 1u8,
            Recoverability::Unrecoverable => 2u8,
        };
        rank(a.recoverability)
            .cmp(&rank(b.recoverability))
            .then_with(|| b.size_bytes.cmp(&a.size_bytes))
    });
    if max_results > 0 && files.len() > max_results {
        files.truncate(max_results);
    }

    Ok(UndeleteScanReport {
        drive_letter: drive_up,
        scan_source: ScanSource::QuickMft,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        records_or_clusters_scanned: idx,
        recoverable_count,
        partial_count,
        unrecoverable_count,
        files,
        scope_note_ar: "فحص NTFS سريع (Shift+Delete وإفراغ سلة المحذوفات) — استعادة الأقراص المُهيأة (Formatted) خارج نطاق v1.8.".into(),
    })
}

/// Signature match found at the start of an unallocated cluster during Deep Scan.
struct SignatureMatch {
    ext: &'static str,
    estimated_size: u64,
}

const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1A\n";

fn png_chunk_crc(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

/// Return the structural endpoint of a PNG within the current bounded cluster.
/// Chunk framing, CRCs and critical-chunk order are checked, not the compressed
/// image stream or provenance. This does not establish successful image decoding.
fn png_container_boundary(cluster: &[u8], max_cap: u64) -> Option<u64> {
    let cap = cluster
        .len()
        .min(usize::try_from(max_cap).unwrap_or(usize::MAX));
    let bytes = &cluster[..cap];
    if !bytes.starts_with(PNG_SIGNATURE) {
        return None;
    }

    let mut cursor = PNG_SIGNATURE.len();
    let mut header = None;
    let mut saw_palette = false;
    let mut saw_idat = false;
    let mut nonempty_idat = false;
    let mut ended_idat = false;
    loop {
        let initial = bytes.get(cursor..cursor.checked_add(8)?)?;
        let length = u32::from_be_bytes(initial[..4].try_into().ok()?);
        if length > 0x7fff_ffff {
            return None;
        }
        let length = usize::try_from(length).ok()?;
        let end = cursor.checked_add(12)?.checked_add(length)?;
        let chunk = bytes.get(cursor..end)?;
        let kind = &chunk[4..8];
        let data = &chunk[8..chunk.len() - 4];
        let expected_crc = u32::from_be_bytes(chunk[chunk.len() - 4..].try_into().ok()?);
        if !kind.iter().all(u8::is_ascii_alphabetic)
            || kind[2].is_ascii_lowercase()
            || png_chunk_crc(&chunk[4..chunk.len() - 4]) != expected_crc
            || (header.is_none() && kind != b"IHDR")
        {
            return None;
        }

        match kind {
            b"IHDR" => {
                if header.is_some() || cursor != PNG_SIGNATURE.len() || length != 13 {
                    return None;
                }
                let width = u32::from_be_bytes(data[..4].try_into().ok()?);
                let height = u32::from_be_bytes(data[4..8].try_into().ok()?);
                let depth = data[8];
                let color = data[9];
                let legal_depth = match color {
                    0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
                    2 | 4 | 6 => matches!(depth, 8 | 16),
                    3 => matches!(depth, 1 | 2 | 4 | 8),
                    _ => false,
                };
                if width == 0
                    || width > 0x7fff_ffff
                    || height == 0
                    || height > 0x7fff_ffff
                    || !legal_depth
                    || data[10] != 0
                    || data[11] != 0
                    || !matches!(data[12], 0 | 1)
                {
                    return None;
                }
                header = Some((color, depth));
            }
            b"PLTE" => {
                let (color, depth) = header?;
                if saw_palette
                    || saw_idat
                    || matches!(color, 0 | 4)
                    || length == 0
                    || length > 768
                    || !length.is_multiple_of(3)
                    || (color == 3 && length / 3 > (1usize << depth))
                {
                    return None;
                }
                saw_palette = true;
            }
            b"IDAT" => {
                let (color, _) = header?;
                if ended_idat || (color == 3 && !saw_palette) {
                    return None;
                }
                saw_idat = true;
                nonempty_idat |= length != 0;
            }
            b"IEND" => {
                let (color, _) = header?;
                return if length == 0 && saw_idat && nonempty_idat && (color != 3 || saw_palette) {
                    u64::try_from(end).ok()
                } else {
                    None
                };
            }
            _ => {
                // Unknown critical chunk types are not structurally qualified.
                // Ancillary chunks are bounded and CRC-checked but not decoded.
                if kind[0].is_ascii_uppercase() {
                    return None;
                }
                ended_idat |= saw_idat;
            }
        }
        cursor = end;
    }
}

fn detect_cluster_signature(cluster: &[u8], max_cap: u64) -> Option<SignatureMatch> {
    if cluster.len() < 16 {
        return None;
    }
    // JPEG: FF D8 FF ... FF D9
    if cluster.starts_with(&[0xFF, 0xD8, 0xFF]) {
        let end = find_subslice(cluster, &[0xFF, 0xD9])
            .map(|i| (i + 2) as u64)
            .unwrap_or(cluster.len() as u64);
        return Some(SignatureMatch {
            ext: "jpg",
            estimated_size: end.min(max_cap),
        });
    }
    // PNG candidates require a bounded, structurally complete chunk stream.
    // A malformed PNG must not fall through to the generic signature table.
    if cluster.starts_with(PNG_SIGNATURE) {
        return png_container_boundary(cluster, max_cap).map(|estimated_size| SignatureMatch {
            ext: "png",
            estimated_size,
        });
    }
    // PDF: %PDF- ... %%EOF
    if cluster.starts_with(b"%PDF-") {
        let end = find_subslice(cluster, b"%%EOF")
            .map(|i| (i + 5) as u64)
            .unwrap_or(cluster.len() as u64);
        return Some(SignatureMatch {
            ext: "pdf",
            estimated_size: end.min(max_cap),
        });
    }
    // ZIP / Office Open XML (DOCX / XLSX / PPTX)
    if cluster.starts_with(&[0x50, 0x4B, 0x03, 0x04]) {
        let ext = if find_subslice(cluster, b"word/").is_some() {
            "docx"
        } else if find_subslice(cluster, b"xl/").is_some() {
            "xlsx"
        } else if find_subslice(cluster, b"ppt/").is_some() {
            "pptx"
        } else {
            "zip"
        };
        let end = find_subslice(cluster, &[0x50, 0x4B, 0x05, 0x06])
            .map(|i| (i + 22) as u64)
            .unwrap_or(cluster.len() as u64);
        return Some(SignatureMatch {
            ext,
            estimated_size: end.min(max_cap),
        });
    }
    // GIF
    if cluster.starts_with(b"GIF87a") || cluster.starts_with(b"GIF89a") {
        return Some(SignatureMatch {
            ext: "gif",
            estimated_size: (cluster.len() as u64).min(max_cap),
        });
    }
    // 7-Zip
    if cluster.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
        return Some(SignatureMatch {
            ext: "7z",
            estimated_size: (cluster.len() as u64).min(max_cap),
        });
    }
    // RAR
    if cluster.starts_with(&[0x52, 0x61, 0x72, 0x21, 0x1A, 0x07]) {
        return Some(SignatureMatch {
            ext: "rar",
            estimated_size: (cluster.len() as u64).min(max_cap),
        });
    }
    // GZIP
    if cluster.starts_with(&[0x1F, 0x8B, 0x08]) {
        return Some(SignatureMatch {
            ext: "gz",
            estimated_size: (cluster.len() as u64).min(max_cap),
        });
    }
    // MP4 / MOV (ftyp box at offset 4)
    if &cluster[4..8] == b"ftyp" {
        return Some(SignatureMatch {
            ext: "mp4",
            estimated_size: (cluster.len() as u64).min(max_cap),
        });
    }
    // RIFF: WebP / WAV / AVI
    if cluster.starts_with(b"RIFF") && cluster.len() >= 12 {
        let riff_len =
            u32::from_le_bytes([cluster[4], cluster[5], cluster[6], cluster[7]]) as u64 + 8;
        let ext = match &cluster[8..12] {
            b"WEBP" => Some("webp"),
            b"WAVE" => Some("wav"),
            b"AVI " => Some("avi"),
            _ => None,
        };
        if let Some(e) = ext {
            return Some(SignatureMatch {
                ext: e,
                estimated_size: riff_len.min(cluster.len() as u64).min(max_cap),
            });
        }
    }
    // MP3 (ID3)
    if cluster.starts_with(b"ID3") {
        return Some(SignatureMatch {
            ext: "mp3",
            estimated_size: (cluster.len() as u64).min(max_cap),
        });
    }
    // FLAC / OGG / MKV / SQLite / RTF
    if cluster.starts_with(b"fLaC") {
        return Some(SignatureMatch {
            ext: "flac",
            estimated_size: (cluster.len() as u64).min(max_cap),
        });
    }
    if cluster.starts_with(b"OggS") {
        return Some(SignatureMatch {
            ext: "ogg",
            estimated_size: (cluster.len() as u64).min(max_cap),
        });
    }
    if cluster.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(SignatureMatch {
            ext: "mkv",
            estimated_size: (cluster.len() as u64).min(max_cap),
        });
    }
    if cluster.starts_with(b"SQLite format 3\0") {
        return Some(SignatureMatch {
            ext: "sqlite",
            estimated_size: (cluster.len() as u64).min(max_cap),
        });
    }
    if cluster.starts_with(b"{\\rtf") {
        return Some(SignatureMatch {
            ext: "rtf",
            estimated_size: (cluster.len() as u64).min(max_cap),
        });
    }
    // Windows PE executable (MZ + valid PE\0\0 header inside first cluster)
    if cluster.starts_with(b"MZ") && cluster.len() >= 64 {
        let pe_off =
            u32::from_le_bytes([cluster[60], cluster[61], cluster[62], cluster[63]]) as usize;
        if pe_off + 4 <= cluster.len() && &cluster[pe_off..pe_off + 4] == b"PE\0\0" {
            return Some(SignatureMatch {
                ext: "exe",
                estimated_size: (cluster.len() as u64).min(max_cap),
            });
        }
    }
    // Extended 55+ signature database (Camera RAW, HEIC, AVIF, PSD, OLE2 Office, PST, KDBX, VHDX, etc.)
    if let Some(sig) = signatures::match_extended_signature(cluster) {
        let ext = if sig.ext == "zip" {
            signatures::refine_zip_extension(cluster).0
        } else {
            sig.ext
        };
        let est = sig
            .footer
            .and_then(|f| find_subslice(cluster, f).map(|i| (i + f.len()) as u64))
            .unwrap_or(cluster.len() as u64)
            .min(sig.default_max_bytes)
            .min(max_cap);
        return Some(SignatureMatch {
            ext,
            estimated_size: est,
        });
    }
    None
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

const DEEP_CARVE_NOTE_AR: &str = "مقطع محتمل حسب التوقيع؛ الاسم والمجلد الأصليين مش معروفين.";

/// Deep Scan (Carving): scans unallocated clusters (per `$Bitmap`) for known file signatures.
/// Carved files have no original filename or directory — named honestly by type + cluster offset.
pub fn deep_scan_carve(
    reader: &dyn RawVolumeReader,
    drive_letter: &str,
    max_clusters_to_scan: u64,
    max_results: usize,
) -> io::Result<UndeleteScanReport> {
    let t0 = Instant::now();
    let geom = reader.geometry();
    let csize = geom.bytes_per_cluster as usize;
    let drive_up = drive_letter
        .trim()
        .trim_end_matches(&[':', '\\', '/'][..])
        .to_ascii_uppercase();

    let bitmap = read_volume_bitmap(reader)?;
    if bitmap.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "تعذر قراءة $Bitmap للقرص — يتوقف المسح العميق لمنع فحص الكلاسترات المستخدمة",
        ));
    }
    let limit = if max_clusters_to_scan == 0 {
        geom.total_clusters
    } else {
        geom.total_clusters.min(max_clusters_to_scan)
    };

    let mut files = Vec::new();
    let mut buf = vec![0u8; csize];
    let mut scanned = 0u64;

    for lcn in 0..limit {
        scanned += 1;
        // Skip allocated clusters — only carve unallocated space
        if is_cluster_allocated(&bitmap, lcn) {
            continue;
        }
        if reader.read_exact_at(lcn * csize as u64, &mut buf).is_err() {
            break;
        }
        if let Some(sig) = detect_cluster_signature(&buf, csize as u64) {
            let name = format!("carved_cluster_{:08}.{}", lcn, sig.ext);
            files.push(DeletedFileEntry {
                id: format!("carve-{drive_up}-{lcn}"),
                source_drive: drive_up.clone(),
                mft_record: None,
                name,
                original_path: None,
                extension: sig.ext.to_string(),
                category: classify_extension(sig.ext).to_string(),
                size_bytes: sig.estimated_size,
                modified_unix_secs: 0,
                scan_source: ScanSource::DeepCarve,
                recoverability: Recoverability::Recoverable,
                total_clusters: 1,
                overwritten_clusters: 0,
                note_ar: DEEP_CARVE_NOTE_AR.into(),
                payload: PayloadLocation::CarvedSpan {
                    cluster_offset: lcn,
                    byte_length: sig.estimated_size,
                },
            });
            if max_results > 0 && files.len() >= max_results {
                break;
            }
        }
    }

    let recoverable_count = files.len();
    Ok(UndeleteScanReport {
        drive_letter: drive_up,
        scan_source: ScanSource::DeepCarve,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        records_or_clusters_scanned: scanned,
        recoverable_count,
        partial_count: 0,
        unrecoverable_count: 0,
        files,
        scope_note_ar: "مسح عميق للكلاسترات غير المخصصة فقط (بدون أسماء أصلية) — استعادة الأقراص المُهيأة خارج نطاق v1.8.".into(),
    })
}

// Accept only a normal Windows leaf, even when exercising the writer on a test host.
fn supported_recovery_leaf(name: &str) -> bool {
    if name.trim().is_empty()
        || name.starts_with(' ')
        || name.ends_with(' ')
        || name.ends_with('.')
        || name.encode_utf16().count() > 255
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
    {
        return false;
    }

    // Device names are reserved even with extensions and, for ports, superscript digits.
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_uppercase();
    let port_number = base
        .strip_prefix("COM")
        .or_else(|| base.strip_prefix("LPT"));
    !matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !matches!(
        port_number,
        Some("0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
    )
}

/// Write only an exclusively created output leaf. Destination scope is still
/// validated by the caller; this does not verify volume identity or pin parents.
fn write_recovery_output(dest_dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    if !supported_recovery_leaf(name) {
        return Err("اسم ملف الاستعادة غير مدعوم؛ لم يُكتب الملف".into());
    }
    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("تعذّر إنشاء مجلد الاستعادة {}: {e}", dest_dir.display()))?;

    let name_path = Path::new(name);
    let stem = name_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name);
    let extension = name_path.extension().and_then(|s| s.to_str());
    for n in 0..1000 {
        let candidate = match (n, extension) {
            (0, _) => name.to_owned(),
            (_, Some(ext)) => format!("{stem}_{n}.{ext}"),
            (_, None) => format!("{stem}_{n}"),
        };
        if candidate.encode_utf16().count() > 255 {
            break;
        }

        let path = dest_dir.join(candidate);
        match File::create_new(&path) {
            Ok(mut file) => {
                file.write_all(bytes)
                    .map_err(|e| format!("فشل كتابة الملف المستعاد {}: {e}", path.display()))?;
                file.flush()
                    .map_err(|e| format!("فشل حفظ الملف المستعاد {}: {e}", path.display()))?;
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(format!("تعذّر إنشاء الملف المستعاد {}: {e}", path.display()));
            }
        }
    }

    Err("لم يُكتب الملف المستعاد؛ لم نجد اسمًا متاحًا بدون استبدال ملف موجود".into())
}

/// Recovers a single `DeletedFileEntry` to `dest_dir` on a DIFFERENT drive.
/// Refuses same-drive destinations and refuses `Unrecoverable` entries.
pub fn recover_entry_to_dir(
    reader: &dyn RawVolumeReader,
    entry: &DeletedFileEntry,
    dest_dir: &Path,
) -> Result<RecoveryOutcome, String> {
    validate_recovery_destination(&entry.source_drive, dest_dir)?;

    if entry.recoverability == Recoverability::Unrecoverable {
        return Err(format!(
            "الملف «{}» غير قابل للاستعادة من نتيجة الفحص الحالية؛ لم نحفظ نسخة",
            entry.name
        ));
    }

    let geom = reader.geometry();
    let csize = geom.bytes_per_cluster as u64;
    let raw_bytes: Vec<u8> = match &entry.payload {
        PayloadLocation::Resident(data) => data.clone(),
        PayloadLocation::DataRuns(runs) => {
            let mapped_bytes = runs.iter().try_fold(0u64, |total, &(_, count)| {
                total.checked_add(count.checked_mul(csize)?)
            });
            if mapped_bytes.is_none_or(|bytes| bytes < entry.size_bytes) {
                return Err("بيانات الملف غير مكتملة؛ لم يُحفظ أي ملف".into());
            }
            let mut out = Vec::new();
            let mut remaining = entry.size_bytes;
            for &(lcn, count) in runs {
                if remaining == 0 {
                    break;
                }
                // The complete extent length was validated above. Avoid truncating
                // it on hosts whose address space cannot represent the buffer.
                let run_bytes = (count * csize).min(remaining);
                let length = usize::try_from(run_bytes)
                    .map_err(|_| "حجم جزء من الملف أكبر من الذاكرة المتاحة لهذا الفحص")?;
                let start = out.len();
                let end = start
                    .checked_add(length)
                    .ok_or("حجم الملف أكبر من الذاكرة المتاحة لهذا الفحص")?;
                out.try_reserve(length)
                    .map_err(|_| "الذاكرة غير كافية لتجميع بيانات الملف")?;
                out.resize(end, 0);
                if lcn > 0 {
                    let offset = lcn
                        .checked_mul(csize)
                        .ok_or("بيانات الملف غير مكتملة؛ عنوان جزء من الملف غير صالح")?;
                    reader
                        .read_exact_at(offset, &mut out[start..end])
                        .map_err(|e| format!("فشل قراءة الكلاسترات من القرص المصدر: {e}"))?;
                }
                remaining = remaining.saturating_sub(run_bytes);
            }
            out
        }
        PayloadLocation::CarvedSpan {
            cluster_offset,
            byte_length,
        } => {
            let mut buf = vec![0u8; *byte_length as usize];
            reader
                .read_exact_at(cluster_offset * csize, &mut buf)
                .map_err(|e| format!("فشل قراءة الكلاستر المستخرج: {e}"))?;
            buf
        }
        PayloadLocation::Missing => {
            return Err("لا توجد بيانات قابلة للقراءة لهذا الملف".into());
        }
    };

    if u64::try_from(raw_bytes.len()).ok() != Some(entry.size_bytes) {
        return Err("بيانات الملف غير مكتملة؛ لم يُحفظ أي ملف".into());
    }

    let out_path = write_recovery_output(dest_dir, &entry.name, &raw_bytes)?;

    let hash = sha256_hex(&raw_bytes);
    Ok(RecoveryOutcome {
        entry_id: entry.id.clone(),
        output_path: out_path.clone(),
        bytes_written: raw_bytes.len() as u64,
        sha256: hash,
        recoverability: entry.recoverability,
        message_ar: format!(
            "تم استعادة «{}» ({} بايت) إلى {}",
            entry.name,
            raw_bytes.len(),
            out_path.display()
        ),
    })
}

/// Native Windows read-only raw NTFS volume reader (`\\.\<Drive>:`).
#[cfg(windows)]
pub struct WindowsRawVolumeReader {
    handle: isize,
    geom: NtfsGeometry,
}

#[cfg(windows)]
impl WindowsRawVolumeReader {
    pub fn open_readonly(drive_letter: &str) -> Result<Self, String> {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;

        const GENERIC_READ: u32 = 0x8000_0000;
        const FILE_SHARE_READ: u32 = 1;
        const FILE_SHARE_WRITE: u32 = 2;
        const FILE_SHARE_DELETE: u32 = 4;
        const OPEN_EXISTING: u32 = 3;
        const FSCTL_GET_NTFS_VOLUME_DATA: u32 = 0x0009_0064;
        const INVALID_HANDLE_VALUE: isize = -1;

        #[repr(C)]
        struct NtfsVolumeDataBuffer {
            volume_serial_number: i64,
            number_sectors: i64,
            total_clusters: i64,
            free_clusters: i64,
            total_reserved: i64,
            bytes_per_sector: u32,
            bytes_per_cluster: u32,
            bytes_per_file_record_segment: u32,
            clusters_per_file_record_segment: u32,
            mft_valid_data_length: i64,
            mft_start_lcn: i64,
            mft2_start_lcn: i64,
            mft_zone_start: i64,
            mft_zone_end: i64,
        }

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

        let drv = drive_letter
            .trim()
            .trim_end_matches(&[':', '\\', '/'][..])
            .to_ascii_uppercase();
        if drv.len() != 1 {
            return Err("حرف القرص غير صالح".into());
        }
        let dev = format!("\\\\.\\{}:", drv);
        let dev_w: Vec<u16> = std::ffi::OsStr::new(&dev)
            .encode_wide()
            .chain(Some(0))
            .collect();

        let handle = unsafe {
            CreateFileW(
                dev_w.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                core::ptr::null_mut(),
                OPEN_EXISTING,
                0,
                0,
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle == 0 {
            let err = io::Error::last_os_error();
            if err.raw_os_error() == Some(5) {
                return Err(
                    "قراءة القرص الخام (Raw NTFS) تتطلب تشغيل Fadda كمسؤول (Run as Administrator). شغّل البرنامج كمسؤول ثم أعد المحاولة.".into(),
                );
            }
            return Err(format!("تعذر فتح القرص {}: للقراءة الخام: {}", drv, err));
        }

        let mut vd: NtfsVolumeDataBuffer = unsafe { core::mem::zeroed() };
        let mut returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                FSCTL_GET_NTFS_VOLUME_DATA,
                core::ptr::null(),
                0,
                &mut vd as *mut _ as *mut c_void,
                core::mem::size_of::<NtfsVolumeDataBuffer>() as u32,
                &mut returned,
                core::ptr::null_mut(),
            )
        };
        if ok == 0 {
            let err = io::Error::last_os_error();
            unsafe { CloseHandle(handle) };
            return Err(format!(
                "القرص {}: ليس NTFS أو تعذر قراءة بيانات NTFS: {}",
                drv, err
            ));
        }

        let geom = NtfsGeometry {
            bytes_per_sector: vd.bytes_per_sector.max(512),
            bytes_per_cluster: vd.bytes_per_cluster.max(512),
            bytes_per_mft_record: vd.bytes_per_file_record_segment.max(1024),
            total_clusters: vd.total_clusters.max(0) as u64,
            mft_start_lcn: vd.mft_start_lcn.max(0) as u64,
            mft_valid_bytes: vd.mft_valid_data_length.max(0) as u64,
        };
        Ok(Self { handle, geom })
    }
}

#[cfg(windows)]
impl Drop for WindowsRawVolumeReader {
    fn drop(&mut self) {
        extern "system" {
            fn CloseHandle(hObject: isize) -> i32;
        }
        if self.handle != 0 && self.handle != -1 {
            unsafe { CloseHandle(self.handle) };
        }
    }
}

#[cfg(windows)]
impl RawVolumeReader for WindowsRawVolumeReader {
    fn geometry(&self) -> NtfsGeometry {
        self.geom
    }

    fn read_exact_at(&self, byte_offset: u64, buf: &mut [u8]) -> io::Result<()> {
        use std::ffi::c_void;
        const FILE_BEGIN: u32 = 0;

        extern "system" {
            fn SetFilePointerEx(
                hFile: isize,
                liDistanceToMove: i64,
                lpNewFilePointer: *mut i64,
                dwMoveMethod: u32,
            ) -> i32;
            fn ReadFile(
                hFile: isize,
                lpBuffer: *mut c_void,
                nNumberOfBytesToRead: u32,
                lpNumberOfBytesRead: *mut u32,
                lpOverlapped: *mut c_void,
            ) -> i32;
        }

        let sec = self.geom.bytes_per_sector as u64;
        let aligned_off = (byte_offset / sec) * sec;
        let lead = (byte_offset - aligned_off) as usize;
        let aligned_len = ((lead + buf.len()).div_ceil(sec as usize)) * (sec as usize);
        let mut tmp = vec![0u8; aligned_len];

        let mut new_pos = 0i64;
        if unsafe { SetFilePointerEx(self.handle, aligned_off as i64, &mut new_pos, FILE_BEGIN) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut read_bytes = 0u32;
        if unsafe {
            ReadFile(
                self.handle,
                tmp.as_mut_ptr() as *mut c_void,
                aligned_len as u32,
                &mut read_bytes,
                core::ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if (read_bytes as usize) < lead + buf.len() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "short raw volume read",
            ));
        }
        buf.copy_from_slice(&tmp[lead..lead + buf.len()]);
        Ok(())
    }
}

/// High-level helper: run Quick Scan on a live drive (Windows NTFS / FAT32 / exFAT raw read).
pub fn scan_drive_quick(
    drive_letter: &str,
    max_results: usize,
) -> Result<UndeleteScanReport, String> {
    #[cfg(windows)]
    {
        match WindowsRawVolumeReader::open_readonly(drive_letter) {
            Ok(reader) => quick_scan_mft(&reader, drive_letter, max_results)
                .map_err(|e| format!("فشل المسح السريع لـ MFT: {e}")),
            Err(ntfs_err) => {
                // Auto-detect FAT32 / exFAT (USB flash drives, SD cards) before returning NTFS error
                let drv = drive_letter
                    .trim()
                    .trim_end_matches(&[':', '\\', '/'][..])
                    .to_ascii_uppercase();
                let raw = format!(r"\\.\{drv}:");
                if let Ok(mut f) = File::open(&raw) {
                    use std::io::Read;
                    let mut boot = [0u8; 512];
                    if f.read_exact(&mut boot).is_ok() {
                        match fat::detect_filesystem_from_boot_sector(&boot) {
                            fat::VolumeFilesystem::Fat32 | fat::VolumeFilesystem::ExFat => {
                                let fs_kind = fat::detect_filesystem_from_boot_sector(&boot);
                                let mut buf = Vec::with_capacity(32 * 1024 * 1024);
                                buf.extend_from_slice(&boot);
                                let mut chunk = vec![0u8; 256 * 1024];
                                while buf.len() < 32 * 1024 * 1024 {
                                    match f.read(&mut chunk) {
                                        Ok(0) => break,
                                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                                        Err(_) => break,
                                    }
                                }
                                return match fs_kind {
                                    fat::VolumeFilesystem::Fat32 => {
                                        fat::scan_fat32_image(&drv, &buf, max_results)
                                    }
                                    fat::VolumeFilesystem::ExFat => {
                                        fat::scan_exfat_image(&drv, &buf, max_results)
                                    }
                                    _ => Err(ntfs_err),
                                };
                            }
                            _ => {}
                        }
                    }
                }
                Err(ntfs_err)
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (drive_letter, max_results);
        Err("المسح الخام يعمل على نظام Windows (مع صلاحيات المسؤول).".into())
    }
}

/// High-level helper: run Deep Carving Scan on a live drive.
pub fn scan_drive_deep(
    drive_letter: &str,
    max_clusters: u64,
    max_results: usize,
) -> Result<UndeleteScanReport, String> {
    #[cfg(windows)]
    {
        let reader = WindowsRawVolumeReader::open_readonly(drive_letter)?;
        deep_scan_carve(&reader, drive_letter, max_clusters, max_results)
            .map_err(|e| format!("فشل المسح العميق: {}", e))
    }
    #[cfg(not(windows))]
    {
        let _ = (drive_letter, max_clusters, max_results);
        Err("المسح العميق لـ NTFS يعمل على نظام Windows (مع صلاحيات المسؤول).".into())
    }
}

// High-level admission covers both resident and reader-backed dispatch. Keep the
// existing destination rule first, and refuse known unavailable entries without
// entering either dispatch path. The callback receives exactly the checked inputs.
fn with_recovery_admission<T>(
    entry: &DeletedFileEntry,
    dest_dir: &Path,
    admitted: impl FnOnce(&DeletedFileEntry, &Path) -> Result<T, String>,
) -> Result<T, String> {
    validate_recovery_destination(&entry.source_drive, dest_dir)?;
    if entry.recoverability == Recoverability::Unrecoverable {
        return Err(format!(
            "الملف «{}» غير قابل للاستعادة من نتيجة الفحص الحالية؛ لم نحفظ نسخة",
            entry.name
        ));
    }
    if matches!(&entry.payload, PayloadLocation::Missing) {
        return Err("لا توجد بيانات قابلة للقراءة لهذا الملف".into());
    }
    admitted(entry, dest_dir)
}

/// High-level helper: recover an entry from a live drive to a different destination drive.
/// Refuses known unavailable entries before reader or resident-output dispatch.
pub fn recover_entry_from_drive(
    entry: &DeletedFileEntry,
    dest_dir: &Path,
) -> Result<RecoveryOutcome, String> {
    with_recovery_admission(entry, dest_dir, |entry, dest_dir| {
        // Resident / FAT32 / exFAT payloads already carry their bytes directly in memory
        if let PayloadLocation::Resident(bytes) = &entry.payload {
            if u64::try_from(bytes.len()).ok() != Some(entry.size_bytes) {
                return Err("بيانات الملف غير مكتملة؛ لم يُحفظ أي ملف".into());
            }
            let out_path = write_recovery_output(dest_dir, &entry.name, bytes)?;
            return Ok(RecoveryOutcome {
                entry_id: entry.id.clone(),
                output_path: out_path.clone(),
                bytes_written: bytes.len() as u64,
                sha256: sha256_hex(bytes),
                recoverability: entry.recoverability,
                message_ar: format!("تمت استعادة الملف بنجاح إلى {}", out_path.display()),
            });
        }
        #[cfg(windows)]
        {
            let reader = WindowsRawVolumeReader::open_readonly(&entry.source_drive)?;
            recover_entry_to_dir(&reader, entry, dest_dir)
        }
        #[cfg(not(windows))]
        {
            let _ = (entry, dest_dir);
            Err("استعادة الملفات الخام من NTFS تعمل على نظام Windows (مع صلاحيات المسؤول).".into())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    const TEST_SECTOR: usize = 512;
    const TEST_CLUSTER: usize = 4096;
    const TEST_MFT_REC: usize = 1024;

    /// Build a valid synthetic NTFS MFT record with USA fixup, `$FILE_NAME`, and `$DATA`.
    fn make_mft_record(
        flags: u16,
        parent_frn: u64,
        name: &str,
        resident_data: Option<&[u8]>,
        nonresident: Option<(u64, &[(u64, u64)])>,
    ) -> Vec<u8> {
        let mut rec = vec![0u8; TEST_MFT_REC];
        rec[0..4].copy_from_slice(b"FILE");
        // USA offset = 48, USA count = 3 (1 USN + 2 sector fixups for 1024-byte record)
        rec[4..6].copy_from_slice(&48u16.to_le_bytes());
        rec[6..8].copy_from_slice(&3u16.to_le_bytes());
        // First attribute offset = 56
        rec[20..22].copy_from_slice(&56u16.to_le_bytes());
        rec[22..24].copy_from_slice(&flags.to_le_bytes());

        let mut pos = 56usize;

        // $FILE_NAME attribute (0x30)
        let utf16: Vec<u16> = name.encode_utf16().collect();
        let val_len = 66 + utf16.len() * 2;
        let attr_len = (24 + val_len + 7) & !7;
        rec[pos..pos + 4].copy_from_slice(&ATTR_FILE_NAME.to_le_bytes());
        rec[pos + 4..pos + 8].copy_from_slice(&(attr_len as u32).to_le_bytes());
        rec[pos + 8] = 0; // resident
        rec[pos + 16..pos + 20].copy_from_slice(&(val_len as u32).to_le_bytes());
        rec[pos + 20..pos + 22].copy_from_slice(&24u16.to_le_bytes());
        let v = pos + 24;
        rec[v..v + 8].copy_from_slice(&parent_frn.to_le_bytes());
        rec[v + 64] = utf16.len() as u8;
        rec[v + 65] = 1; // Win32 namespace
        for (i, ch) in utf16.iter().enumerate() {
            rec[v + 66 + i * 2..v + 68 + i * 2].copy_from_slice(&ch.to_le_bytes());
        }
        pos += attr_len;

        // $DATA attribute (0x80)
        if let Some(data) = resident_data {
            let d_attr_len = (24 + data.len() + 7) & !7;
            rec[pos..pos + 4].copy_from_slice(&ATTR_DATA.to_le_bytes());
            rec[pos + 4..pos + 8].copy_from_slice(&(d_attr_len as u32).to_le_bytes());
            rec[pos + 8] = 0; // resident
            rec[pos + 16..pos + 20].copy_from_slice(&(data.len() as u32).to_le_bytes());
            rec[pos + 20..pos + 22].copy_from_slice(&24u16.to_le_bytes());
            rec[pos + 24..pos + 24 + data.len()].copy_from_slice(data);
            pos += d_attr_len;
        } else if let Some((real_size, runs)) = nonresident {
            let mut run_bytes = Vec::new();
            let mut prev_lcn: i64 = 0;
            for &(lcn, count) in runs {
                let delta = lcn as i64 - prev_lcn;
                prev_lcn = lcn as i64;
                // Encode 2-byte length + 2-byte signed delta
                run_bytes.push(0x22);
                run_bytes.extend_from_slice(&(count as u16).to_le_bytes());
                run_bytes.extend_from_slice(&(delta as i16).to_le_bytes());
            }
            run_bytes.push(0x00);
            let d_attr_len = (64 + run_bytes.len() + 7) & !7;
            rec[pos..pos + 4].copy_from_slice(&ATTR_DATA.to_le_bytes());
            rec[pos + 4..pos + 8].copy_from_slice(&(d_attr_len as u32).to_le_bytes());
            rec[pos + 8] = 1; // non-resident
            rec[pos + 32..pos + 34].copy_from_slice(&64u16.to_le_bytes());
            rec[pos + 48..pos + 56].copy_from_slice(&real_size.to_le_bytes());
            rec[pos + 64..pos + 64 + run_bytes.len()].copy_from_slice(&run_bytes);
            pos += d_attr_len;
        }

        rec[pos..pos + 4].copy_from_slice(&ATTR_END.to_le_bytes());
        rec
    }

    /// Build a record-zero unnamed $DATA mapping for the synthetic MFT itself.
    /// User-file payload data is never opened or saved by these tests.
    fn make_mft_stream_record(runs: &[(u64, u64)], valid_bytes: u64) -> Vec<u8> {
        let mut record = make_mft_record(1, 5, "$MFT", None, Some((valid_bytes, runs)));
        let mut pos = u16::from_le_bytes(record[20..22].try_into().unwrap()) as usize;
        loop {
            let kind = u32::from_le_bytes(record[pos..pos + 4].try_into().unwrap());
            assert_ne!(kind, ATTR_END);
            let len = u32::from_le_bytes(record[pos + 4..pos + 8].try_into().unwrap()) as usize;
            if kind == ATTR_DATA {
                let clusters: u64 = runs.iter().map(|(_, count)| count).sum();
                record[pos + 16..pos + 24].copy_from_slice(&0u64.to_le_bytes());
                record[pos + 24..pos + 32].copy_from_slice(&(clusters - 1).to_le_bytes());
                record[pos + 40..pos + 48]
                    .copy_from_slice(&(clusters * TEST_CLUSTER as u64).to_le_bytes());
                record[pos + 56..pos + 64].copy_from_slice(&valid_bytes.to_le_bytes());
                let used = pos + len + 4;
                record[24..28].copy_from_slice(&(used as u32).to_le_bytes());
                record[28..32].copy_from_slice(&(TEST_MFT_REC as u32).to_le_bytes());
                break;
            }
            pos += len;
        }
        // Use a nonzero, correctly applied update-sequence number in record zero.
        let usn = [0x34, 0x12];
        record[48..50].copy_from_slice(&usn);
        for (sector, usa_entry) in [(1usize, 50usize), (2, 52)] {
            let off = sector * TEST_SECTOR - 2;
            let saved = [record[off], record[off + 1]];
            record[usa_entry..usa_entry + 2].copy_from_slice(&saved);
            record[off..off + 2].copy_from_slice(&usn);
        }
        record
    }

    fn fixture_mft_physical(runs: &[(u64, u64)], logical_offset: usize) -> usize {
        let mut remaining = logical_offset;
        for &(lcn, clusters) in runs {
            let bytes = clusters as usize * TEST_CLUSTER;
            if remaining < bytes {
                return lcn as usize * TEST_CLUSTER + remaining;
            }
            remaining -= bytes;
        }
        panic!("fixture mapping does not contain logical offset {logical_offset}");
    }

    struct MftAuditReader<'a> {
        data: &'a [u8],
        geom: NtfsGeometry,
        reads: std::cell::RefCell<Vec<(u64, usize)>>,
    }

    impl RawVolumeReader for MftAuditReader<'_> {
        fn geometry(&self) -> NtfsGeometry {
            self.geom
        }

        fn read_exact_at(&self, byte_offset: u64, buf: &mut [u8]) -> io::Result<()> {
            self.reads.borrow_mut().push((byte_offset, buf.len()));
            SliceVolumeReader {
                data: self.data,
                geom: self.geom,
            }
            .read_exact_at(byte_offset, buf)
        }
    }

    /// 64 clusters in memory, exactly 24 logical MFT records, and a known bitmap.
    /// The two layouts differ only in where the logical MFT bytes are stored.
    fn mapped_mft_fixture(
        runs: &[(u64, u64)],
        misplaced_bitmap_decoy: bool,
    ) -> (Vec<u8>, NtfsGeometry, Vec<u8>) {
        let total_clusters = 64;
        let mut data = vec![0; total_clusters as usize * TEST_CLUSTER];
        let valid = 24 * TEST_MFT_REC as u64;
        let geom = NtfsGeometry {
            bytes_per_sector: TEST_SECTOR as u32,
            bytes_per_cluster: TEST_CLUSTER as u32,
            bytes_per_mft_record: TEST_MFT_REC as u32,
            total_clusters,
            mft_start_lcn: runs[0].0,
            mft_valid_bytes: valid,
        };
        let mut bitmap = vec![0xffu8; 8];
        bitmap[40 / 8] &= !(1 << (40 % 8)); // only 40 is unallocated
        let write = |data: &mut [u8], index: usize, record: &[u8]| {
            let logical = index * TEST_MFT_REC;
            let physical = fixture_mft_physical(runs, logical);
            data[physical..physical + TEST_MFT_REC].copy_from_slice(record);
        };
        write(&mut data, 0, &make_mft_stream_record(runs, valid));
        write(&mut data, 5, &make_mft_record(3, 5, ".", None, None));
        write(
            &mut data,
            6,
            &make_mft_record(1, 5, "$Bitmap", Some(&bitmap), None),
        );
        write(
            &mut data,
            16,
            &make_mft_record(3, 5, "Synthetic", None, None),
        );
        write(
            &mut data,
            17,
            &make_mft_record(0, 16, "known-resident.txt", Some(b"known fixture"), None),
        );

        if misplaced_bitmap_decoy {
            let linear = runs[0].0 as usize * TEST_CLUSTER + 6 * TEST_MFT_REC;
            let mapped = fixture_mft_physical(runs, 6 * TEST_MFT_REC);
            assert_ne!(linear, mapped);
            // A valid-looking but unrelated bitmap at the WRONG linear address.
            let mut wrong = vec![0xffu8; 8];
            wrong[41 / 8] &= !(1 << (41 % 8));
            data[linear..linear + TEST_MFT_REC].copy_from_slice(&make_mft_record(
                1,
                5,
                "$Bitmap",
                Some(&wrong),
                None,
            ));
        }
        for cluster in [40usize, 41] {
            let signature = b"%PDF-1.7\nsynthetic signature only\n%%EOF";
            let start = cluster * TEST_CLUSTER;
            data[start..start + signature.len()].copy_from_slice(signature);
        }
        (data, geom, bitmap)
    }

    #[test]
    fn quick_scan_uses_logical_fragmented_mft_stream() {
        // Keep record #6 within the first run, so this tests Quick record traversal
        // rather than depending on the separate Deep bitmap-location regression.
        for runs in [&[(2u64, 6u64)][..], &[(2, 2), (12, 4)][..]] {
            let (data, geom, _) = mapped_mft_fixture(runs, false);
            let reader = MftAuditReader {
                data: &data,
                geom,
                reads: Default::default(),
            };
            let report = quick_scan_mft(&reader, "X", 100).expect("known synthetic MFT map");
            assert_eq!(report.records_or_clusters_scanned, 24);
            assert_eq!(
                report.files.len(), 1,
                "logical record 17 must remain visible when the MFT itself is fragmented; runs={runs:?}"
            );
            let file = &report.files[0];
            assert_eq!(file.mft_record, Some(17));
            assert_eq!(file.name, "known-resident.txt");
            assert_eq!(
                file.original_path.as_deref(),
                Some(r"X:\Synthetic\known-resident.txt")
            );
            assert_eq!(file.size_bytes, 13);
            if runs.len() > 1 {
                let gap_start = 4 * TEST_CLUSTER as u64;
                let gap_end = 12 * TEST_CLUSTER as u64;
                assert!(
                    reader
                        .reads
                        .borrow()
                        .iter()
                        .all(|&(off, len)| off + len as u64 <= gap_start || off >= gap_end),
                    "Quick must not read the physical gap between logical MFT runs"
                );
            }
        }
    }

    #[test]
    fn deep_bitmap_lookup_uses_mft_stream_not_linear_disk_offset() {
        for runs in [&[(2u64, 6u64)][..], &[(2, 1), (10, 5)][..]] {
            let (data, geom, bitmap) = mapped_mft_fixture(runs, runs.len() > 1);
            let reader = MftAuditReader {
                data: &data,
                geom,
                reads: Default::default(),
            };
            let report =
                deep_scan_carve(&reader, "X", 64, 100).expect("known synthetic bitmap map");
            assert_eq!(report.records_or_clusters_scanned, 64);
            assert_eq!(report.files.len(), 1);
            assert_eq!(
                report.files[0].id, "carve-X-40",
                "Deep must read logical record #6 rather than the wrong linear decoy; runs={runs:?}"
            );
            assert_eq!(read_volume_bitmap(&reader).unwrap(), bitmap);
            let mapped = fixture_mft_physical(runs, 6 * TEST_MFT_REC) as u64;
            let reads = reader.reads.borrow();
            assert!(reads
                .iter()
                .any(|&(off, len)| off == mapped && len == TEST_MFT_REC));
            if runs.len() > 1 {
                let linear = (2 * TEST_CLUSTER + 6 * TEST_MFT_REC) as u64;
                assert!(reads
                    .iter()
                    .all(|&(off, len)| off + len as u64 <= linear
                        || off >= linear + TEST_MFT_REC as u64));
            }
        }
    }

    #[test]
    fn mft_stream_reads_across_runs_and_backward_lcn_delta() {
        let runs = [(2, 2), (12, 2), (8, 2)];
        let (mut data, geom, _) = mapped_mft_fixture(&runs, false);
        let cases = [
            (2 * TEST_CLUSTER - 37, 100usize),
            (4 * TEST_CLUSTER - 19, 63usize),
        ];
        for (offset, len) in cases {
            let expected = (0..len)
                .map(|i| (i as u8).wrapping_mul(17))
                .collect::<Vec<_>>();
            for (i, &byte) in expected.iter().enumerate() {
                data[fixture_mft_physical(&runs, offset + i)] = byte;
            }
        }
        let reader = MftAuditReader {
            data: &data,
            geom,
            reads: Default::default(),
        };
        let stream = MftStream::open(&reader).unwrap();
        for (offset, len) in cases {
            let expected = (0..len)
                .map(|i| (i as u8).wrapping_mul(17))
                .collect::<Vec<_>>();
            let mut out = vec![0; len];
            stream.read_at(&reader, offset as u64, &mut out).unwrap();
            assert_eq!(out, expected);
        }
        let reads = reader.reads.borrow();
        assert!(reads.contains(&((4 * TEST_CLUSTER - 37) as u64, 37)));
        assert!(reads.contains(&((12 * TEST_CLUSTER) as u64, 63)));
        assert!(reads.contains(&((14 * TEST_CLUSTER - 19) as u64, 19)));
        assert!(reads.contains(&((8 * TEST_CLUSTER) as u64, 44)));
    }

    #[test]
    fn mft_mapping_rejects_unqualified_root_without_linear_fallback() {
        let (clean, geom, _) = mapped_mft_fixture(&[(2, 6)], false);
        let off = 2 * TEST_CLUSTER;
        let valid = geom.mft_valid_bytes;
        let record = make_mft_stream_record(&[(2, 6)], valid);
        let mut attr_pos = u16::from_le_bytes(record[20..22].try_into().unwrap()) as usize;
        while u32::from_le_bytes(record[attr_pos..attr_pos + 4].try_into().unwrap()) != ATTR_DATA {
            attr_pos +=
                u32::from_le_bytes(record[attr_pos + 4..attr_pos + 8].try_into().unwrap()) as usize;
        }
        let mut missing = record.clone();
        missing[0..4].fill(0);
        let mut wrong_usa = record.clone();
        wrong_usa[TEST_SECTOR - 2] ^= 1;
        let mut attribute_list = record.clone();
        let first = u16::from_le_bytes(attribute_list[20..22].try_into().unwrap()) as usize;
        attribute_list[first..first + 4].copy_from_slice(&0x20u32.to_le_bytes());
        let mut sparse = record.clone();
        sparse[attr_pos + 64] = 0x02;
        let mut wrong_highest = record.clone();
        wrong_highest[attr_pos + 24..attr_pos + 32].copy_from_slice(&4u64.to_le_bytes());
        let mut no_terminator = record;
        no_terminator[attr_pos + 69] = 0x88;
        let variants = [
            ("missing record zero", missing),
            ("wrong fixup", wrong_usa),
            ("attribute list", attribute_list),
            ("sparse run", sparse),
            ("incorrect highest VCN", wrong_highest),
            ("unterminated runlist", no_terminator),
            (
                "incomplete coverage",
                make_mft_stream_record(&[(2, 2)], valid),
            ),
            (
                "overlapping physical runs",
                make_mft_stream_record(&[(2, 2), (3, 4)], valid),
            ),
            (
                "outside physical volume",
                make_mft_stream_record(&[(2, 2), (62, 4)], valid),
            ),
            (
                "wrong bootstrap LCN",
                make_mft_stream_record(&[(4, 6)], valid),
            ),
        ];
        for (label, malformed) in variants {
            let mut data = clean.clone();
            data[off..off + TEST_MFT_REC].copy_from_slice(&malformed);
            let reader = MftAuditReader {
                data: &data,
                geom,
                reads: Default::default(),
            };
            let error = quick_scan_mft(&reader, "X", 100).expect_err(label);
            let incomplete = error
                .get_ref()
                .and_then(|inner| inner.downcast_ref::<QuickScanIncomplete>())
                .expect("failed mapping must preserve typed Quick progress");
            assert_eq!(incomplete.records_scanned, 0, "{label}");
            assert_eq!(incomplete.records_planned, 24, "{label}");
            assert!(deep_scan_carve(&reader, "X", 64, 100).is_err(), "{label}");
            assert_eq!(
                *reader.reads.borrow(),
                vec![(off as u64, TEST_MFT_REC); 2],
                "{label}"
            );
        }
    }

    /// Creates a synthetic 64-cluster NTFS volume image with MFT starting at cluster 2.
    fn build_synthetic_ntfs_volume() -> (Vec<u8>, NtfsGeometry, Vec<u8>, Vec<u8>) {
        let total_clusters = 64u64;
        let mut vol = vec![0u8; (total_clusters as usize) * TEST_CLUSTER];
        let mft_start_lcn = 2u64;
        let mft_records = 24u64;

        // Bitmap: mark clusters 0..=15 as allocated, cluster 20..21 free (recoverable file),
        // cluster 25 allocated (overwritten file), cluster 30 free + 31 allocated (partial),
        // clusters 40..44 free (carved signatures).
        let mut bitmap = vec![0u8; 8];
        for c in 0..16u64 {
            bitmap[(c / 8) as usize] |= 1u8 << (c % 8);
        }
        // Mark cluster 25 allocated (overwritten!)
        bitmap[(25 / 8) as usize] |= 1u8 << (25 % 8);
        // Mark cluster 31 allocated (second half of partial file overwritten!)
        bitmap[(31 / 8) as usize] |= 1u8 << (31 % 8);

        let write_mft = |vol: &mut [u8], idx: u64, rec: &[u8]| {
            let off = (mft_start_lcn as usize) * TEST_CLUSTER + (idx as usize) * TEST_MFT_REC;
            vol[off..off + TEST_MFT_REC].copy_from_slice(rec);
        };

        // Record #0: the contiguous logical $MFT stream itself.
        let mft_valid_bytes = mft_records * TEST_MFT_REC as u64;
        write_mft(
            &mut vol,
            0,
            &make_mft_stream_record(
                &[(mft_start_lcn, mft_valid_bytes.div_ceil(TEST_CLUSTER as u64))],
                mft_valid_bytes,
            ),
        );
        // Record #5: Root dir
        write_mft(&mut vol, 5, &make_mft_record(0x0003, 5, ".", None, None));
        // Record #6: $Bitmap (resident)
        write_mft(
            &mut vol,
            6,
            &make_mft_record(0x0001, 5, "$Bitmap", Some(&bitmap), None),
        );
        // Record #16: Active directory "Documents"
        write_mft(
            &mut vol,
            16,
            &make_mft_record(0x0003, 5, "Documents", None, None),
        );

        // Record #17: Deleted RESIDENT file (in_use = 0)
        let resident_payload =
            b"Fadda v1.8 secret resident notes after Recycle Bin empty!".to_vec();
        write_mft(
            &mut vol,
            17,
            &make_mft_record(0x0000, 16, "notes.txt", Some(&resident_payload), None),
        );

        // Record #18: Deleted NON-RESIDENT file at clusters 20..22 (both FREE -> Recoverable)
        let mut nonres_payload = vec![0xABu8; 5000];
        nonres_payload[0..12].copy_from_slice(b"FADDA_REPORT");
        let c20 = 20 * TEST_CLUSTER;
        vol[c20..c20 + nonres_payload.len()].copy_from_slice(&nonres_payload);
        write_mft(
            &mut vol,
            18,
            &make_mft_record(
                0x0000,
                16,
                "report.pdf",
                None,
                Some((nonres_payload.len() as u64, &[(20, 2)])),
            ),
        );

        // Record #19: Deleted file whose cluster 25 was OVERWRITTEN (allocated -> Unrecoverable)
        write_mft(
            &mut vol,
            19,
            &make_mft_record(
                0x0000,
                16,
                "overwritten.docx",
                None,
                Some((3000, &[(25, 1)])),
            ),
        );

        // Record #20: Deleted file spanning clusters 30 (free) and 31 (allocated) -> PartiallyOverwritten
        write_mft(
            &mut vol,
            20,
            &make_mft_record(
                0x0000,
                16,
                "partial_video.mp4",
                None,
                Some((6000, &[(30, 2)])),
            ),
        );

        // Unallocated cluster 40: Carved JPEG
        let mut jpeg = vec![
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00,
        ];
        jpeg.extend_from_slice(&[0x11, 0x22, 0x33, 0x44, 0xFF, 0xD9]);
        vol[40 * TEST_CLUSTER..40 * TEST_CLUSTER + jpeg.len()].copy_from_slice(&jpeg);

        // Unallocated cluster 41: Carved PDF
        let pdf = b"%PDF-1.7\n1 0 obj<<>>endobj\n%%EOF";
        vol[41 * TEST_CLUSTER..41 * TEST_CLUSTER + pdf.len()].copy_from_slice(pdf);

        // Unallocated cluster 42: Carved PNG
        let png = png_test_bytes(concat!(
            "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000f494441547801010400fbff",
            "0011223300ae0067783b2eaa0000000049454e44ae426082",
        ));
        vol[42 * TEST_CLUSTER..42 * TEST_CLUSTER + png.len()].copy_from_slice(&png);

        let geom = NtfsGeometry {
            bytes_per_sector: TEST_SECTOR as u32,
            bytes_per_cluster: TEST_CLUSTER as u32,
            bytes_per_mft_record: TEST_MFT_REC as u32,
            total_clusters,
            mft_start_lcn,
            mft_valid_bytes: mft_records * TEST_MFT_REC as u64,
        };
        (vol, geom, resident_payload, nonres_payload)
    }

    fn assert_quick_scan_incomplete(error: &io::Error, scanned: u64, planned: u64) {
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
        let outcome = error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<QuickScanIncomplete>())
            .expect("Quick scan error should retain structured progress");
        assert_eq!(outcome.records_scanned, scanned);
        assert_eq!(outcome.records_planned, planned);
        let source = std::error::Error::source(outcome)
            .and_then(|source| source.downcast_ref::<io::Error>())
            .expect("Quick scan error should retain the original I/O error");
        assert_eq!(source.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn quick_scan_progress_requires_typed_error_not_identical_message() {
        let typed = io::Error::new(
            io::ErrorKind::UnexpectedEof,
            QuickScanIncomplete {
                records_scanned: 2,
                records_planned: 7,
                source: io::Error::new(io::ErrorKind::UnexpectedEof, "synthetic read failed"),
            },
        );
        let opaque = io::Error::new(typed.kind(), typed.to_string());
        assert_eq!(typed.kind(), opaque.kind());
        assert_eq!(typed.to_string(), opaque.to_string());
        assert_quick_scan_incomplete(&typed, 2, 7);
        assert!(opaque
            .get_ref()
            .and_then(|detail| detail.downcast_ref::<QuickScanIncomplete>())
            .is_none());
    }

    #[test]
    fn quick_scan_read_failure_in_first_batch_is_incomplete_not_empty_success() {
        let (vol, geom, _, _) = build_synthetic_ntfs_volume();
        let mft_base = (geom.mft_start_lcn * u64::from(geom.bytes_per_cluster)) as usize;
        let reader = SliceVolumeReader {
            data: &vol[..mft_base + 17 * TEST_MFT_REC],
            geom,
        };

        let error = quick_scan_mft(&reader, "X", 100).expect_err("truncated first batch");
        assert_quick_scan_incomplete(&error, 0, 24);
    }

    #[test]
    fn quick_scan_read_failure_after_complete_batch_counts_exact_prefix() {
        let (mut vol, mut geom, _, _) = build_synthetic_ntfs_volume();
        let mft_base = (geom.mft_start_lcn * u64::from(geom.bytes_per_cluster)) as usize;
        let chunk_bytes = 4 * 1024 * 1024;
        let complete_records = (chunk_bytes / TEST_MFT_REC) as u64;
        let total_records = complete_records + 2;
        geom.mft_valid_bytes = total_records * TEST_MFT_REC as u64;
        // Include the first complete batch and only one of two final records.
        vol.resize(mft_base + chunk_bytes + TEST_MFT_REC, 0);
        // Geometry describes the declared complete volume/map; the reader
        // deliberately exposes a truncated byte slice for the I/O failure.
        let clusters = geom.mft_valid_bytes.div_ceil(TEST_CLUSTER as u64);
        geom.total_clusters = geom.mft_start_lcn + clusters;
        let record_zero =
            make_mft_stream_record(&[(geom.mft_start_lcn, clusters)], geom.mft_valid_bytes);
        vol[mft_base..mft_base + TEST_MFT_REC].copy_from_slice(&record_zero);
        let reader = SliceVolumeReader { data: &vol, geom };

        let error = quick_scan_mft(&reader, "X", 100).expect_err("truncated second batch");
        assert_quick_scan_incomplete(&error, complete_records, total_records);
    }

    #[test]
    fn quick_scan_completed_without_observations_reports_all_records_examined() {
        let (mut vol, geom, _, _) = build_synthetic_ntfs_volume();
        let mft_base = (geom.mft_start_lcn * u64::from(geom.bytes_per_cluster)) as usize;
        vol[mft_base + 17 * TEST_MFT_REC..mft_base + 21 * TEST_MFT_REC].fill(0);
        let reader = SliceVolumeReader { data: &vol, geom };

        let report = quick_scan_mft(&reader, "X", 100).expect("complete empty observation set");
        assert_eq!(report.records_or_clusters_scanned, 24);
        assert!(report.files.is_empty());
        assert_eq!(report.recoverable_count, 0);
        assert_eq!(report.partial_count, 0);
        assert_eq!(report.unrecoverable_count, 0);
    }

    #[test]
    fn quick_scan_recovers_resident_and_nonresident_files_byte_identical() {
        let (vol, geom, resident_payload, nonres_payload) = build_synthetic_ntfs_volume();
        let reader = SliceVolumeReader { data: &vol, geom };

        let report = quick_scan_mft(&reader, "X", 100).expect("quick scan should succeed");
        assert_eq!(report.recoverable_count, 2);
        assert_eq!(report.partial_count, 1);
        assert_eq!(report.unrecoverable_count, 1);

        let notes = report
            .files
            .iter()
            .find(|f| f.name == "notes.txt")
            .expect("notes.txt found");
        assert_eq!(notes.recoverability, Recoverability::Recoverable);
        assert!(notes.note_ar.contains("المحتوى الأساسي"));
        assert!(notes.note_ar.contains("ما اتقارنتش بالأصل"));
        assert_eq!(
            notes.original_path.as_deref(),
            Some(r"X:\Documents\notes.txt")
        );

        let pdf = report
            .files
            .iter()
            .find(|f| f.name == "report.pdf")
            .expect("report.pdf found");
        assert_eq!(pdf.recoverability, Recoverability::Recoverable);
        let preview = signatures::preview_entry_summary(pdf);
        assert!(preview.contains("المحتوى الأساسي"));
        assert!(preview.contains("دليل الفحص"));
        assert!(preview.contains("ما اتقارنش بالأصل"));
        assert_eq!(
            pdf.original_path.as_deref(),
            Some(r"X:\Documents\report.pdf")
        );

        let out_dir = std::env::temp_dir().join(format!(
            "fadda_undelete_out_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        fs::create_dir(&out_dir).expect("fresh test output directory");
        let existing = ["notes.txt", "notes_1.txt", "report.pdf", "report_1.pdf"];
        for name in existing {
            File::create_new(out_dir.join(name))
                .unwrap()
                .write_all(b"keep existing")
                .unwrap();
        }

        // The production resident entry point needs no live source; the other uses only slices.
        let mut short_resident = notes.clone();
        short_resident.payload = PayloadLocation::Resident(Vec::new());
        let error = recover_entry_from_drive(&short_resident, &out_dir)
            .expect_err("a short resident payload must not be exported");
        assert!(error.contains("بيانات الملف غير مكتملة"), "{error}");
        assert!(!out_dir.join("notes_2.txt").exists());

        let r1 = recover_entry_from_drive(notes, &out_dir).expect("recover resident");
        assert_eq!(r1.output_path, out_dir.join("notes_2.txt"));
        assert_eq!(fs::read(&r1.output_path).unwrap(), resident_payload);
        assert_eq!(r1.sha256, sha256_hex(&resident_payload));

        let r2 = recover_entry_to_dir(&reader, pdf, &out_dir).expect("recover non-resident");
        assert_eq!(r2.output_path, out_dir.join("report_2.pdf"));
        assert_eq!(fs::read(&r2.output_path).unwrap(), nonres_payload);
        assert_eq!(r2.sha256, sha256_hex(&nonres_payload));
        for name in existing {
            assert_eq!(fs::read(out_dir.join(name)).unwrap(), b"keep existing");
        }

        let _ = fs::remove_dir_all(&out_dir);
    }

    fn synthetic_unnamed_data_offset(record: &[u8]) -> usize {
        let mut pos = u16::from_le_bytes(record[20..22].try_into().unwrap()) as usize;
        loop {
            let kind = u32::from_le_bytes(record[pos..pos + 4].try_into().unwrap());
            assert_ne!(kind, ATTR_END);
            if kind == ATTR_DATA && record[pos + 9] == 0 {
                return pos;
            }
            pos += u32::from_le_bytes(record[pos + 4..pos + 8].try_into().unwrap()) as usize;
        }
    }

    fn inspect_unsupported_stream_fixture(record: Vec<u8>) -> DeletedFileEntry {
        let (mut volume, geom, _, _) = build_synthetic_ntfs_volume();
        let offset = geom.mft_start_lcn as usize * TEST_CLUSTER + 21 * TEST_MFT_REC;
        volume[offset..offset + TEST_MFT_REC].copy_from_slice(&record);
        let reader = SliceVolumeReader {
            data: &volume,
            geom,
        };
        quick_scan_mft(&reader, "X", 100)
            .expect("bounded synthetic Quick metadata review")
            .files
            .into_iter()
            .find(|entry| entry.mft_record == Some(21))
            .expect("unsupported stream must remain metadata-visible")
    }

    fn assert_metadata_only(entry: &DeletedFileEntry, size: u64, case: &str) {
        assert_eq!(entry.name, "flagged.txt");
        assert_eq!(
            entry.original_path.as_deref(),
            Some(r"X:\Documents\flagged.txt")
        );
        assert_eq!(entry.size_bytes, size);
        assert_eq!(entry.mft_record, Some(21));
        assert_eq!(
            entry.recoverability,
            Recoverability::Unrecoverable,
            "unsupported unnamed DATA must be review-only: {case}"
        );
        assert_eq!(entry.payload, PayloadLocation::Missing, "{case}");
        assert_eq!(entry.total_clusters, 0, "{case}");
        assert_eq!(entry.overwritten_clusters, 0, "{case}");
        assert!(entry.note_ar.contains("الحفظ غير متاح"), "{case}");
    }

    fn flagged_resident_record(flags: u16) -> Vec<u8> {
        let mut record = make_mft_record(0, 16, "flagged.txt", Some(b"fixture only"), None);
        let pos = synthetic_unnamed_data_offset(&record);
        record[pos + 12..pos + 14].copy_from_slice(&flags.to_le_bytes());
        record
    }

    fn flagged_nonresident_record(flags: u16) -> Vec<u8> {
        let mut record = make_mft_record(0, 16, "flagged.txt", None, Some((5000, &[(20, 2)])));
        let pos = synthetic_unnamed_data_offset(&record);
        record[pos + 12..pos + 14].copy_from_slice(&flags.to_le_bytes());
        record
    }

    #[test]
    fn quick_resident_unsupported_data_flags_are_review_only() {
        for flags in [
            0x0001u16, 0x0002, 0x0080, 0x00ff, 0x0100, 0x2000, 0x4000, 0x8000, 0xc001, 0xffff,
        ] {
            let entry = inspect_unsupported_stream_fixture(flagged_resident_record(flags));
            assert_metadata_only(&entry, 12, &format!("resident flags {flags:#06x}"));
        }
    }

    #[test]
    fn quick_nonresident_unsupported_data_flags_are_review_only() {
        for flags in [
            0x0001u16, 0x0002, 0x0080, 0x00ff, 0x0100, 0x2000, 0x4000, 0x8000, 0xc001, 0xffff,
        ] {
            let entry = inspect_unsupported_stream_fixture(flagged_nonresident_record(flags));
            assert_metadata_only(&entry, 5000, &format!("nonresident flags {flags:#06x}"));
        }
    }

    #[test]
    fn quick_nonzero_compression_unit_without_flags_is_review_only() {
        let mut record = flagged_nonresident_record(0);
        let pos = synthetic_unnamed_data_offset(&record);
        record[pos + 34..pos + 36].copy_from_slice(&4u16.to_le_bytes());
        let entry = inspect_unsupported_stream_fixture(record);
        assert_metadata_only(&entry, 5000, "nonzero compression unit despite clear flags");
    }

    #[test]
    fn quick_explicit_sparse_run_without_flag_is_review_only() {
        let mut record = make_mft_record(
            0,
            16,
            "flagged.txt",
            None,
            Some((8192, &[(20, 1), (21, 1)])),
        );
        let pos = synthetic_unnamed_data_offset(&record);
        let offset = u16::from_le_bytes(record[pos + 32..pos + 34].try_into().unwrap()) as usize;
        // One ordinary allocated cluster, then an explicit sparse run (offset width zero).
        // No read or reconstruction of either stream is performed by this test.
        let pairs = [0x22, 1, 0, 20, 0, 0x01, 1, 0];
        record[pos + offset..pos + offset + pairs.len()].copy_from_slice(&pairs);
        let entry = inspect_unsupported_stream_fixture(record);
        assert_metadata_only(&entry, 8192, "explicit sparse run despite clear flags");
    }

    #[test]
    fn quick_unknown_data_form_is_review_only() {
        let mut record = flagged_nonresident_record(0);
        let pos = synthetic_unnamed_data_offset(&record);
        record[pos + 8] = 2; // Neither documented resident nor nonresident form.
        let entry = inspect_unsupported_stream_fixture(record);
        assert_eq!(entry.name, "flagged.txt");
        assert_eq!(entry.mft_record, Some(21));
        assert_eq!(
            entry.recoverability,
            Recoverability::Unrecoverable,
            "unsupported unnamed DATA must be review-only: unknown form"
        );
        assert_eq!(entry.payload, PayloadLocation::Missing);
    }

    #[test]
    fn quick_unsupported_unnamed_data_cannot_be_overridden_by_later_ordinary() {
        let mut record = flagged_resident_record(0x4000);
        let pos = synthetic_unnamed_data_offset(&record);
        let length = u32::from_le_bytes(record[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let mut later = record[pos..pos + length].to_vec();
        later[12..14].copy_from_slice(&0u16.to_le_bytes());
        let end = pos + length;
        record[end..end + length].copy_from_slice(&later);
        record[end + length..end + length + 4].copy_from_slice(&ATTR_END.to_le_bytes());
        let entry = inspect_unsupported_stream_fixture(record);
        assert_metadata_only(
            &entry,
            12,
            "later ordinary unnamed DATA cannot clear unsupported admission",
        );
    }

    #[test]
    fn quick_ordinary_unnamed_data_and_ignored_named_stream_remain_supported() {
        let resident = inspect_unsupported_stream_fixture(flagged_resident_record(0));
        assert_eq!(resident.size_bytes, 12);
        assert_eq!(resident.recoverability, Recoverability::Recoverable);
        assert_eq!(
            resident.payload,
            PayloadLocation::Resident(b"fixture only".to_vec())
        );
        let nonresident = inspect_unsupported_stream_fixture(flagged_nonresident_record(0));
        assert_eq!(nonresident.size_bytes, 5000);
        assert_eq!(nonresident.recoverability, Recoverability::Recoverable);
        assert_eq!(
            nonresident.payload,
            PayloadLocation::DataRuns(vec![(20, 2)])
        );

        let mut record = flagged_resident_record(0);
        let pos = synthetic_unnamed_data_offset(&record);
        let length = u32::from_le_bytes(record[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let end = pos + length;
        // A distinct named resident stream is not the reviewed unnamed main stream.
        let mut named = [0u8; 40];
        named[..4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        named[4..8].copy_from_slice(&40u32.to_le_bytes());
        named[9] = 1;
        named[10..12].copy_from_slice(&24u16.to_le_bytes());
        named[12..14].copy_from_slice(&0x4000u16.to_le_bytes());
        named[16..20].copy_from_slice(&1u32.to_le_bytes());
        named[20..22].copy_from_slice(&32u16.to_le_bytes());
        named[24..26].copy_from_slice(&u16::from(b'n').to_le_bytes());
        named[32] = b'X';
        record[end..end + named.len()].copy_from_slice(&named);
        record[end + named.len()..end + named.len() + 4].copy_from_slice(&ATTR_END.to_le_bytes());
        let with_named = inspect_unsupported_stream_fixture(record);
        assert_eq!(with_named.size_bytes, 12);
        assert_eq!(with_named.recoverability, Recoverability::Recoverable);
        assert_eq!(
            with_named.payload,
            PayloadLocation::Resident(b"fixture only".to_vec())
        );
    }

    #[test]
    fn quick_malformed_ordinary_mapping_pairs_are_review_only() {
        for pairs in [
            vec![0x20, 1, 0, 0],                    // zero length-width
            vec![0x92, 1, 0, 0],                    // unsupported offset width
            vec![0x22, 0, 0, 20, 0, 0],             // zero cluster count
            vec![0x22, 1, 0, 0xff, 0xff, 0],        // negative first LCN
            vec![0x22, 1, 0, 0, 0, 0],              // zero LCN is not ordinary file data
            vec![0x11, 1, 20, 0x11, 1, 1, 0x11, 1], // truncated mapping pair
        ] {
            let mut record = flagged_nonresident_record(0);
            let pos = synthetic_unnamed_data_offset(&record);
            let length = u32::from_le_bytes(record[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let offset =
                u16::from_le_bytes(record[pos + 32..pos + 34].try_into().unwrap()) as usize;
            let runlist = &mut record[pos + offset..pos + length];
            runlist.fill(0xff);
            runlist[..pairs.len()].copy_from_slice(&pairs);
            let entry = inspect_unsupported_stream_fixture(record);
            assert_metadata_only(
                &entry,
                5000,
                &format!("unsupported mapping pairs {pairs:?}"),
            );
        }
    }

    #[test]
    fn quick_ordinary_fragmented_user_stream_run_order_remains_supported() {
        let runs = [(48, 2), (22, 1), (57, 1)];
        let size = (3 * TEST_CLUSTER + 137) as u64;
        let entry = inspect_unsupported_stream_fixture(make_mft_record(
            0,
            16,
            "flagged.txt",
            None,
            Some((size, &runs)),
        ));
        assert_eq!(entry.name, "flagged.txt");
        assert_eq!(entry.mft_record, Some(21));
        assert_eq!(entry.size_bytes, size);
        assert_eq!(entry.recoverability, Recoverability::Recoverable);
        assert_eq!(entry.payload, PayloadLocation::DataRuns(runs.to_vec()));
    }

    #[test]
    fn recovery_output_name_must_be_an_ordinary_windows_leaf() {
        for name in ["notes.txt", "ملف.txt", ".config", "COM10.txt"] {
            assert!(supported_recovery_leaf(name), "{name:?}");
        }
        for name in [
            "",
            ".",
            "..",
            " file.txt",
            "file.txt ",
            "file.",
            r"subdir\file.txt",
            "subdir/file.txt",
            "file.txt:stream",
            "file\t.txt",
            "NUL.txt",
            "cOn.tar.gz",
            "CON .txt",
            "LPT².log",
            "CONOUT$",
        ] {
            assert!(!supported_recovery_leaf(name), "{name:?}");
        }
    }

    #[test]
    fn short_nonresident_extent_fails_before_output() {
        let (vol, geom, _, _) = build_synthetic_ntfs_volume();
        let reader = SliceVolumeReader { data: &vol, geom };
        let mut entry = quick_scan_mft(&reader, "X", 100)
            .unwrap()
            .files
            .into_iter()
            .find(|entry| entry.name == "report.pdf")
            .unwrap();
        assert_eq!(entry.size_bytes, 5000);
        entry.payload = PayloadLocation::DataRuns(vec![(20, 1)]);

        // The fabricated stream covers 4096 bytes, not the declared 5000.
        // A NUL path cannot open a real destination even if the guard regresses.
        let error = recover_entry_to_dir(&reader, &entry, Path::new("\0"))
            .expect_err("short nonresident payload must be rejected before output");
        assert!(error.contains("بيانات الملف غير مكتملة"), "{error}");
    }

    #[test]
    fn overwritten_file_is_reported_unrecoverable_and_never_falsely_recovered() {
        let (vol, geom, _, _) = build_synthetic_ntfs_volume();
        let reader = SliceVolumeReader { data: &vol, geom };

        let report = quick_scan_mft(&reader, "X", 100).unwrap();
        let ov = report
            .files
            .iter()
            .find(|f| f.name == "overwritten.docx")
            .expect("overwritten.docx must appear with honest verdict");
        assert_eq!(ov.recoverability, Recoverability::Unrecoverable);
        assert_eq!(ov.overwritten_clusters, 1);
        assert_eq!(ov.total_clusters, 1);

        let out_dir = std::env::temp_dir().join("fadda_undelete_refuse_ov");
        let err = recover_entry_to_dir(&reader, ov, &out_dir)
            .expect_err("must refuse recovering completely overwritten file");
        assert!(err.contains("غير قابل للاستعادة"));
    }

    #[test]
    fn unreadable_bitmap_never_labels_nonresident_files_recoverable() {
        let (mut vol, geom, _, _) = build_synthetic_ntfs_volume();
        // Corrupt MFT record #6 ($Bitmap) so read_volume_bitmap fails
        let bitmap_rec_off = (geom.mft_start_lcn * geom.bytes_per_cluster as u64) as usize
            + (MFT_BITMAP_RECORD_INDEX as usize) * (geom.bytes_per_mft_record as usize);
        vol[bitmap_rec_off..bitmap_rec_off + 4].copy_from_slice(b"BAAD");

        let reader = SliceVolumeReader { data: &vol, geom };
        let report = quick_scan_mft(&reader, "X", 100).expect("quick scan still completes");
        let pdf = report
            .files
            .iter()
            .find(|f| f.name == "report.pdf")
            .expect("report.pdf found");
        assert_ne!(
            pdf.recoverability,
            Recoverability::Recoverable,
            "non-resident file MUST NOT be labeled Recoverable when $Bitmap is unreadable"
        );
        assert!(pdf.note_ar.contains("$Bitmap"));

        assert!(
            deep_scan_carve(&reader, "X", 64, 100).is_err(),
            "deep scan must fail-closed when $Bitmap is unreadable"
        );
    }

    #[test]
    fn partially_overwritten_file_is_reported_honestly() {
        let (vol, geom, _, _) = build_synthetic_ntfs_volume();
        let reader = SliceVolumeReader { data: &vol, geom };

        let report = quick_scan_mft(&reader, "C", 100).unwrap();
        let partial = report
            .files
            .iter()
            .find(|f| f.name == "partial_video.mp4")
            .expect("partial_video.mp4 found");
        assert_eq!(partial.recoverability, Recoverability::PartiallyOverwritten);
        assert_eq!(partial.total_clusters, 2);
        assert_eq!(partial.overwritten_clusters, 1);
    }

    #[test]
    fn deep_preview_describes_estimated_fragment_without_claiming_extraction() {
        // CarvedSpan stores only a location and estimate; this sample has no bytes.
        let candidate = DeletedFileEntry {
            id: "synthetic-deep-7".into(),
            source_drive: "X".into(),
            mft_record: None,
            name: "synthetic-fragment.pdf".into(),
            original_path: None,
            extension: "pdf".into(),
            category: "document".into(),
            size_bytes: 512,
            modified_unix_secs: 0,
            scan_source: ScanSource::DeepCarve,
            recoverability: Recoverability::Recoverable,
            total_clusters: 1,
            overwritten_clusters: 0,
            note_ar: DEEP_CARVE_NOTE_AR.into(),
            payload: PayloadLocation::CarvedSpan {
                cluster_offset: 7,
                byte_length: 512,
            },
        };

        assert_eq!(
            candidate.note_ar,
            "مقطع محتمل حسب التوقيع؛ الاسم والمجلد الأصليين مش معروفين."
        );
        assert_eq!(
            preview_entry_summary(&candidate),
            concat!(
                "توقيع محتمل (PDF) عند الكتلة #7. طول المقطع المقدّر: 512 بايت.\n",
                "حجم الملف الأصلي مش معروف، والمقطع ما اتقارنش بالأصل.\n",
                "مقطع محتمل حسب التوقيع؛ الاسم والمجلد الأصليين مش معروفين."
            )
        );
    }

    #[test]
    fn deep_scan_carves_signatures_from_unallocated_clusters_only() {
        let (vol, geom, _, _) = build_synthetic_ntfs_volume();
        let reader = SliceVolumeReader { data: &vol, geom };

        let report = deep_scan_carve(&reader, "C", 64, 100).expect("deep scan should succeed");
        let exts: Vec<&str> = report.files.iter().map(|f| f.extension.as_str()).collect();
        assert!(exts.contains(&"jpg"), "must carve JPEG");
        assert!(exts.contains(&"pdf"), "must carve PDF");
        assert!(exts.contains(&"png"), "must carve PNG");
        for f in &report.files {
            assert_eq!(f.scan_source, ScanSource::DeepCarve);
            assert!(
                f.original_path.is_none(),
                "carved files must honestly report no original path"
            );
            assert!(f.name.starts_with("carved_cluster_"));
        }
    }

    fn synthetic_admission_entry(
        recoverability: Recoverability,
        payload: PayloadLocation,
    ) -> DeletedFileEntry {
        DeletedFileEntry {
            id: "synthetic-admission".into(),
            source_drive: "X".into(),
            mft_record: None,
            name: "synthetic-admission.bin".into(),
            original_path: None,
            extension: "bin".into(),
            category: "Other".into(),
            size_bytes: 12,
            modified_unix_secs: 0,
            scan_source: ScanSource::QuickMft,
            recoverability,
            total_clusters: 1,
            overwritten_clusters: 0,
            note_ar: "Synthetic metadata only".into(),
            payload,
        }
    }

    #[test]
    fn high_level_admission_denies_before_reader_or_resident_dispatch() {
        use std::cell::Cell;

        let dest = Path::new(r"G:\Synthetic");
        let denied_status = format!(
            "الملف «{}» غير قابل للاستعادة من نتيجة الفحص الحالية؛ لم نحفظ نسخة",
            "synthetic-admission.bin"
        );
        let no_payload = "لا توجد بيانات قابلة للقراءة لهذا الملف";
        let cases = [
            (
                Recoverability::Unrecoverable,
                PayloadLocation::Missing,
                denied_status.as_str(),
            ),
            (
                Recoverability::Unrecoverable,
                PayloadLocation::Resident(vec![b'A'; 12]),
                denied_status.as_str(),
            ),
            (
                Recoverability::Unrecoverable,
                PayloadLocation::DataRuns(vec![(3, 1)]),
                denied_status.as_str(),
            ),
            (
                Recoverability::Unrecoverable,
                PayloadLocation::CarvedSpan {
                    cluster_offset: 3,
                    byte_length: 12,
                },
                denied_status.as_str(),
            ),
            (
                Recoverability::Recoverable,
                PayloadLocation::Missing,
                no_payload,
            ),
            (
                Recoverability::PartiallyOverwritten,
                PayloadLocation::Missing,
                no_payload,
            ),
        ];
        for (recoverability, payload, expected) in cases {
            let entry = synthetic_admission_entry(recoverability, payload);
            let open_attempts = Cell::new(0usize);
            let resident_dispatches = Cell::new(0usize);
            let error = with_recovery_admission(&entry, dest, |candidate, _| {
                // Inert counters only. No actual reader, writer or live wrapper.
                if matches!(&candidate.payload, PayloadLocation::Resident(_)) {
                    resident_dispatches.set(resident_dispatches.get() + 1);
                } else {
                    open_attempts.set(open_attempts.get() + 1);
                }
                Ok(())
            })
            .expect_err("known unavailable data cannot enter dispatch");
            assert_eq!(error, expected);
            assert_eq!((open_attempts.get(), resident_dispatches.get()), (0, 0));
        }

        // Reuse the exact current destination validator and preserve its priority,
        // even when an entry is independently unavailable.
        let same_drive = Path::new(r"x:\Synthetic");
        for (status, payload) in [
            (
                Recoverability::Recoverable,
                PayloadLocation::Resident(vec![b'B'; 12]),
            ),
            (
                Recoverability::Recoverable,
                PayloadLocation::DataRuns(vec![(3, 1)]),
            ),
            (Recoverability::Unrecoverable, PayloadLocation::Missing),
        ] {
            let entry = synthetic_admission_entry(status, payload);
            let expected =
                validate_recovery_destination(&entry.source_drive, same_drive).unwrap_err();
            let dispatches = Cell::new(0usize);
            let error = with_recovery_admission(&entry, same_drive, |_, _| {
                dispatches.set(dispatches.get() + 1);
                Ok(())
            })
            .unwrap_err();
            assert_eq!(error, expected);
            assert_eq!(dispatches.get(), 0);
        }

        let mut invalid_source = synthetic_admission_entry(
            Recoverability::Recoverable,
            PayloadLocation::Resident(vec![b'C'; 12]),
        );
        invalid_source.source_drive.clear();
        let expected =
            validate_recovery_destination(&invalid_source.source_drive, dest).unwrap_err();
        let dispatches = Cell::new(0usize);
        let error = with_recovery_admission(&invalid_source, dest, |_, _| {
            dispatches.set(dispatches.get() + 1);
            Ok(())
        })
        .unwrap_err();
        assert_eq!(error, expected);
        assert_eq!(dispatches.get(), 0);
    }

    #[test]
    fn high_level_admission_passes_eligible_inputs_once_to_model_only() {
        use std::cell::Cell;

        let dest = Path::new(r"G:\Synthetic");
        for status in [
            Recoverability::Recoverable,
            Recoverability::PartiallyOverwritten,
        ] {
            for payload in [
                PayloadLocation::Resident(vec![b'A'; 12]),
                PayloadLocation::DataRuns(vec![(3, 1)]),
                PayloadLocation::CarvedSpan {
                    cluster_offset: 3,
                    byte_length: 12,
                },
            ] {
                let entry = synthetic_admission_entry(status, payload);
                let open_attempts = Cell::new(0usize);
                let resident_dispatches = Cell::new(0usize);
                let resident = matches!(&entry.payload, PayloadLocation::Resident(_));
                let result = with_recovery_admission(&entry, dest, |candidate, checked_dest| {
                    assert!(std::ptr::eq(candidate, &entry));
                    assert_eq!(checked_dest, dest);
                    if resident {
                        resident_dispatches.set(resident_dispatches.get() + 1);
                    } else {
                        open_attempts.set(open_attempts.get() + 1);
                    }
                    Ok("model only")
                })
                .unwrap();
                assert_eq!(result, "model only");
                assert_eq!(
                    (open_attempts.get(), resident_dispatches.get()),
                    if resident { (0, 1) } else { (1, 0) }
                );
            }
        }
        let entry = synthetic_admission_entry(
            Recoverability::Recoverable,
            PayloadLocation::DataRuns(vec![(3, 1)]),
        );
        let attempts = Cell::new(0usize);
        let error = with_recovery_admission(&entry, dest, |_, _| {
            attempts.set(attempts.get() + 1);
            Err::<(), String>("synthetic dispatch error".into())
        })
        .unwrap_err();
        assert_eq!(attempts.get(), 1);
        assert_eq!(error, "synthetic dispatch error");
    }

    #[test]
    fn recovery_refuses_same_drive_destination() {
        let err = validate_recovery_destination("C", Path::new(r"C:\Recovered"))
            .expect_err("same-drive destination must be refused");
        assert!(err.contains("ممنوع"));

        assert!(validate_recovery_destination("C", Path::new(r"G:\Recovered")).is_ok());
        assert!(validate_recovery_destination("G", Path::new(r"D:\Recovered")).is_ok());
    }

    #[test]
    fn quick_scan_recovers_fragmented_nonresident_stream_in_logical_order() {
        let (mut vol, geom, _, _) = build_synthetic_ntfs_volume();
        let runs = [(48, 2), (22, 1), (57, 1)];
        let logical_size = 3 * TEST_CLUSTER + 137;

        // Lay out distinct bytes in physical order; the second extent goes backwards.
        for (lcn, byte) in [(22, b'C'), (48, b'A'), (49, b'B'), (57, b'D')] {
            vol[lcn * TEST_CLUSTER..(lcn + 1) * TEST_CLUSTER].fill(byte);
        }
        vol[57 * TEST_CLUSTER + 137..58 * TEST_CLUSTER].fill(b'#');
        let record = make_mft_record(
            0,
            16,
            "fragmented.bin",
            None,
            Some((logical_size as u64, &runs)),
        );
        let offset = geom.mft_start_lcn as usize * TEST_CLUSTER + 21 * TEST_MFT_REC;
        vol[offset..offset + TEST_MFT_REC].copy_from_slice(&record);

        let temp = std::env::temp_dir();
        let source = if extract_drive_letter_opt(&temp).as_deref() == Some("X") {
            "Y"
        } else {
            "X"
        };
        let reader = SliceVolumeReader { data: &vol, geom };
        let report = quick_scan_mft(&reader, source, 100).unwrap();
        let entry = report
            .files
            .iter()
            .find(|entry| entry.name == "fragmented.bin")
            .unwrap();
        assert_eq!(entry.payload, PayloadLocation::DataRuns(runs.to_vec()));
        assert_eq!(entry.recoverability, Recoverability::Recoverable);

        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let out_dir = temp.join(format!(
            "fadda-fragment-order-{}-{}",
            std::process::id(),
            nonce.as_nanos()
        ));
        fs::create_dir(&out_dir).expect("fresh test output directory");
        let receipt = recover_entry_to_dir(&reader, entry, &out_dir).unwrap();
        let output = out_dir.join("fragmented.bin");
        let actual = fs::read(&output).unwrap();
        fs::remove_file(&output).unwrap();
        fs::remove_dir(&out_dir).unwrap();

        let expected = [
            [b'A'; TEST_CLUSTER].as_slice(),
            [b'B'; TEST_CLUSTER].as_slice(),
            [b'C'; TEST_CLUSTER].as_slice(),
            [b'D'; 137].as_slice(),
        ]
        .concat();
        assert_eq!(actual, expected);
        assert_eq!(receipt.output_path, output);
        assert_eq!(receipt.bytes_written, logical_size as u64);
        assert_eq!(
            receipt.sha256,
            "ee952d71975bbc52d2059adb5a00bbba6d57826506d544c53a0a0c9a8fae94ba"
        );
    }

    #[test]
    fn resident_recovery_exhausts_name_reservations_without_replacing_files() {
        let temp = std::env::temp_dir();
        let source_drive = if extract_drive_letter_opt(&temp).as_deref() == Some("X") {
            "Y"
        } else {
            "X"
        };
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let out_dir = temp.join(format!(
            "fadda-reserve-exhaust-{}-{}",
            std::process::id(),
            nonce.as_nanos()
        ));
        fs::create_dir(&out_dir).expect("fresh test output directory");

        let entry = DeletedFileEntry {
            id: "resident-fixture".into(),
            source_drive: source_drive.into(),
            mft_record: None,
            name: "تقرير.txt".into(),
            original_path: None,
            extension: "txt".into(),
            category: "document".into(),
            size_bytes: 3,
            modified_unix_secs: 0,
            scan_source: ScanSource::QuickMft,
            recoverability: Recoverability::Recoverable,
            total_clusters: 1,
            overwritten_clusters: 0,
            note_ar: String::new(),
            payload: PayloadLocation::Resident(b"new".to_vec()),
        };
        let reservations: Vec<_> = std::iter::once(out_dir.join(&entry.name))
            .chain((1..1000).map(|n| out_dir.join(format!("تقرير_{n}.txt"))))
            .collect();
        for (index, path) in reservations.iter().enumerate() {
            File::create_new(path)
                .unwrap()
                .write_all(&(index as u16).to_le_bytes())
                .unwrap();
        }

        let error = recover_entry_from_drive(&entry, &out_dir)
            .expect_err("occupied basename and all 999 suffixes must exhaust reservation");
        let count = fs::read_dir(&out_dir).unwrap().count();
        for (index, path) in reservations.iter().enumerate() {
            assert_eq!(fs::read(path).unwrap(), (index as u16).to_le_bytes());
            fs::remove_file(path).unwrap();
        }
        assert!(!out_dir.join("تقرير_1000.txt").try_exists().unwrap());
        fs::remove_dir(&out_dir).unwrap();

        assert!(error.contains("لم نجد اسمًا متاحًا"), "{error}");
        assert_eq!(count, 1000);
    }

    // Generated independent PNG fixtures: exact wire bytes and SHA-256 oracles,
    // not encoded by the detector. No reader except in-memory SliceVolumeReader.
    fn png_test_bytes(hex: &str) -> Vec<u8> {
        assert_eq!(hex.len() % 2, 0);
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    fn png_test_cluster(hex: &str, len: usize, fill: u8) -> Vec<u8> {
        let mut bytes = png_test_bytes(hex);
        assert!(bytes.len() <= len);
        bytes.resize(len, fill);
        bytes
    }

    #[test]
    fn deep_png_exact_boundaries_and_digests_for_five_valid_cases() {
        let cases = [
            (
                "plain-valid",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000f494441547801010400fbff",
                    "0011223300ae0067783b2eaa0000000049454e44ae426082",
                ),
                4096usize,
                0x8du8,
                4096u64,
                72u64,
                "5e54f017f96ed9503a11c82604264b35c732b4fb2eab144fb589ddfb90d0b177",
            ),
            (
                "embedded-IEND-in-valid-tEXt",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000001874455874436f6d6d656e74",
                    "0049454e442d696e736964652d64617461be0567ad0000000f494441547801010400fbff0011223300ae0067783b2eaa",
                    "0000000049454e44ae426082",
                ),
                4096usize,
                0x8du8,
                4096u64,
                108u64,
                "c2bdd320db529875ae0805be801e36127c6ec943914add5e018f589f07a431cd",
            ),
            (
                "consecutive-IDAT-split",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000449444154780101045b1cf0",
                    "1b0000000b4944415400fbff0011223300ae0067a0b630e70000000049454e44ae426082",
                ),
                4096usize,
                0x8du8,
                4096u64,
                84u64,
                "fb4c322fcf6da966679834f16a33a4af3303c7c44e7331692ebcb9ccfbc57d29",
            ),
            (
                "end-exactly-cap512",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de000001ac74455874436f6d6d656e74",
                    "005151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "51515151515151515151515151515151515151515151515151515151515151515151515151b235cbe40000000f494441",
                    "547801010400fbff0011223300ae0067783b2eaa0000000049454e44ae426082",
                ),
                512usize,
                0x8du8,
                512u64,
                512u64,
                "32d972355e1ff3bd242a77ad64ab2391dd489fd2f7589e31801e9b4bb15a7f93",
            ),
            (
                "complete-with-neighbor-sentinel",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000f494441547801010400fbff",
                    "0011223300ae0067783b2eaa0000000049454e44ae426082",
                ),
                4096usize,
                0x5au8,
                4096u64,
                72u64,
                "5e54f017f96ed9503a11c82604264b35c732b4fb2eab144fb589ddfb90d0b177",
            ),
        ];
        let mut mismatches = Vec::new();
        for (label, hex, len, fill, cap, expected_len, expected_sha) in cases {
            let bytes = png_test_cluster(hex, len, fill);
            // Check independent original bytes first, then the returned endpoint.
            assert_eq!(sha256_hex(&bytes[..expected_len as usize]), expected_sha);
            match detect_cluster_signature(&bytes, cap) {
                Some(sig)
                    if sig.ext == "png"
                        && sig.estimated_size == expected_len
                        && sha256_hex(&bytes[..sig.estimated_size as usize]) == expected_sha => {}
                Some(sig) => mismatches.push(format!(
                    "{label}: {} length {} vs {expected_len}",
                    sig.ext, sig.estimated_size
                )),
                None => mismatches.push(format!("{label}: missing expected {expected_len}")),
            }
        }
        assert!(
            mismatches.is_empty(),
            "PNG_POSITIVE_BOUNDARY: {mismatches:?}"
        );
    }

    #[test]
    fn deep_png_refuses_sixteen_bad_or_incomplete_cluster_cases() {
        let cases = [
            (
                "signature-only",
                "89504e470d0a1a0a",
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "old-fake-IEND-only",
                "89504e470d0a1a0a0000000049454e44ae426082",
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "missing-IEND",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000f494441547801010400fbff",
                    "0011223300ae0067783b2eaa",
                ),
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "IEND-one-byte-short",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de000001ad74455874436f6d6d656e74",
                    "005151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
                    "515151515151515151515151515151515151515151515151515151515151515151515151515169bb9d450000000f4944",
                    "41547801010400fbff0011223300ae0067783b2eaa0000000049454e44ae4260",
                ),
                512usize,
                0x8du8,
                512u64,
            ),
            (
                "cap-before-real-end",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000f494441547801010400fbff",
                    "0011223300ae0067783b2eaa0000000049454e44ae426082",
                ),
                4096usize,
                0x8du8,
                71u64,
            ),
            (
                "body-CRC-corrupt",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000f494441547801000400fbff",
                    "0011223300ae0067783b2eaa0000000049454e44ae426082",
                ),
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "IEND-CRC-corrupt",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000f494441547801010400fbff",
                    "0011223300ae0067783b2eaa0000000049454e44ae426083",
                ),
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "nonzero-IEND-length",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000f494441547801010400fbff",
                    "0011223300ae0067783b2eaa0000000149454e44074f7eda42",
                ),
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "missing-IDAT",
                "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000049454e44ae426082",
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "missing-IHDR",
                "89504e470d0a1a0a0000000f494441547801010400fbff0011223300ae0067783b2eaa0000000049454e44ae426082",
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "duplicate-IHDR",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000d4948445200000001000000",
                    "010802000000907753de0000000f494441547801010400fbff0011223300ae0067783b2eaa0000000049454e44ae4260",
                    "82",
                ),
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "zero-width-IHDR",
                concat!(
                    "89504e470d0a1a0a0000000d49484452000000000000000108020000007fb538e00000000f494441547801010400fbff",
                    "0011223300ae0067783b2eaa0000000049454e44ae426082",
                ),
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "unknown-critical",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de00000001414243440103629f5c0000",
                    "000f494441547801010400fbff0011223300ae0067783b2eaa0000000049454e44ae426082",
                ),
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "nonconsecutive-IDAT",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000449444154780101045b1cf0",
                    "1b0000001874455874436f6d6d656e740049454e442d696e736964652d64617461be0567ad0000000b4944415400fbff",
                    "0011223300ae0067a0b630e70000000049454e44ae426082",
                ),
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "oversize-chunk",
                "89504e470d0a1a0a800000004948445200000000",
                4096usize,
                0x8du8,
                4096u64,
            ),
            (
                "zero-total-IDAT",
                concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de000000004944415435af061e000000",
                    "0049454e44ae426082",
                ),
                4096usize,
                0x8du8,
                4096u64,
            ),
        ];
        let mut incorrectly_offered = Vec::new();
        for (label, hex, len, fill, cap) in cases {
            let bytes = png_test_cluster(hex, len, fill);
            if let Some(sig) = detect_cluster_signature(&bytes, cap) {
                incorrectly_offered.push(format!(
                    "{label}: {} length {}",
                    sig.ext, sig.estimated_size
                ));
            }
        }
        assert!(
            incorrectly_offered.is_empty(),
            "PNG_NEGATIVE_BOUNDARY: {incorrectly_offered:?}"
        );
    }

    #[test]
    fn deep_png_prior_owned_valid_1820_byte_fixture_remains_exact() {
        let bytes = png_test_cluster(
            concat!(
                "89504e470d0a1a0a0000000d49484452000000180000001808020000006f15aaaf000006e349444154780101d80627f9",
                "001133551c525827715b32905e3daf6148ce6453ed675e0c6a692b6d744a707f69738a887695a779a0c67cabe57fb604",
                "82c12385cc4288d7618be2808eed9f91f8be9403dd970efc9a00243a6c2f596f3a787245977550b6785bd57b66f47e71",
                "13817c328487518792708a9d8f8da8ae90b3cd93beec96c90b99d42a9cdf499fea68a2f587a500a6a80bc5ab16e4ae21",
                "03b1003741834260864d7f89589e8c63bd8f6edc9279fb95841a988f399b9a589ea577a1b096a4bbb5a7c6d4aad1f3ad",
                "dc12b0e731b3f250b6fd6fb9088ebc13adbf1eccc229ebc5340ac8004a489a55679d6086a06ba5a376c4a681e3a98c02",
                "ac9721afa240b2ad5fb5b87eb8c39dbbcebcbed9dbc1e4fac4ef19c7fa38ca0557cd1076d01b95d326b4d631d3d93cf2",
                "dc4711df005d4fb1686eb4738db77eacba89cbbd94eac09f09c3aa28c6b547c9c066cccb85cfd6a4d2e1c3d5ece2d8f7",
                "01db0220de0d3fe1185ee4237de72e9cea39bbed44daf04ff9f35a18f6007056c87b75cb8694ce91b3d19cd2d4a7f1d7",
                "b210dabd2fddc84ee0d36de3de8ce6e9abe9f4caecffe9ef0a08f21527f52046f82b65fb3684fe41a3014cc20457e107",
                "62000a6d1f0d00835ddf8e7ce2999be5a4bae8afd9ebbaf8eec517f1d036f4db55f7e674faf193fdfcb20007d10312f0",
                "061d0f09282e0c334d0f3e6c12498b1554aa185fc91b6ae81e750721802624009664f6a183f9aca2fcb7c1ffc2e002cd",
                "ff05d81e08e33d0bee5c0ef97b11049a140fb9171ad81a25f71d3016203b35234654265173295c922c67b12f72d0327d",
                "ef35880e38932d3b00a96b0db48a10bfa913cac816d5e719e0061ceb251ff644220163250c822817a12b22c02e2ddf31",
                "38fe34431d374e3c3a595b3d647a406f99437ab84685d74990f64c9b154fa6345200bc7224c79127d2b02addcf2de8ee",
                "30f30d33fe2c36094b39146a3c1f893f2aa84235c74540e6484b054b56244e6143516c625477815782a05a8dbf5d98de",
                "60a3fd63ae1c66b93b6900cf793bda983ee5b741f0d644fbf54706144a11334d1c52502771533290563daf5948ce5c53",
                "ed5f5e0c62692b65744a687f696b8a886e95a771a0c674abe577b6047ac1237dcc428000e28052ed9f55f8be5803dd5b",
                "0efc5e191b61243a642f59673a786a45976d50b6705bd57366f4767113797c327c87517f9270829d8f85a8ae88b3cd8b",
                "beec8ec90b91d42a94df499700f5876900a66c0bc56f16e4722103752c227837417b42607e4d7f81589e8463bd876edc",
                "8a79fb8d841a908f39939a5896a57799b0969cbbb59fc6d4a2d1f3a5dc12a8e731abf250ae00088e8013ad831ecc8629",
                "eb89340a8c3f298f4a48925567956086986ba59b76c49e81e3a18c02a49721a7a240aaad5fadb87eb0c39db3cebcb6d9",
                "dbb9e4fabcef19bffa38c20557c5001b959726b49a31d39d3cf2a04711a35230a65d4fa9686eac738daf7eacb289cbb5",
                "94eab89f09bbaa28beb547c1c066c4cb85c7d6a4cae1c3cdece2d0f701d30220d60d3fd9185edc002e9cae39bbb144da",
                "b44ff9b75a18ba6537bd7056c07b75c38694c691b3c99cd2cca7f1cfb210d2bd2fd5c84ed8d36ddbde8cdee9abe1f4ca",
                "e4ffe9e70a08ea1527ed2046f02b65f30041a3c54cc2c857e1cb6200ce6d1fd1783ed4835dd78e7cda999bdda4bae0af",
                "d9e3baf8e6c517e9d036ecdb55efe674f2f193f5fcb2f807d1fb12f0fe1d0f01282e04334d073e6c0a0054aadc5fc9df",
                "6ae8e27507e58026e88b45eb9664eea183f1aca2f4b7c1f7c2e0facdfffdd81e00e33d03ee5c06f97b09049a0c0fb90f",
                "1ad81225f7153016183b351b46541e5173210067b1f372d0f67deff9880efc932dff9e4c02a96b05b48a08bfa90bcac8",
                "0ed5e711e00614eb2517f6441a01631d0c822017a12322c0262ddf2938fe2c431d2f4e3c32595b35647a38007ab80a85",
                "d70d90f6109b1513a63416b15319bc721cc7911fd2b022ddcf25e8ee28f30d2bfe2c2e094b31146a341f89372aa83a35",
                "c73d40e6404b05435624466143496c624c77814f008dbf2198de24a3fd27ae1c2ab93b2dc45a30cf7933da9836e5b739",
                "f0d63cfbf53f0614421133451c524827714b32904e3daf5148ce5453ed575e0c5a692b5d744a607f69638a886600a0c6",
                "38abe53bb6043ec12341cc4244d76147e2804aed9f4df8be5003dd530efc56191b59243a5c2f595f3a786245976550b6",
                "685bd56b66f46e7113717c327487517792707a9d8f7d00b3cd4fbeec52c90b55d42a58df495bea685ef5876100a6640b",
                "c56716e46a21036d2c22703741734260764d7f79589e7c63bd7f6edc8279fb85841a888f398b9a588ea57791b0969400",
                "c6d466d1f369dc126ce7316ff25072fd6f75088e7813ad7b1ecc7e29eb81340a843f29874a488a55678d6086906ba593",
                "76c49681e3998c029c97219fa240a2ad5fa5b87ea8c39daba9a75caee556512e0000000049454e44ae426082",
            ),
            TEST_CLUSTER,
            0x8d,
        );
        let sig = detect_cluster_signature(&bytes, TEST_CLUSTER as u64).expect("known valid PNG");
        assert_eq!(sig.ext, "png");
        assert_eq!(sig.estimated_size, 1820);
        assert_eq!(
            sha256_hex(&bytes[..1820]),
            "dcef7a00d06baac8b81bc3c317abf3484d25b68786c9727344d3ea813436a630"
        );
    }

    #[test]
    fn deep_png_structural_boundary_is_not_a_decoded_image_or_original_proof() {
        // All chunk CRCs and endpoint are valid, but these four IDAT bytes do
        // not constitute a complete zlib stream. Preserve this explicit gap:
        // structural validation alone is not image decoding or provenance.
        let bytes = png_test_cluster(concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de000000044944415478010000456a05",
                    "430000000049454e44ae426082",
                ), TEST_CLUSTER, 0x8d);
        let sig = detect_cluster_signature(&bytes, TEST_CLUSTER as u64)
            .expect("structural-only endpoint; image data is deliberately invalid");
        assert_eq!(sig.estimated_size, 61);
        let (mut volume, geom, _, _) = build_synthetic_ntfs_volume();
        // Pure memory fixture: put malformed zlib in a known free cluster.
        volume[42 * TEST_CLUSTER..43 * TEST_CLUSTER].copy_from_slice(&bytes);
        let reader = SliceVolumeReader {
            data: &volume,
            geom,
        };
        let report = deep_scan_carve(&reader, "X", 64, 100).unwrap();
        let row = report
            .files
            .iter()
            .find(|row| row.id == "carve-X-42")
            .unwrap();
        // This models and documents CURRENT known admission limitation.
        assert_eq!(row.recoverability, Recoverability::Recoverable);
        assert_eq!(row.original_path, None);
        assert_eq!(
            row.payload,
            PayloadLocation::CarvedSpan {
                cluster_offset: 42,
                byte_length: 61
            }
        );
        let admission_only = with_recovery_admission(row, Path::new(r"G:\Synthetic"), |_, _| Ok(1));
        assert_eq!(admission_only.unwrap(), 1); // closure only; no read or save
    }

    #[test]
    fn deep_png_actual_pure_scan_preserves_free_boundary_and_omits_structurally_invalid() {
        let (mut volume, geom, _, _) = build_synthetic_ntfs_volume();
        let good = png_test_cluster(concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000001874455874436f6d6d656e74",
                    "0049454e442d696e736964652d64617461be0567ad0000000f494441547801010400fbff0011223300ae0067783b2eaa",
                    "0000000049454e44ae426082",
                ), TEST_CLUSTER, 0x8d);
        let bad = png_test_cluster(concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000f494441547801010400fbff",
                    "0011223300ae0067783b2eaa0000000049454e44ae426083",
                ), TEST_CLUSTER, 0x8d);
        // Exact in-memory geometry: 25 allocated; 42/43 free. A valid
        // allocated PNG must be excluded irrespective of header and CRC.
        volume[25 * TEST_CLUSTER..26 * TEST_CLUSTER].copy_from_slice(&good);
        volume[42 * TEST_CLUSTER..43 * TEST_CLUSTER].copy_from_slice(&good);
        volume[43 * TEST_CLUSTER..44 * TEST_CLUSTER].copy_from_slice(&bad);
        let reader = MftAuditReader {
            data: &volume,
            geom,
            reads: Default::default(),
        };
        let report = deep_scan_carve(&reader, "X", 64, 100).unwrap();
        let png: Vec<_> = report
            .files
            .iter()
            .filter(|row| row.extension == "png")
            .collect();
        let observed: Vec<_> = png
            .iter()
            .map(|row| (row.id.as_str(), row.size_bytes))
            .collect();
        assert_eq!(observed, vec![("carve-X-42", 108)], "PNG_SCAN_BOUNDARY");
        let row = png[0];
        assert_eq!(
            row.payload,
            PayloadLocation::CarvedSpan {
                cluster_offset: 42,
                byte_length: 108
            }
        );
        assert_eq!(row.original_path, None);
        assert_eq!(row.total_clusters, 1);
        assert_eq!(report.records_or_clusters_scanned, 64);
        assert_eq!(
            sha256_hex(&good[..108]),
            "c2bdd320db529875ae0805be801e36127c6ec943914add5e018f589f07a431cd"
        );
        let reads = reader.reads.borrow();
        assert!(!reads
            .iter()
            .any(|&(off, _)| off == (25 * TEST_CLUSTER) as u64));
        assert_eq!(
            reads
                .iter()
                .filter(|&&(off, len)| off == (42 * TEST_CLUSTER) as u64 && len == TEST_CLUSTER)
                .count(),
            1
        );
        assert_eq!(
            reads
                .iter()
                .filter(|&&(off, len)| off == (43 * TEST_CLUSTER) as u64 && len == TEST_CLUSTER)
                .count(),
            1
        );
    }

    #[test]
    fn deep_png_palette_and_ihdr_structural_controls() {
        // Independently generated indexed PNG: 1×1, depth 1, two RGB palette
        // entries; stored-zlib filtered row [0, 0x80] selects palette index 1.
        let good = png_test_bytes(concat!(
                    "89504e470d0a1a0a0000000d494844520000000100000001010300000025db56ca00000006504c5445ff000000ff00d2",
                    "87ef710000000d494441547801010200fdff008000820081c36e25e00000000049454e44ae426082",
                ));
        assert_eq!(
            sha256_hex(&good),
            "d3ea7bc307dccf19a8662ea0a5bb6b21f466f2c9413ea1c9f360d23cf2f4503a"
        );
        let matched = detect_cluster_signature(&good, good.len() as u64).unwrap();
        assert_eq!(matched.estimated_size, 88);
        let negatives = [
            ("indexed-no-palette", concat!(
                    "89504e470d0a1a0a0000000d494844520000000100000001010300000025db56ca0000000d494441547801010200fdff",
                    "008000820081c36e25e00000000049454e44ae426082",
                )),
            ("indexed-late-palette", concat!(
                    "89504e470d0a1a0a0000000d494844520000000100000001010300000025db56ca0000000d494441547801010200fdff",
                    "008000820081c36e25e000000006504c5445ff000000ff00d287ef710000000049454e44ae426082",
                )),
            ("indexed-duplicate-palette", concat!(
                    "89504e470d0a1a0a0000000d494844520000000100000001010300000025db56ca00000006504c5445ff000000ff00d2",
                    "87ef7100000006504c5445ff000000ff00d287ef710000000d494441547801010200fdff008000820081c36e25e00000",
                    "000049454e44ae426082",
                )),
            ("indexed-palette-exceeds-bit-depth", concat!(
                    "89504e470d0a1a0a0000000d494844520000000100000001010300000025db56ca00000009504c5445ff000000ff0000",
                    "00ff2d4acd8a0000000d494441547801010200fdff008000820081c36e25e00000000049454e44ae426082",
                )),
            ("palette-forbidden-grayscale", concat!(
                    "89504e470d0a1a0a0000000d49484452000000010000000108000000003a7e9b5500000006504c5445ff000000ff00d2",
                    "87ef710000000d494441547801010200fdff008000820081c36e25e00000000049454e44ae426082",
                )),
            ("illegal-rgb-depth", concat!(
                    "89504e470d0a1a0a0000000d49484452000000010000000104020000005587bedf0000000f494441547801010400fbff",
                    "0011223300ae0067783b2eaa0000000049454e44ae426082",
                )),
            ("unknown-compression", concat!(
                    "89504e470d0a1a0a0000000d494844520000000100000001080201000091b539e90000000f494441547801010400fbff",
                    "0011223300ae0067783b2eaa0000000049454e44ae426082",
                )),
            ("unknown-filter", concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000100896c629f0000000f494441547801010400fbff",
                    "0011223300ae0067783b2eaa0000000049454e44ae426082",
                )),
            ("invalid-interlace", concat!(
                    "89504e470d0a1a0a0000000d49484452000000010000000108020000027e7932f20000000f494441547801010400fbff",
                    "0011223300ae0067783b2eaa0000000049454e44ae426082",
                )),
            ("reserved-chunk-type-bit", concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de00000001746578540135ba270d0000",
                    "000f494441547801010400fbff0011223300ae0067783b2eaa0000000049454e44ae426082",
                )),
        ];
        for (label, hex) in negatives {
            let bytes = png_test_cluster(hex, TEST_CLUSTER, 0x8d);
            assert!(
                detect_cluster_signature(&bytes, TEST_CLUSTER as u64).is_none(),
                "{label}"
            );
        }
        assert!(detect_cluster_signature(&good, 0).is_none());
        assert!(detect_cluster_signature(&good, 7).is_none());
    }
}
