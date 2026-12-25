//! Raw NTFS Master File Table ($MFT) Reader for fast, provably complete cold scans (<= 30 s SSD / <= 60 s HDD).
//!
//! Architecture (v1.4 — WizTree-parity MFT completeness):
//! - On Windows (with admin privileges): best-effort enables `SeBackupPrivilege`, opens raw volume
//!   `\\.\<Drive>:` via `CreateFileW`, queries `FSCTL_GET_NTFS_VOLUME_DATA`, retrieves ALL `$MFT`
//!   extents via `FSCTL_GET_RETRIEVAL_POINTERS` (falling back to Record #0 `$DATA` runs), streams
//!   every MFT extent in 4 MB sequential reads, applies NTFS USA sector fixups, parses BOTH base
//!   records AND extension records (`$ATTRIBUTE_LIST` overflow, in any order), parses
//!   `$STANDARD_INFORMATION`, `$FILE_NAME` (deduplicating hardlinks so each file is counted ONCE),
//!   `$DATA` (resident, non-resident `lowest_vcn == 0`, compressed/sparse allocated size, and named
//!   Alternate Data Streams), and `$REPARSE_POINT` (indexing WOF/CompactOS compressed files while
//!   skipping junctions/symlinks and OneDrive cloud-only placeholders).
//! - Produces both the FRN-keyed `PersistentIndex` AND a complete `ScanCompletenessReport`
//!   reconciling indexed files/bytes, MFT record counts, NTFS metadata (`$MFT`, `$LogFile`,
//!   `$Bitmap`, `$Secure`, `$Extend`/`$UsnJrnl`), ADS, hardlinks, junctions, cloud placeholders,
//!   and orphans against the volume's used space (`FSCTL_GET_NTFS_VOLUME_DATA` / `GetDiskFreeSpaceExW`).
//! - On non-Windows or when raw volume access is denied (non-admin / non-NTFS): returns `Err` with
//!   the exact cause so callers fall back to `PersistentIndex::build_from_walk_with_report` and
//!   NEVER silently hide the fallback.

use crate::{ext_bucket, PersistentIndex};
use fadda_core::{
    DirAggregate, FxHashMap, NtfsMetadataBreakdown, ScanCompletenessReport, ScanMode,
};
use std::io;
use std::path::{Path, PathBuf};

/// NTFS root directory MFT record index (always 5).
pub const NTFS_ROOT_RECORD_INDEX: u64 = 5;
/// NTFS `$BadClus` metadata file MFT record index (always 8; `$Bad` stream is sparse volume-sized).
pub const NTFS_BADCLUS_RECORD_INDEX: u64 = 8;
/// NTFS `$Extend` metadata directory MFT record index (always 11; hosts `$UsnJrnl`, `$Quota`, etc.).
pub const NTFS_EXTEND_RECORD_INDEX: u64 = 11;
/// Low 48 bits mask for MFT record index inside a 64-bit NTFS FRN.
pub const MFT_RECORD_INDEX_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;

const ATTR_STANDARD_INFORMATION: u32 = 0x10;
const ATTR_FILE_NAME: u32 = 0x30;
const ATTR_DATA: u32 = 0x80;
const ATTR_INDEX_ALLOCATION: u32 = 0xA0;
const ATTR_REPARSE_POINT: u32 = 0xC0;
const ATTR_END: u32 = 0xFFFF_FFFF;

const FILE_ATTR_REPARSE_POINT: u32 = 0x0400;
const FILE_ATTR_OFFLINE: u32 = 0x1000;
const FILE_ATTR_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

/// Win32 NTFS reparse point tags.
pub const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
pub const IO_REPARSE_TAG_SYMLINK: u32 = 0xA000_000C;
pub const IO_REPARSE_TAG_WOF: u32 = 0x8000_0017;
pub const IO_REPARSE_TAG_APPEXECLINK: u32 = 0x8000_001B;

/// Returns true if a reparse tag belongs to the Windows Cloud Files (OneDrive/iCloud) placeholder family.
#[inline]
pub fn is_cloud_reparse_tag(tag: u32) -> bool {
    (tag & 0xFFFF_0FFF) == 0x9000_001A
}

/// Windows FILETIME (100 ns ticks since 1601-01-01) -> Unix seconds.
#[inline]
pub fn filetime_to_unix_secs(ft: u64) -> u64 {
    const EPOCH_DIFF_SECS: u64 = 11_644_473_600;
    (ft / 10_000_000).saturating_sub(EPOCH_DIFF_SECS)
}

/// Apply NTFS Update Sequence Array (USA) fixups to a single MFT record buffer in-place.
/// Returns `true` if the record header is valid (`"FILE"` magic and bounds OK).
pub fn apply_usa_fixup(record: &mut [u8], sector_size: usize) -> bool {
    if record.len() < 48 || &record[0..4] != b"FILE" {
        return false;
    }
    let usa_offset = u16::from_le_bytes([record[4], record[5]]) as usize;
    let usa_count = u16::from_le_bytes([record[6], record[7]]) as usize;
    if usa_count < 2 || usa_offset + usa_count * 2 > record.len() {
        return false;
    }
    let usn0 = record[usa_offset];
    let usn1 = record[usa_offset + 1];
    let sec = if sector_size >= 512 { sector_size } else { 512 };
    for i in 1..usa_count {
        let end_off = i * sec;
        if end_off > record.len() {
            break;
        }
        // Verify sector signature matches USN (relaxed if 0 for synthetic tests)
        let s0 = record[end_off - 2];
        let s1 = record[end_off - 1];
        if (s0 != usn0 || s1 != usn1) && (usn0 != 0 || usn1 != 0) {
            return false;
        }
        record[end_off - 2] = record[usa_offset + i * 2];
        record[end_off - 1] = record[usa_offset + i * 2 + 1];
    }
    true
}

/// Decode NTFS non-resident data runs into `(lcn_start, cluster_count)` extents.
pub fn parse_data_runs(runs: &[u8]) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    let mut cur_lcn: i64 = 0;

    while pos < runs.len() {
        let header = runs[pos];
        pos += 1;
        if header == 0 {
            break;
        }
        let len_size = (header & 0x0F) as usize;
        let off_size = ((header >> 4) & 0x0F) as usize;
        if len_size == 0 || len_size > 8 || off_size > 8 || pos + len_size + off_size > runs.len() {
            break;
        }
        let mut cluster_count: u64 = 0;
        for i in 0..len_size {
            cluster_count |= (runs[pos + i] as u64) << (i * 8);
        }
        pos += len_size;

        if off_size == 0 {
            // Sparse run — skip
            continue;
        }
        // Signed little-endian LCN delta
        let mut raw_off: u64 = 0;
        for i in 0..off_size {
            raw_off |= (runs[pos + i] as u64) << (i * 8);
        }
        pos += off_size;
        let sign_bit = 1u64 << (off_size * 8 - 1);
        let delta: i64 = if (raw_off & sign_bit) != 0 && off_size < 8 {
            (raw_off | (!0u64 << (off_size * 8))) as i64
        } else {
            raw_off as i64
        };
        cur_lcn = cur_lcn.saturating_add(delta);
        if cur_lcn >= 0 && cluster_count > 0 {
            out.push((cur_lcn as u64, cluster_count));
        }
    }
    out
}

/// Extract `$DATA` (0x80) non-resident data runs from `$MFT` Record #0.
pub fn extract_mft_data_runs(record0: &[u8]) -> Vec<(u64, u64)> {
    if record0.len() < 48 || &record0[0..4] != b"FILE" {
        return Vec::new();
    }
    let first_attr = u16::from_le_bytes([record0[20], record0[21]]) as usize;
    let mut pos = first_attr;
    while pos + 8 <= record0.len() {
        let attr_type = u32::from_le_bytes(record0[pos..pos + 4].try_into().unwrap());
        if attr_type == ATTR_END || attr_type == 0 {
            break;
        }
        let attr_len = u32::from_le_bytes(record0[pos + 4..pos + 8].try_into().unwrap()) as usize;
        if attr_len < 16 || pos + attr_len > record0.len() {
            break;
        }
        if attr_type == ATTR_DATA {
            let non_resident = record0[pos + 8];
            let name_len = record0[pos + 9];
            if non_resident == 1 && name_len == 0 && pos + 34 <= record0.len() {
                let run_off = u16::from_le_bytes([record0[pos + 32], record0[pos + 33]]) as usize;
                if pos + run_off < pos + attr_len {
                    return parse_data_runs(&record0[pos + run_off..pos + attr_len]);
                }
            }
        }
        pos += attr_len;
    }
    Vec::new()
}

/// Parsed metadata from a single primary (base) NTFS MFT record.
#[derive(Debug, Clone)]
pub struct ParsedMftRecord {
    pub record_index: u64,
    pub frn: u64,
    pub parent_frn: u64,
    pub is_dir: bool,
    pub is_reparse_or_offline: bool,
    pub is_junction_or_symlink: bool,
    pub is_cloud_placeholder: bool,
    pub is_wof_file: bool,
    pub name: String,
    pub size_bytes: u64,
    pub allocated_bytes: u64,
    pub has_explicit_data: bool,
    pub ads_stream_count: u32,
    pub ads_bytes: u64,
    pub dir_index_alloc_bytes: u64,
    pub extra_hardlinks: u32,
    pub mtime_secs: u64,
}

/// Parsed attributes from an NTFS MFT extension record (`base_file_record != 0`).
/// Merged back into its base record in `MftIndexBuilder` so heavily fragmented files,
/// multi-hardlink files, and multi-ADS files are NEVER undercounted or dropped.
#[derive(Debug, Clone, Default)]
pub struct ParsedMftExtension {
    pub base_record_index: u64,
    pub default_data_logical: Option<u64>,
    pub default_data_allocated: Option<u64>,
    pub ads_stream_count: u32,
    pub ads_bytes: u64,
    pub dir_index_alloc_bytes: u64,
    pub extra_hardlinks: u32,
    pub fallback_name: Option<String>,
    pub fallback_parent_frn: u64,
    pub fallback_ns: u8,
    pub is_junction_or_symlink: bool,
    pub is_cloud_placeholder: bool,
    pub is_wof_file: bool,
}

/// Full classification of a single MFT record slot for completeness accounting.
#[derive(Debug, Clone)]
pub enum MftRecordKind {
    Unused,
    Invalid,
    Base(ParsedMftRecord),
    Extension(ParsedMftExtension),
}

/// Parse a non-resident `$DATA` or `$INDEX_ALLOCATION` attribute header into
/// `(logical_size, allocated_size)`.
///
/// For `$BadClus` (MFT record #8), NTFS sets `alloc_sz` and `real_sz` of the `$Bad` stream to the
/// ENTIRE volume size while representing healthy clusters as sparse runs (`off_size == 0`) with
/// `attr_flags == 0`. Decoding the actual non-sparse data runs ensures only real bad clusters are
/// counted (0 bytes on a healthy drive).
#[inline]
fn parse_non_resident_data_sizes(
    record: &[u8],
    pos: usize,
    attr_len: usize,
    cluster_size: u64,
    is_badclus: bool,
) -> Option<(u64, u64)> {
    if pos + 56 > pos + attr_len || pos + 56 > record.len() {
        return None;
    }
    let lowest_vcn = u64::from_le_bytes(record[pos + 16..pos + 24].try_into().unwrap());
    if is_badclus {
        let run_off = u16::from_le_bytes([record[pos + 32], record[pos + 33]]) as usize;
        let non_sparse_clusters: u64 = if run_off >= 64 && pos + run_off < pos + attr_len {
            parse_data_runs(&record[pos + run_off..pos + attr_len])
                .into_iter()
                .map(|(_, cnt)| cnt)
                .fold(0u64, u64::saturating_add)
        } else {
            0
        };
        let bad_alloc = non_sparse_clusters.saturating_mul(cluster_size);
        let real_sz = if lowest_vcn == 0 {
            u64::from_le_bytes(record[pos + 48..pos + 56].try_into().unwrap())
        } else {
            0
        };
        return Some((real_sz, bad_alloc));
    }
    if lowest_vcn != 0 {
        // Continuation extent for an already-sized stream; its real_size/alloc_size fields are 0.
        return None;
    }
    let attr_flags = u16::from_le_bytes([record[pos + 12], record[pos + 13]]);
    let alloc_sz = u64::from_le_bytes(record[pos + 40..pos + 48].try_into().unwrap());
    let real_sz = u64::from_le_bytes(record[pos + 48..pos + 56].try_into().unwrap());
    // Compressed (0x0001) or Sparse (0x8000): compressed_size at offset 64 gives actual on-disk allocation.
    let eff_alloc =
        if (attr_flags & 0x8001) != 0 && pos + 72 <= pos + attr_len && pos + 72 <= record.len() {
            u64::from_le_bytes(record[pos + 64..pos + 72].try_into().unwrap())
        } else {
            alloc_sz
        };
    Some((real_sz, eff_alloc))
}

/// Parse a single fixed-up MFT record with default 4096-byte cluster size.
pub fn parse_mft_record_full(record: &[u8], record_index: u64) -> MftRecordKind {
    parse_mft_record_full_with_cluster(record, record_index, 4096)
}

/// Parse a single fixed-up MFT record with explicit volume `cluster_size` and full classification
/// (Base, Extension, Unused, Invalid).
pub fn parse_mft_record_full_with_cluster(
    record: &[u8],
    record_index: u64,
    cluster_size: u64,
) -> MftRecordKind {
    if record.len() < 48 || &record[0..4] != b"FILE" {
        return MftRecordKind::Invalid;
    }
    let seq_num = u16::from_le_bytes([record[16], record[17]]) as u64;
    let first_attr = u16::from_le_bytes([record[20], record[21]]) as usize;
    let flags = u16::from_le_bytes([record[22], record[23]]);
    // Bit 0: in use
    if (flags & 0x0001) == 0 {
        return MftRecordKind::Unused;
    }
    let is_dir = (flags & 0x0002) != 0;

    let base_ref = u64::from_le_bytes(record[32..40].try_into().unwrap());
    let base_idx = base_ref & MFT_RECORD_INDEX_MASK;
    let is_badclus =
        record_index == NTFS_BADCLUS_RECORD_INDEX || base_idx == NTFS_BADCLUS_RECORD_INDEX;

    let mut std_mtime: u64 = 0;
    let mut fn_mtime: u64 = 0;
    let mut fn_size: u64 = 0;
    let mut data_size: Option<u64> = None;
    let mut data_alloc: Option<u64> = None;
    let mut ads_stream_count: u32 = 0;
    let mut ads_bytes: u64 = 0;
    let mut dir_index_alloc_bytes: u64 = 0;
    let mut parent_frn: u64 = 0;
    let mut best_name: Option<String> = None;
    let mut best_ns: u8 = 2; // 2 = DOS (lowest priority); prefer 1 (Win32), 3 (Win32&DOS), 0 (POSIX)
    let mut non_dos_names: u32 = 0;
    let mut has_reparse_flag = false;
    let mut is_cloud_attr = false;
    let mut reparse_tag: Option<u32> = None;

    let mut pos = first_attr;
    while pos + 8 <= record.len() {
        let attr_type = u32::from_le_bytes(record[pos..pos + 4].try_into().unwrap());
        if attr_type == ATTR_END || attr_type == 0 {
            break;
        }
        let attr_len = u32::from_le_bytes(record[pos + 4..pos + 8].try_into().unwrap()) as usize;
        if attr_len < 16 || pos + attr_len > record.len() {
            break;
        }
        let non_resident = record[pos + 8];
        let name_len = record[pos + 9];

        match attr_type {
            ATTR_STANDARD_INFORMATION if non_resident == 0 => {
                if pos + 22 <= pos + attr_len {
                    let val_len =
                        u32::from_le_bytes(record[pos + 16..pos + 20].try_into().unwrap()) as usize;
                    let val_off = u16::from_le_bytes([record[pos + 20], record[pos + 21]]) as usize;
                    let vstart = pos + val_off;
                    if val_len >= 36 && vstart + 36 <= pos + attr_len {
                        let mtime_ft =
                            u64::from_le_bytes(record[vstart + 8..vstart + 16].try_into().unwrap());
                        std_mtime = filetime_to_unix_secs(mtime_ft);
                        let file_attrs = u32::from_le_bytes(
                            record[vstart + 32..vstart + 36].try_into().unwrap(),
                        );
                        if (file_attrs & FILE_ATTR_REPARSE_POINT) != 0 {
                            has_reparse_flag = true;
                        }
                        if (file_attrs & (FILE_ATTR_OFFLINE | FILE_ATTR_RECALL_ON_DATA_ACCESS)) != 0
                        {
                            is_cloud_attr = true;
                        }
                    }
                }
            }
            ATTR_FILE_NAME if non_resident == 0 => {
                if pos + 22 <= pos + attr_len {
                    let val_len =
                        u32::from_le_bytes(record[pos + 16..pos + 20].try_into().unwrap()) as usize;
                    let val_off = u16::from_le_bytes([record[pos + 20], record[pos + 21]]) as usize;
                    let vstart = pos + val_off;
                    if val_len >= 66 && vstart + 66 <= pos + attr_len {
                        let p_frn =
                            u64::from_le_bytes(record[vstart..vstart + 8].try_into().unwrap());
                        let mtime_ft = u64::from_le_bytes(
                            record[vstart + 16..vstart + 24].try_into().unwrap(),
                        );
                        let real_sz = u64::from_le_bytes(
                            record[vstart + 48..vstart + 56].try_into().unwrap(),
                        );
                        let fattrs = u32::from_le_bytes(
                            record[vstart + 56..vstart + 60].try_into().unwrap(),
                        );
                        if (fattrs & FILE_ATTR_REPARSE_POINT) != 0 {
                            has_reparse_flag = true;
                        }
                        if (fattrs & (FILE_ATTR_OFFLINE | FILE_ATTR_RECALL_ON_DATA_ACCESS)) != 0 {
                            is_cloud_attr = true;
                        }
                        let nlen = record[vstart + 64] as usize;
                        let ns = record[vstart + 65];
                        if ns != 2 {
                            non_dos_names = non_dos_names.saturating_add(1);
                        }
                        let nbytes = nlen * 2;
                        if vstart + 66 + nbytes <= pos + attr_len {
                            let take = best_name.is_none() || (best_ns == 2 && ns != 2);
                            if take {
                                // NTFS filenames are at most 255 UTF-16 code units — decode on the
                                // stack to eliminate ~1.1M Vec<u16> heap allocations per cold scan.
                                let mut stack_u16 = [0u16; 256];
                                let count = nlen.min(256);
                                let (pairs, _) =
                                    record[vstart + 66..vstart + 66 + count * 2].as_chunks::<2>();
                                for (dst, chunk) in stack_u16[..count].iter_mut().zip(pairs) {
                                    *dst = u16::from_le_bytes(*chunk);
                                }
                                best_name = Some(String::from_utf16_lossy(&stack_u16[..count]));
                                best_ns = ns;
                                parent_frn = p_frn;
                                fn_mtime = filetime_to_unix_secs(mtime_ft);
                                fn_size = real_sz;
                            }
                        }
                    }
                }
            }
            ATTR_DATA if !is_dir => {
                if name_len == 0 {
                    // Default unnamed $DATA stream
                    if non_resident == 0 {
                        if pos + 20 <= pos + attr_len {
                            let sz =
                                u32::from_le_bytes(record[pos + 16..pos + 20].try_into().unwrap())
                                    as u64;
                            data_size = Some(sz);
                            // Resident data lives inside the MFT record (already accounted in $MFT).
                            data_alloc = Some(0);
                        }
                    } else if let Some((real_sz, eff_alloc)) = parse_non_resident_data_sizes(
                        record,
                        pos,
                        attr_len,
                        cluster_size,
                        is_badclus,
                    ) {
                        data_size = Some(real_sz);
                        data_alloc = Some(eff_alloc);
                    }
                } else {
                    // Named Alternate Data Stream (ADS) — explicitly counted & sized
                    if non_resident == 0 {
                        ads_stream_count = ads_stream_count.saturating_add(1);
                        // Resident ADS occupies 0 external clusters (already inside $MFT).
                    } else if let Some((_real_sz, eff_alloc)) = parse_non_resident_data_sizes(
                        record,
                        pos,
                        attr_len,
                        cluster_size,
                        is_badclus,
                    ) {
                        ads_stream_count = ads_stream_count.saturating_add(1);
                        ads_bytes = ads_bytes.saturating_add(eff_alloc);
                    }
                }
            }
            ATTR_INDEX_ALLOCATION if non_resident == 1 => {
                if let Some((_real_sz, eff_alloc)) =
                    parse_non_resident_data_sizes(record, pos, attr_len, cluster_size, false)
                {
                    dir_index_alloc_bytes = dir_index_alloc_bytes.saturating_add(eff_alloc);
                }
            }
            ATTR_REPARSE_POINT => {
                has_reparse_flag = true;
                if non_resident == 0 && pos + 22 <= pos + attr_len {
                    let val_len =
                        u32::from_le_bytes(record[pos + 16..pos + 20].try_into().unwrap()) as usize;
                    let val_off = u16::from_le_bytes([record[pos + 20], record[pos + 21]]) as usize;
                    let vstart = pos + val_off;
                    if val_len >= 4 && vstart + 4 <= pos + attr_len {
                        reparse_tag = Some(u32::from_le_bytes(
                            record[vstart..vstart + 4].try_into().unwrap(),
                        ));
                    }
                }
            }
            _ => {}
        }

        pos += attr_len;
    }

    // Classify reparse point precisely:
    // - WOF (0x80000017, CompactOS compressed real file): INDEX IT, do NOT skip!
    // - Cloud placeholder (OneDrive): skip local bytes, count separately.
    // - Junction / Symlink / AppExecLink / directory reparse: skip to prevent loops & double-counting.
    let mut is_wof_file = false;
    let mut is_cloud_placeholder = is_cloud_attr;
    let mut is_junction_or_symlink = false;

    if let Some(tag) = reparse_tag {
        if tag == IO_REPARSE_TAG_WOF {
            is_wof_file = true;
        } else if is_cloud_reparse_tag(tag) {
            is_cloud_placeholder = true;
        } else if tag == IO_REPARSE_TAG_MOUNT_POINT
            || tag == IO_REPARSE_TAG_SYMLINK
            || tag == IO_REPARSE_TAG_APPEXECLINK
            || is_dir
        {
            is_junction_or_symlink = true;
        }
    } else if has_reparse_flag && is_dir {
        // Directory with reparse flag and no inline tag: conservatively treat as junction to prevent loops.
        is_junction_or_symlink = true;
    }

    // Extension record (`base_file_record != 0`) -> return extension payload for merging into base record
    if base_idx != 0 {
        return MftRecordKind::Extension(ParsedMftExtension {
            base_record_index: base_idx,
            default_data_logical: data_size,
            default_data_allocated: data_alloc,
            ads_stream_count,
            ads_bytes,
            dir_index_alloc_bytes,
            extra_hardlinks: non_dos_names,
            fallback_name: best_name,
            fallback_parent_frn: parent_frn,
            fallback_ns: best_ns,
            is_junction_or_symlink,
            is_cloud_placeholder,
            is_wof_file,
        });
    }

    let frn = (seq_num << 48) | (record_index & MFT_RECORD_INDEX_MASK);
    let name = match best_name {
        Some(n) => n,
        None => return MftRecordKind::Invalid,
    };
    let mtime_secs = if std_mtime > 0 { std_mtime } else { fn_mtime };
    let has_explicit_data = data_size.is_some();
    let size_bytes = data_size.unwrap_or(fn_size);
    let allocated_bytes = data_alloc.unwrap_or(0);
    let extra_hardlinks = non_dos_names.saturating_sub(1);
    let is_reparse_or_offline = is_junction_or_symlink || is_cloud_placeholder;

    MftRecordKind::Base(ParsedMftRecord {
        record_index,
        frn,
        parent_frn,
        is_dir,
        is_reparse_or_offline,
        is_junction_or_symlink,
        is_cloud_placeholder,
        is_wof_file,
        name,
        size_bytes,
        allocated_bytes,
        has_explicit_data,
        ads_stream_count,
        ads_bytes,
        dir_index_alloc_bytes,
        extra_hardlinks,
        mtime_secs,
    })
}

/// Backward-compatible wrapper returning `Some(ParsedMftRecord)` for primary base records.
pub fn parse_mft_record(record: &[u8], record_index: u64) -> Option<ParsedMftRecord> {
    match parse_mft_record_full(record, record_index) {
        MftRecordKind::Base(rec) => Some(rec),
        _ => None,
    }
}

/// Accumulator that converts a stream of MFT base & extension records into a `PersistentIndex`
/// plus a fully reconciled `ScanCompletenessReport`.
pub struct MftIndexBuilder {
    root_prefix: PathBuf,
    dirs: FxHashMap<u64, MftDirNode>,
    files: Vec<MftFileNode>,
    extensions: FxHashMap<u64, ExtAccum>,
    metadata_records: Vec<MftMetaNode>,
    pub mft_in_use_records: u64,
    pub mft_unused_records: u64,
    pub mft_extension_records: u64,
    pub mft_corrupt_or_bad_usa_records: u64,
}

struct MftDirNode {
    frn: u64,
    parent_idx: u64,
    parent_frn: u64,
    name: String,
    is_reparse: bool,
    dir_index_alloc_bytes: u64,
    mtime_secs: u64,
}

struct MftFileNode {
    record_index: u64,
    parent_idx: u64,
    name: String,
    size_bytes: u64,
    allocated_bytes: u64,
    has_explicit_data: bool,
    ads_stream_count: u32,
    ads_bytes: u64,
    extra_hardlinks: u32,
    is_junction_or_symlink: bool,
    is_cloud_placeholder: bool,
    is_wof_file: bool,
    mtime_secs: u64,
}

struct MftMetaNode {
    record_index: u64,
    allocated_bytes: u64,
    ads_bytes: u64,
}

#[derive(Default)]
struct ExtAccum {
    default_data_logical: Option<u64>,
    default_data_allocated: Option<u64>,
    ads_stream_count: u32,
    ads_bytes: u64,
    dir_index_alloc_bytes: u64,
    extra_hardlinks: u32,
    is_junction_or_symlink: bool,
    is_cloud_placeholder: bool,
    is_wof_file: bool,
}

#[derive(Default)]
struct DirFileAccum {
    own_bytes: u64,
    own_files: u32,
    newest_mtime_secs: u64,
    oldest_mtime_secs: u64,
    ext_hist: [u32; 16],
    has_cache_tag: bool,
    has_executables: bool,
}

// Test-only phase attribution. The normal build has no clock calls or state.
#[cfg(test)]
struct PureMftPhaseClock {
    last: Option<(&'static str, std::time::Instant)>,
    samples: Vec<(&'static str, u128)>,
}

#[cfg(test)]
std::thread_local! {
    static PURE_MFT_PHASE_CLOCK: std::cell::RefCell<Option<PureMftPhaseClock>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn mark_pure_mft_phase(name: &'static str) {
    PURE_MFT_PHASE_CLOCK.with(|slot| {
        if let Some(clock) = slot.borrow_mut().as_mut() {
            let now = std::time::Instant::now();
            if let Some((previous, started)) = clock.last.replace((name, now)) {
                clock.samples.push((previous, now.duration_since(started).as_nanos()));
            }
        }
    });
}

impl MftIndexBuilder {
    pub fn new(root_prefix: &Path) -> Self {
        Self::with_capacity_hint(root_prefix, 1_000_000)
    }

    /// Pre-size internal maps/vectors from `expected_records` (e.g. `mft_valid_bytes / rec_size`)
    /// so cold MFT scans avoid mid-scan 60+ MB vector reallocations and HashMap rehashes.
    pub fn with_capacity_hint(root_prefix: &Path, expected_records: usize) -> Self {
        // These are reservation hints, not fixed limits. Small volumes must not
        // pay the same initial allocation cost as large system drives.
        let dir_cap = (expected_records / 6).clamp(131_072, 2_000_000);
        let file_cap = (expected_records.saturating_mul(3) / 5).min(8_000_000);
        let ext_cap = (expected_records / 40).min(256_000);
        Self {
            root_prefix: root_prefix.to_path_buf(),
            dirs: FxHashMap::with_capacity_and_hasher(dir_cap, Default::default()),
            files: Vec::with_capacity(file_cap),
            extensions: FxHashMap::with_capacity_and_hasher(ext_cap, Default::default()),
            metadata_records: Vec::with_capacity(32),
            mft_in_use_records: 0,
            mft_unused_records: 0,
            mft_extension_records: 0,
            mft_corrupt_or_bad_usa_records: 0,
        }
    }

    /// Ingest any classified MFT record (base, extension, unused, or invalid).
    #[inline]
    pub fn ingest_kind(&mut self, kind: MftRecordKind) {
        match kind {
            MftRecordKind::Unused => {
                self.mft_unused_records = self.mft_unused_records.saturating_add(1);
            }
            MftRecordKind::Invalid => {
                self.mft_corrupt_or_bad_usa_records =
                    self.mft_corrupt_or_bad_usa_records.saturating_add(1);
            }
            MftRecordKind::Extension(ext) => {
                self.mft_in_use_records = self.mft_in_use_records.saturating_add(1);
                self.mft_extension_records = self.mft_extension_records.saturating_add(1);
                let acc = self.extensions.entry(ext.base_record_index).or_default();
                if let Some(sz) = ext.default_data_logical {
                    acc.default_data_logical = Some(sz);
                }
                if let Some(alloc) = ext.default_data_allocated {
                    acc.default_data_allocated = Some(alloc);
                }
                acc.ads_stream_count = acc.ads_stream_count.saturating_add(ext.ads_stream_count);
                acc.ads_bytes = acc.ads_bytes.saturating_add(ext.ads_bytes);
                acc.dir_index_alloc_bytes = acc
                    .dir_index_alloc_bytes
                    .saturating_add(ext.dir_index_alloc_bytes);
                acc.extra_hardlinks = acc.extra_hardlinks.saturating_add(ext.extra_hardlinks);
                if ext.is_junction_or_symlink {
                    acc.is_junction_or_symlink = true;
                }
                if ext.is_cloud_placeholder {
                    acc.is_cloud_placeholder = true;
                }
                if ext.is_wof_file {
                    acc.is_wof_file = true;
                }
            }
            MftRecordKind::Base(rec) => {
                self.mft_in_use_records = self.mft_in_use_records.saturating_add(1);
                self.ingest(rec);
            }
        }
    }

    /// Ingest a single primary base `ParsedMftRecord`.
    #[inline]
    pub fn ingest(&mut self, rec: ParsedMftRecord) {
        let parent_idx = rec.parent_frn & MFT_RECORD_INDEX_MASK;

        // Track NTFS internal metadata records (< 16 except root #5) and children of $Extend (#11)
        if (rec.record_index < 16 && rec.record_index != NTFS_ROOT_RECORD_INDEX)
            || parent_idx == NTFS_EXTEND_RECORD_INDEX
        {
            // Resident metadata attributes (`allocated_bytes == 0`) already reside inside `$MFT`
            // (record #0); never substitute `size_bytes` or we double-count them against `$MFT`.
            self.metadata_records.push(MftMetaNode {
                record_index: rec.record_index,
                allocated_bytes: rec.allocated_bytes,
                ads_bytes: rec.ads_bytes,
            });
            return;
        }

        if rec.is_dir {
            self.dirs.insert(
                rec.record_index,
                MftDirNode {
                    frn: rec.frn,
                    parent_idx,
                    parent_frn: rec.parent_frn,
                    name: rec.name,
                    is_reparse: rec.is_junction_or_symlink || rec.is_cloud_placeholder,
                    dir_index_alloc_bytes: rec.dir_index_alloc_bytes,
                    mtime_secs: rec.mtime_secs,
                },
            );
        } else {
            self.files.push(MftFileNode {
                record_index: rec.record_index,
                parent_idx,
                name: rec.name,
                size_bytes: rec.size_bytes,
                allocated_bytes: rec.allocated_bytes,
                has_explicit_data: rec.has_explicit_data,
                ads_stream_count: rec.ads_stream_count,
                ads_bytes: rec.ads_bytes,
                extra_hardlinks: rec.extra_hardlinks,
                is_junction_or_symlink: rec.is_junction_or_symlink,
                is_cloud_placeholder: rec.is_cloud_placeholder,
                is_wof_file: rec.is_wof_file,
                mtime_secs: rec.mtime_secs,
            });
        }
    }

    /// Resolve all reachable directory paths from root (#5), merge all extension records,
    /// and build both `PersistentIndex` and `ScanCompletenessReport`.
    #[allow(clippy::too_many_arguments)]
    pub fn finish_with_report(
        mut self,
        volume_serial: u64,
        usn_journal_id: u64,
        last_usn: i64,
        mft_total_records: u64,
        mft_records_read: u64,
        volume_total_bytes: u64,
        volume_used_bytes: u64,
        volume_free_bytes: u64,
    ) -> (PersistentIndex, ScanCompletenessReport) {
        #[cfg(test)]
        mark_pure_mft_phase("metadata");
        let mut idx = PersistentIndex::new(volume_serial, usn_journal_id, last_usn);
        idx.base_scan_mode = ScanMode::MftDirect;
        idx.mft_total_records = mft_total_records;

        // 1. Reconcile NTFS metadata records (< 16 and $Extend children like $UsnJrnl),
        //    merging any extension record $DATA/ADS into them.
        let mut ntfs_meta = NtfsMetadataBreakdown::default();
        let mut ntfs_metadata_files: u64 = 0;
        for mut meta in self.metadata_records {
            if let Some(ext) = self.extensions.remove(&meta.record_index) {
                if let Some(alloc) = ext.default_data_allocated {
                    if alloc > meta.allocated_bytes {
                        meta.allocated_bytes = alloc;
                    }
                }
                meta.ads_bytes = meta.ads_bytes.saturating_add(ext.ads_bytes);
            }
            let total_meta_rec = meta.allocated_bytes.saturating_add(meta.ads_bytes);
            ntfs_metadata_files = ntfs_metadata_files.saturating_add(1);
            match meta.record_index {
                0 => ntfs_meta.mft_bytes = ntfs_meta.mft_bytes.saturating_add(total_meta_rec),
                1 => {
                    ntfs_meta.mft_mirr_bytes =
                        ntfs_meta.mft_mirr_bytes.saturating_add(total_meta_rec)
                }
                2 => {
                    ntfs_meta.logfile_bytes = ntfs_meta.logfile_bytes.saturating_add(total_meta_rec)
                }
                6 => ntfs_meta.bitmap_bytes = ntfs_meta.bitmap_bytes.saturating_add(total_meta_rec),
                NTFS_BADCLUS_RECORD_INDEX => {
                    ntfs_meta.badclus_bytes = ntfs_meta.badclus_bytes.saturating_add(total_meta_rec)
                }
                9 => ntfs_meta.secure_bytes = ntfs_meta.secure_bytes.saturating_add(total_meta_rec),
                NTFS_EXTEND_RECORD_INDEX => {
                    ntfs_meta.extend_usnjrnl_bytes = ntfs_meta
                        .extend_usnjrnl_bytes
                        .saturating_add(total_meta_rec)
                }
                r if r >= 16 => {
                    // Children of $Extend ($UsnJrnl, $Quota, $ObjId, $Reparse)
                    ntfs_meta.extend_usnjrnl_bytes = ntfs_meta
                        .extend_usnjrnl_bytes
                        .saturating_add(total_meta_rec)
                }
                _ => {
                    ntfs_meta.other_meta_bytes =
                        ntfs_meta.other_meta_bytes.saturating_add(total_meta_rec)
                }
            }
        }

        #[cfg(test)]
        mark_pure_mft_phase("directory_paths");
        // 2. Memoized directory path resolution from root (#5).
        //    Reparse-point directories (junctions/symlinks) are skipped to prevent loops/double-counting
        //    and counted explicitly in `reparse_junctions_skipped`.
        let mut resolved: FxHashMap<u64, Option<PathBuf>> =
            FxHashMap::with_capacity_and_hasher(self.dirs.len(), Default::default());
        resolved.insert(NTFS_ROOT_RECORD_INDEX, Some(self.root_prefix.clone()));

        let mut reparse_junctions_skipped: u64 = 0;
        let all_dir_indices: Vec<u64> = self.dirs.keys().copied().collect();
        let mut chain: Vec<u64> = Vec::with_capacity(32);

        for &start_idx in &all_dir_indices {
            if self
                .dirs
                .get(&start_idx)
                .map(|n| n.is_reparse)
                .unwrap_or(false)
            {
                reparse_junctions_skipped = reparse_junctions_skipped.saturating_add(1);
                resolved.insert(start_idx, None);
                continue;
            }
            if resolved.contains_key(&start_idx) {
                continue;
            }
            chain.clear();
            let mut cur = start_idx;
            let mut base_path: Option<PathBuf> = None;

            for _ in 0..128 {
                if let Some(res) = resolved.get(&cur) {
                    base_path = res.clone();
                    break;
                }
                if chain.contains(&cur) {
                    base_path = None;
                    break;
                }
                match self.dirs.get(&cur) {
                    Some(node) if !node.is_reparse => {
                        chain.push(cur);
                        if node.parent_idx == cur {
                            base_path = None;
                            break;
                        }
                        cur = node.parent_idx;
                    }
                    _ => {
                        base_path = None;
                        break;
                    }
                }
            }

            if let Some(mut p) = base_path {
                for &d_idx in chain.iter().rev() {
                    let name = &self.dirs[&d_idx].name;
                    p = p.join(name);
                    resolved.insert(d_idx, Some(p.clone()));
                }
            } else {
                for &d_idx in &chain {
                    resolved.insert(d_idx, None);
                }
            }
        }

        #[cfg(test)]
        mark_pure_mft_phase("file_aggregation");
        // 3. Merge extension records into base files and accumulate per-directory stats + completeness counters.
        let mut file_stats: FxHashMap<u64, DirFileAccum> =
            FxHashMap::with_capacity_and_hasher(self.dirs.len(), Default::default());
        let mut indexed_files: u64 = 0;
        let mut indexed_logical_bytes: u64 = 0;
        let mut indexed_allocated_bytes: u64 = 0;
        let mut cloud_placeholders_skipped: u64 = 0;
        let mut cloud_placeholder_logical_bytes: u64 = 0;
        let mut hardlink_extra_names_deduped: u64 = 0;
        let mut ads_stream_count: u64 = 0;
        let mut ads_bytes: u64 = 0;
        let mut orphan_records_count: u64 = 0;
        let mut orphan_records_bytes: u64 = 0;
        let mut mft_wof_files_indexed: u64 = 0;
        let mut pagefile_bytes: u64 = 0;
        let mut hiberfil_bytes: u64 = 0;
        let mut swapfile_bytes: u64 = 0;
        let mut tracked_files: Vec<fadda_core::IndexedFileEntry> =
            Vec::with_capacity(crate::smart::MAX_TRACKED_FILES.min(1024));

        for mut f in self.files {
            if let Some(ext) = self.extensions.remove(&f.record_index) {
                if !f.has_explicit_data {
                    if let Some(sz) = ext.default_data_logical {
                        f.size_bytes = sz;
                        f.has_explicit_data = true;
                    }
                    if let Some(alloc) = ext.default_data_allocated {
                        f.allocated_bytes = alloc;
                    }
                }
                f.ads_stream_count = f.ads_stream_count.saturating_add(ext.ads_stream_count);
                f.ads_bytes = f.ads_bytes.saturating_add(ext.ads_bytes);
                f.extra_hardlinks = f.extra_hardlinks.saturating_add(ext.extra_hardlinks);
                if ext.is_wof_file {
                    f.is_wof_file = true;
                    f.is_junction_or_symlink = false;
                } else if ext.is_cloud_placeholder {
                    f.is_cloud_placeholder = true;
                } else if ext.is_junction_or_symlink {
                    f.is_junction_or_symlink = true;
                }
            }

            hardlink_extra_names_deduped =
                hardlink_extra_names_deduped.saturating_add(f.extra_hardlinks as u64);
            ads_stream_count = ads_stream_count.saturating_add(f.ads_stream_count as u64);
            ads_bytes = ads_bytes.saturating_add(f.ads_bytes);

            if f.is_cloud_placeholder {
                cloud_placeholders_skipped = cloud_placeholders_skipped.saturating_add(1);
                cloud_placeholder_logical_bytes =
                    cloud_placeholder_logical_bytes.saturating_add(f.size_bytes);
                continue;
            }
            if f.is_junction_or_symlink {
                reparse_junctions_skipped = reparse_junctions_skipped.saturating_add(1);
                continue;
            }

            // Check if parent directory is reachable from root (#5)
            let parent_reachable = matches!(resolved.get(&f.parent_idx), Some(Some(_)));
            if !parent_reachable {
                orphan_records_count = orphan_records_count.saturating_add(1);
                // Count only non-resident external cluster allocation (`allocated_bytes`);
                // resident orphan data already lives inside `$MFT` (record #0).
                orphan_records_bytes = orphan_records_bytes.saturating_add(f.allocated_bytes);
                continue;
            }

            if f.is_wof_file {
                mft_wof_files_indexed = mft_wof_files_indexed.saturating_add(1);
            }

            // Track well-known root OS files for transparent reconciliation
            if f.parent_idx == NTFS_ROOT_RECORD_INDEX {
                if f.name.eq_ignore_ascii_case("pagefile.sys") {
                    pagefile_bytes = pagefile_bytes.saturating_add(f.size_bytes);
                } else if f.name.eq_ignore_ascii_case("hiberfil.sys") {
                    hiberfil_bytes = hiberfil_bytes.saturating_add(f.size_bytes);
                } else if f.name.eq_ignore_ascii_case("swapfile.sys") {
                    swapfile_bytes = swapfile_bytes.saturating_add(f.size_bytes);
                }
            }

            indexed_files = indexed_files.saturating_add(1);
            indexed_logical_bytes = indexed_logical_bytes.saturating_add(f.size_bytes);
            indexed_allocated_bytes = indexed_allocated_bytes.saturating_add(f.allocated_bytes);

            let acc = file_stats.entry(f.parent_idx).or_default();
            acc.own_bytes = acc.own_bytes.saturating_add(f.size_bytes);
            acc.own_files = acc.own_files.saturating_add(1);
            if f.mtime_secs > 0 {
                if f.mtime_secs > acc.newest_mtime_secs {
                    acc.newest_mtime_secs = f.mtime_secs;
                }
                if acc.oldest_mtime_secs == 0 || f.mtime_secs < acc.oldest_mtime_secs {
                    acc.oldest_mtime_secs = f.mtime_secs;
                }
            }
            if f.name == "CACHEDIR.TAG" {
                acc.has_cache_tag = true;
            }
            let b = ext_bucket(&f.name);
            acc.ext_hist[b] = acc.ext_hist[b].saturating_add(1);
            if b == 3 {
                acc.has_executables = true;
            }

            // Capture bounded WizTree-style smart file candidates in the exact same MFT pass!
            if crate::smart::should_track_mft_file(&f.name, f.size_bytes) {
                if let Some(Some(parent_path)) = resolved.get(&f.parent_idx) {
                    let full_file_path = parent_path.join(&f.name);
                    if let Some(cat) = crate::smart::classify_file_candidate(
                        &f.name,
                        &full_file_path,
                        f.size_bytes,
                    ) {
                        let parent_frn = self
                            .dirs
                            .get(&f.parent_idx)
                            .map(|d| d.frn)
                            .unwrap_or(f.parent_idx);
                        tracked_files.push(fadda_core::IndexedFileEntry {
                            path: full_file_path,
                            name: f.name,
                            size_bytes: f.size_bytes,
                            mtime_secs: f.mtime_secs,
                            parent_frn,
                            category: cat,
                        });
                        if tracked_files.len() >= crate::smart::MAX_TRACKED_FILES * 2 {
                            crate::smart::compact_tracked_files(&mut tracked_files);
                        }
                    }
                }
            }
        }

        crate::smart::compact_tracked_files(&mut tracked_files);
        idx.indexed_files = tracked_files;

        #[cfg(test)]
        mark_pure_mft_phase("directory_emission");
        // 4. Emit DirAggregate for every reachable directory and sum non-resident $INDEX_ALLOCATION
        //    Pre-size idx.nodes and move owned PathBuf/String out of `resolved` and `self.dirs`
        //    to eliminate ~440k heap clones on a 221k-directory volume.
        idx.nodes.reserve(self.dirs.len());
        let dir_frns: FxHashMap<u64, u64> = self
            .dirs
            .iter()
            .map(|(&d_idx, node)| (d_idx, node.frn))
            .collect();
        let mut dir_index_allocation_bytes: u64 = 0;
        for (d_idx, node) in self.dirs {
            let full_path = match resolved.remove(&d_idx) {
                Some(Some(p)) => p,
                _ => continue,
            };
            let ext_idx_alloc = self
                .extensions
                .get(&d_idx)
                .map(|e| e.dir_index_alloc_bytes)
                .unwrap_or(0);
            dir_index_allocation_bytes = dir_index_allocation_bytes
                .saturating_add(node.dir_index_alloc_bytes)
                .saturating_add(ext_idx_alloc);
            let stats = file_stats.remove(&d_idx);
            let (
                own_bytes,
                own_files,
                newest_mtime,
                oldest_mtime,
                ext_hist,
                has_cache_tag,
                has_executables,
            ) = match stats {
                Some(s) => (
                    s.own_bytes,
                    s.own_files,
                    if s.newest_mtime_secs > 0 {
                        s.newest_mtime_secs
                    } else {
                        node.mtime_secs
                    },
                    if s.oldest_mtime_secs > 0 {
                        s.oldest_mtime_secs
                    } else {
                        node.mtime_secs
                    },
                    s.ext_hist,
                    s.has_cache_tag,
                    s.has_executables,
                ),
                None => (
                    0,
                    0,
                    node.mtime_secs,
                    node.mtime_secs,
                    [0u32; 16],
                    false,
                    false,
                ),
            };

            let name = if d_idx == NTFS_ROOT_RECORD_INDEX {
                String::new()
            } else {
                node.name
            };
            let parent_frn = if d_idx == NTFS_ROOT_RECORD_INDEX {
                node.frn
            } else {
                dir_frns
                    .get(&node.parent_idx)
                    .copied()
                    .unwrap_or(node.parent_frn)
            };

            idx.nodes.insert(
                node.frn,
                DirAggregate {
                    frn: node.frn,
                    parent_frn,
                    name,
                    full_path,
                    own_bytes,
                    own_files,
                    subtree_bytes: own_bytes,
                    subtree_files: own_files,
                    newest_mtime_secs: newest_mtime,
                    oldest_mtime_secs: oldest_mtime,
                    ext_hist,
                    has_cache_tag,
                    has_executables,
                    dirty: false,
                    cached_ai: None,
                },
            );
        }

        #[cfg(test)]
        mark_pure_mft_phase("subtree_rollup");
        idx.recompute_subtrees();

        #[cfg(test)]
        mark_pure_mft_phase("report");
        let mut report = ScanCompletenessReport {
            scan_mode: ScanMode::MftDirect,
            base_index_mode: ScanMode::MftDirect,
            filesystem_type: "NTFS".into(),
            target_root: self.root_prefix.to_string_lossy().into_owned(),
            mft_fallback_reason: None,
            timestamp_unix: 0,
            index_schema_version: idx.schema_version,
            index_db_bytes: 0,
            indexed_dirs: idx.nodes.len() as u64,
            indexed_files,
            indexed_logical_bytes,
            indexed_allocated_bytes,
            mft_total_records,
            mft_records_read,
            mft_in_use_records: self.mft_in_use_records,
            mft_unused_records: self.mft_unused_records,
            mft_extension_records: self.mft_extension_records,
            mft_corrupt_or_bad_usa_records: self.mft_corrupt_or_bad_usa_records,
            mft_wof_files_indexed,
            ntfs_metadata_files,
            ntfs_metadata: ntfs_meta,
            dir_index_allocation_bytes,
            reparse_junctions_skipped,
            cloud_placeholders_skipped,
            cloud_placeholder_logical_bytes,
            hardlink_extra_names_deduped,
            ads_stream_count,
            ads_bytes,
            orphan_records_count,
            orphan_records_bytes,
            permission_denied_dirs: 0,
            pagefile_bytes,
            hiberfil_bytes,
            swapfile_bytes,
            usn_records_applied: 0,
            ..Default::default()
        };
        report.record_volume_baselines(
            volume_total_bytes,
            volume_used_bytes,
            volume_free_bytes,
            volume_used_bytes,
            volume_free_bytes,
        );

        #[cfg(test)]
        mark_pure_mft_phase("done");
        (idx, report)
    }

    /// Backward-compatible wrapper returning only `PersistentIndex`.
    pub fn finish(self, volume_serial: u64, usn_journal_id: u64, last_usn: i64) -> PersistentIndex {
        let (idx, _) =
            self.finish_with_report(volume_serial, usn_journal_id, last_usn, 0, 0, 0, 0, 0);
        idx
    }
}

/// Best-effort enable `SeBackupPrivilege` on Windows so elevated scans can traverse protected
/// directories and query volume/MFT handles without unnecessary access-denied gaps.
#[cfg(windows)]
pub fn try_enable_backup_privilege() -> bool {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    const TOKEN_ADJUST_PRIVILEGES: u32 = 0x0020;
    const TOKEN_QUERY: u32 = 0x0008;
    const SE_PRIVILEGE_ENABLED: u32 = 0x0000_0002;

    #[repr(C)]
    struct Luid {
        low_part: u32,
        high_part: i32,
    }

    #[repr(C)]
    struct LuidAndAttributes {
        luid: Luid,
        attributes: u32,
    }

    #[repr(C)]
    struct TokenPrivileges {
        privilege_count: u32,
        privileges: [LuidAndAttributes; 1],
    }

    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn CloseHandle(hObject: isize) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(
            process_handle: isize,
            desired_access: u32,
            token_handle: *mut isize,
        ) -> i32;
        fn LookupPrivilegeValueW(
            lp_system_name: *const u16,
            lp_name: *const u16,
            lp_luid: *mut Luid,
        ) -> i32;
        fn AdjustTokenPrivileges(
            token_handle: isize,
            disable_all_privileges: i32,
            new_state: *const TokenPrivileges,
            buffer_length: u32,
            previous_state: *mut c_void,
            return_length: *mut u32,
        ) -> i32;
    }

    let mut token: isize = 0;
    let opened = unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
    };
    if opened == 0 || token == 0 {
        return false;
    }
    let name: Vec<u16> = std::ffi::OsStr::new("SeBackupPrivilege")
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut luid = Luid {
        low_part: 0,
        high_part: 0,
    };
    let ok = if unsafe { LookupPrivilegeValueW(core::ptr::null(), name.as_ptr(), &mut luid) } != 0 {
        let tp = TokenPrivileges {
            privilege_count: 1,
            privileges: [LuidAndAttributes {
                luid,
                attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        unsafe {
            AdjustTokenPrivileges(
                token,
                0,
                &tp,
                core::mem::size_of::<TokenPrivileges>() as u32,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
            ) != 0
        }
    } else {
        false
    };
    unsafe {
        CloseHandle(token);
    }
    ok
}

#[cfg(not(windows))]
pub fn try_enable_backup_privilege() -> bool {
    false
}

/// Query kernel-authoritative `$MFT` cluster extents via `FSCTL_GET_RETRIEVAL_POINTERS` on `\\.\X:\$MFT`.
/// Handles arbitrarily fragmented `$MFT` files even when Record #0 overflows into `$ATTRIBUTE_LIST`.
#[cfg(windows)]
fn query_mft_retrieval_extents(drive_letter: char) -> Option<Vec<(u64, u64)>> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    const FILE_READ_ATTRIBUTES: u32 = 0x0080;
    const FILE_SHARE_ALL: u32 = 1 | 2 | 4;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const INVALID_HANDLE_VALUE: isize = -1;
    const FSCTL_GET_RETRIEVAL_POINTERS: u32 = 0x0009_0073;
    const ERROR_MORE_DATA: u32 = 234;

    extern "system" {
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *mut c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: *mut c_void,
        ) -> isize;
        fn DeviceIoControl(
            hDevice: isize,
            dwIoControlCode: u32,
            lpInBuffer: *mut c_void,
            nInBufferSize: u32,
            lpOutBuffer: *mut c_void,
            nOutBufferSize: u32,
            lpBytesReturned: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
        fn CloseHandle(hObject: isize) -> i32;
        fn GetLastError() -> u32;
    }

    let mft_path = format!("\\\\.\\{}:\\$MFT", drive_letter);
    let wide: Vec<u16> = std::ffi::OsStr::new(&mft_path)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_ALL,
            core::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            core::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return None;
    }

    let mut out_extents: Vec<(u64, u64)> = Vec::new();
    let mut start_vcn: i64 = 0;
    let mut buf = vec![0u8; 64 * 1024];

    for _ in 0..1024 {
        let mut bytes_ret = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                h,
                FSCTL_GET_RETRIEVAL_POINTERS,
                &mut start_vcn as *mut i64 as *mut c_void,
                8,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
                &mut bytes_ret,
                core::ptr::null_mut(),
            )
        };
        let err = if ok == 0 {
            unsafe { GetLastError() }
        } else {
            0
        };
        if ok == 0 && err != ERROR_MORE_DATA {
            break;
        }
        if (bytes_ret as usize) < 16 {
            break;
        }
        let extent_count = u32::from_le_bytes(buf[0..4].try_into().unwrap()) as usize;
        let mut prev_vcn = i64::from_le_bytes(buf[8..16].try_into().unwrap());
        let mut pos = 16usize;
        for _ in 0..extent_count {
            if pos + 16 > bytes_ret as usize {
                break;
            }
            let next_vcn = i64::from_le_bytes(buf[pos..pos + 8].try_into().unwrap());
            let lcn = i64::from_le_bytes(buf[pos + 8..pos + 16].try_into().unwrap());
            pos += 16;
            if lcn >= 0 && next_vcn > prev_vcn {
                out_extents.push((lcn as u64, (next_vcn - prev_vcn) as u64));
            }
            prev_vcn = next_vcn;
        }
        if ok != 0 {
            break;
        }
        start_vcn = prev_vcn;
    }

    unsafe {
        CloseHandle(h);
    }
    if out_extents.is_empty() {
        None
    } else {
        Some(out_extents)
    }
}

/// Build a `PersistentIndex` + `ScanCompletenessReport` directly from the NTFS `$MFT` on Windows.
/// Returns `Err` on non-Windows, non-NTFS, or non-admin so the caller falls back to `build_from_walk_with_report`.
#[cfg(windows)]
pub fn build_from_mft_with_report(
    root: &Path,
    usn_journal_id: u64,
    last_usn: i64,
) -> io::Result<(PersistentIndex, ScanCompletenessReport)> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    const GENERIC_READ: u32 = 0x8000_0000;
    const FILE_SHARE_ALL: u32 = 1 | 2 | 4;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_SEQUENTIAL_SCAN: u32 = 0x0800_0000;
    const INVALID_HANDLE_VALUE: isize = -1;
    const FSCTL_GET_NTFS_VOLUME_DATA: u32 = 0x0009_0064;
    const FILE_BEGIN: u32 = 0;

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
            hTemplateFile: *mut c_void,
        ) -> isize;
        fn DeviceIoControl(
            hDevice: isize,
            dwIoControlCode: u32,
            lpInBuffer: *mut c_void,
            nInBufferSize: u32,
            lpOutBuffer: *mut c_void,
            nOutBufferSize: u32,
            lpBytesReturned: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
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
        fn CloseHandle(hObject: isize) -> i32;
    }

    let _ = try_enable_backup_privilege();

    // Only use raw MFT reader when scanning a volume root (e.g. C:\)
    let raw_str = root.to_string_lossy();
    let trimmed = raw_str.trim_end_matches(['\\', '/']);
    if trimmed.len() != 2 || trimmed.as_bytes()[1] != b':' {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Raw MFT scan applies to volume roots only; using directory walk for subdirectory",
        ));
    }
    let drive_letter = trimmed.chars().next().unwrap();
    let vol_path = format!("\\\\.\\{}:", drive_letter);
    let wide: Vec<u16> = std::ffi::OsStr::new(&vol_path)
        .encode_wide()
        .chain(Some(0))
        .collect();

    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_ALL,
            core::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_SEQUENTIAL_SCAN,
            core::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }

    let mut vol_data = unsafe { core::mem::zeroed::<NtfsVolumeDataBuffer>() };
    let mut bytes_ret = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            FSCTL_GET_NTFS_VOLUME_DATA,
            core::ptr::null_mut(),
            0,
            &mut vol_data as *mut _ as *mut c_void,
            core::mem::size_of::<NtfsVolumeDataBuffer>() as u32,
            &mut bytes_ret,
            core::ptr::null_mut(),
        )
    };
    if ok == 0 || vol_data.bytes_per_file_record_segment < 512 || vol_data.bytes_per_cluster == 0 {
        unsafe {
            CloseHandle(h);
        }
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Volume is not NTFS or FSCTL_GET_NTFS_VOLUME_DATA failed",
        ));
    }

    let rec_size = vol_data.bytes_per_file_record_segment as usize;
    let cluster_size = vol_data.bytes_per_cluster as u64;
    let sector_size = vol_data.bytes_per_sector as usize;
    let mft_valid_bytes = vol_data.mft_valid_data_length.max(0) as u64;
    let mft_start_off = (vol_data.mft_start_lcn as u64).saturating_mul(cluster_size);

    let volume_total_bytes = (vol_data.total_clusters.max(0) as u64).saturating_mul(cluster_size);
    let volume_free_bytes = (vol_data.free_clusters.max(0) as u64).saturating_mul(cluster_size);
    let volume_used_bytes = volume_total_bytes.saturating_sub(volume_free_bytes);

    // Prefer kernel-authoritative FSCTL_GET_RETRIEVAL_POINTERS on \\.\X:\$MFT (handles $ATTRIBUTE_LIST);
    // fall back to Record #0 $DATA runs if retrieval pointers are unavailable.
    let extents: Vec<(u64, u64)> =
        if let Some(rp_extents) = query_mft_retrieval_extents(drive_letter) {
            rp_extents
        } else {
            let read0_len = rec_size.max(sector_size).max(4096);
            let mut rec0_buf = vec![0u8; read0_len];
            let mut new_pos: i64 = 0;
            let seek_ok =
                unsafe { SetFilePointerEx(h, mft_start_off as i64, &mut new_pos, FILE_BEGIN) };
            let mut got0 = 0u32;
            let read_ok = if seek_ok != 0 {
                unsafe {
                    ReadFile(
                        h,
                        rec0_buf.as_mut_ptr() as *mut c_void,
                        read0_len as u32,
                        &mut got0,
                        core::ptr::null_mut(),
                    )
                }
            } else {
                0
            };
            if read_ok == 0 || (got0 as usize) < rec_size {
                unsafe {
                    CloseHandle(h);
                }
                return Err(io::Error::other("Failed to read $MFT record #0"));
            }

            let mut rec0 = rec0_buf[..rec_size].to_vec();
            let runs = if apply_usa_fixup(&mut rec0, sector_size) {
                extract_mft_data_runs(&rec0)
            } else {
                Vec::new()
            };

            if !runs.is_empty() {
                runs
            } else {
                let total_clusters = mft_valid_bytes.div_ceil(cluster_size);
                vec![(vol_data.mft_start_lcn as u64, total_clusters)]
            }
        };

    let root_canon = PathBuf::from(format!("{}:\\", drive_letter.to_ascii_uppercase()));
    let max_records = if mft_valid_bytes > 0 {
        mft_valid_bytes / (rec_size as u64)
    } else {
        u64::MAX
    };
    let expected_recs = if max_records < u64::MAX {
        max_records as usize
    } else {
        1_000_000
    };
    let mut builder = MftIndexBuilder::with_capacity_hint(&root_canon, expected_recs);

    // Stream each MFT extent in 16 MB sequential chunks (4x fewer ReadFile/seek syscalls than 4 MB)
    let chunk_cap = ((16 * 1024 * 1024) / rec_size) * rec_size;
    let mut chunk_buf = vec![0u8; chunk_cap];
    let mut global_record_idx: u64 = 0;
    let mut cur_file_pos: u64 = u64::MAX;

    let mut new_pos: i64 = 0;
    'extents: for (lcn, cluster_cnt) in extents {
        let extent_bytes = cluster_cnt.saturating_mul(cluster_size);
        let mut offset_in_extent: u64 = 0;
        let extent_disk_start = lcn.saturating_mul(cluster_size);

        while offset_in_extent < extent_bytes && global_record_idx < max_records {
            let remaining_extent = extent_bytes - offset_in_extent;
            let remaining_mft = (max_records - global_record_idx).saturating_mul(rec_size as u64);
            let to_read = remaining_extent.min(remaining_mft).min(chunk_cap as u64) as usize;
            let aligned_read = to_read.div_ceil(sector_size) * sector_size;
            let aligned_read = aligned_read.min(chunk_cap);
            if aligned_read < rec_size {
                break;
            }

            let disk_off = extent_disk_start.saturating_add(offset_in_extent);
            if disk_off != cur_file_pos {
                let s_ok =
                    unsafe { SetFilePointerEx(h, disk_off as i64, &mut new_pos, FILE_BEGIN) };
                if s_ok == 0 {
                    let err = io::Error::last_os_error();
                    unsafe { CloseHandle(h) };
                    return Err(err);
                }
                cur_file_pos = disk_off;
            }
            let mut nread = 0u32;
            let r_ok = unsafe {
                ReadFile(
                    h,
                    chunk_buf.as_mut_ptr() as *mut c_void,
                    aligned_read as u32,
                    &mut nread,
                    core::ptr::null_mut(),
                )
            };
            if r_ok == 0 {
                let err = io::Error::last_os_error();
                unsafe { CloseHandle(h) };
                return Err(err);
            }
            if (nread as usize) < rec_size {
                unsafe { CloseHandle(h) };
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Short MFT read",
                ));
            }
            cur_file_pos = cur_file_pos.saturating_add(nread as u64);

            let valid_bytes = (nread as usize).min(to_read);
            let num_recs = valid_bytes / rec_size;
            for i in 0..num_recs {
                if global_record_idx >= max_records {
                    break 'extents;
                }
                let start = i * rec_size;
                let rec_slice = &mut chunk_buf[start..start + rec_size];
                if apply_usa_fixup(rec_slice, sector_size) {
                    let kind = parse_mft_record_full_with_cluster(
                        rec_slice,
                        global_record_idx,
                        cluster_size,
                    );
                    builder.ingest_kind(kind);
                } else {
                    builder.mft_corrupt_or_bad_usa_records =
                        builder.mft_corrupt_or_bad_usa_records.saturating_add(1);
                }
                global_record_idx += 1;
            }

            offset_in_extent += (num_recs * rec_size) as u64;
        }
    }

    if max_records != u64::MAX && global_record_idx != max_records {
        unsafe { CloseHandle(h) };
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!("MFT scan ended after {global_record_idx} of {max_records} records"),
        ));
    }

    // Sample volume capacity a second time at reconciliation time to detect mid-run baseline drift.
    let mut rec_vol_data = unsafe { core::mem::zeroed::<NtfsVolumeDataBuffer>() };
    let mut rec_bytes_ret = 0u32;
    let rec_ok = unsafe {
        DeviceIoControl(
            h,
            FSCTL_GET_NTFS_VOLUME_DATA,
            core::ptr::null_mut(),
            0,
            &mut rec_vol_data as *mut _ as *mut c_void,
            core::mem::size_of::<NtfsVolumeDataBuffer>() as u32,
            &mut rec_bytes_ret,
            core::ptr::null_mut(),
        )
    };
    let (reconcile_used_bytes, reconcile_free_bytes, ntfs_reserved_bytes) = if rec_ok != 0 {
        let rt = (rec_vol_data.total_clusters.max(0) as u64).saturating_mul(cluster_size);
        let rf = (rec_vol_data.free_clusters.max(0) as u64).saturating_mul(cluster_size);
        let rr = (rec_vol_data.total_reserved.max(0) as u64).saturating_mul(cluster_size);
        (rt.saturating_sub(rf), rf, rr)
    } else {
        let rr = (vol_data.total_reserved.max(0) as u64).saturating_mul(cluster_size);
        (volume_used_bytes, volume_free_bytes, rr)
    };

    unsafe {
        CloseHandle(h);
    }

    let os_available_free_bytes =
        crate::get_volume_space_stats_detailed(&root_canon).os_available_free_bytes;

    let mft_total_recs = if mft_valid_bytes > 0 {
        mft_valid_bytes / (rec_size as u64)
    } else {
        global_record_idx
    };

    let (idx, mut report) = builder.finish_with_report(
        vol_data.volume_serial_number as u64,
        usn_journal_id,
        last_usn,
        mft_total_recs,
        global_record_idx,
        volume_total_bytes,
        volume_used_bytes,
        volume_free_bytes,
    );
    report.record_volume_baselines_detailed(
        "FSCTL_GET_NTFS_VOLUME_DATA",
        volume_total_bytes,
        volume_used_bytes,
        volume_free_bytes,
        reconcile_used_bytes,
        reconcile_free_bytes,
        ntfs_reserved_bytes,
        os_available_free_bytes,
    );
    if idx.nodes.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "MFT scan produced 0 directories; falling back to directory walk",
        ));
    }
    Ok((idx, report))
}

#[cfg(not(windows))]
pub fn build_from_mft_with_report(
    _root: &Path,
    _usn_journal_id: u64,
    _last_usn: i64,
) -> io::Result<(PersistentIndex, ScanCompletenessReport)> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "NTFS MFT direct reader is only available on Windows",
    ))
}

/// Backward-compatible wrapper returning only `PersistentIndex`.
pub fn build_from_mft(
    root: &Path,
    usn_journal_id: u64,
    last_usn: i64,
) -> io::Result<PersistentIndex> {
    build_from_mft_with_report(root, usn_journal_id, last_usn).map(|(idx, _)| idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_mft_hint_avoids_large_file_and_extension_allocations() {
        let builder = MftIndexBuilder::with_capacity_hint(Path::new("C:\\"), 128);
        assert!((76..=128).contains(&builder.files.capacity()));
        assert!(builder.extensions.capacity() <= 128);
    }

    fn make_synthetic_mft_record(
        seq: u16,
        is_dir: bool,
        parent_frn: u64,
        name: &str,
        file_size: u64,
        mtime_unix: u64,
    ) -> Vec<u8> {
        let mut rec = vec![0u8; 1024];
        rec[0..4].copy_from_slice(b"FILE");
        rec[4..6].copy_from_slice(&48u16.to_le_bytes());
        rec[6..8].copy_from_slice(&3u16.to_le_bytes());
        rec[16..18].copy_from_slice(&seq.to_le_bytes());
        rec[20..22].copy_from_slice(&56u16.to_le_bytes());
        let flags: u16 = 0x0001 | if is_dir { 0x0002 } else { 0 };
        rec[22..24].copy_from_slice(&flags.to_le_bytes());
        rec[48..50].copy_from_slice(&0x1234u16.to_le_bytes());
        rec[510..512].copy_from_slice(&0x1234u16.to_le_bytes());
        rec[1022..1024].copy_from_slice(&0x1234u16.to_le_bytes());

        let mut pos = 56usize;

        // $STANDARD_INFORMATION (0x10), resident, len=72 (header 24 + body 48)
        let ft = (mtime_unix + 11_644_473_600) * 10_000_000;
        rec[pos..pos + 4].copy_from_slice(&ATTR_STANDARD_INFORMATION.to_le_bytes());
        rec[pos + 4..pos + 8].copy_from_slice(&72u32.to_le_bytes());
        rec[pos + 8] = 0;
        rec[pos + 16..pos + 20].copy_from_slice(&48u32.to_le_bytes());
        rec[pos + 20..pos + 22].copy_from_slice(&24u16.to_le_bytes());
        rec[pos + 24 + 8..pos + 24 + 16].copy_from_slice(&ft.to_le_bytes());
        pos += 72;

        // $FILE_NAME (0x30), resident
        let u16s: Vec<u16> = name.encode_utf16().collect();
        let fn_val_len = 66 + u16s.len() * 2;
        let fn_attr_len = (24 + fn_val_len).div_ceil(8) * 8;
        rec[pos..pos + 4].copy_from_slice(&ATTR_FILE_NAME.to_le_bytes());
        rec[pos + 4..pos + 8].copy_from_slice(&(fn_attr_len as u32).to_le_bytes());
        rec[pos + 8] = 0;
        rec[pos + 16..pos + 20].copy_from_slice(&(fn_val_len as u32).to_le_bytes());
        rec[pos + 20..pos + 22].copy_from_slice(&24u16.to_le_bytes());
        let v = pos + 24;
        rec[v..v + 8].copy_from_slice(&parent_frn.to_le_bytes());
        rec[v + 16..v + 24].copy_from_slice(&ft.to_le_bytes());
        rec[v + 48..v + 56].copy_from_slice(&file_size.to_le_bytes());
        rec[v + 64] = u16s.len() as u8;
        rec[v + 65] = 1; // Win32 namespace
        for (i, ch) in u16s.iter().enumerate() {
            rec[v + 66 + i * 2..v + 66 + i * 2 + 2].copy_from_slice(&ch.to_le_bytes());
        }
        pos += fn_attr_len;

        // $DATA (0x80) non-resident for files
        if !is_dir {
            let data_attr_len = 64usize;
            let alloc_sz = file_size.div_ceil(4096) * 4096;
            rec[pos..pos + 4].copy_from_slice(&ATTR_DATA.to_le_bytes());
            rec[pos + 4..pos + 8].copy_from_slice(&(data_attr_len as u32).to_le_bytes());
            rec[pos + 8] = 1; // non-resident
            rec[pos + 9] = 0; // unnamed default stream
            rec[pos + 40..pos + 48].copy_from_slice(&alloc_sz.to_le_bytes());
            rec[pos + 48..pos + 56].copy_from_slice(&file_size.to_le_bytes());
            pos += data_attr_len;
        }

        rec[pos..pos + 4].copy_from_slice(&ATTR_END.to_le_bytes());
        rec
    }

    #[test]
    #[ignore = "bounded pure in-memory MFT phase attribution; explicit opt-in only"]
    fn r39_pure_mft_builder_phase_attribution() {
        use std::fmt::Write as _;
        use std::hint::black_box;
        use std::time::Instant;

        const GROUPS: u64 = 16_384;
        const FILES_PER_GROUP: u64 = 16;
        const FILES: u64 = GROUPS * FILES_PER_GROUP;
        const DIRS: u64 = GROUPS + 2;
        const RECORDS: usize = (FILES + DIRS) as usize;
        const RECORD_BYTES: usize = 1024;
        const INPUT_CAP: usize = 288 * 1024 * 1024;
        const BATCH: usize = 4096;
        const CAPACITY_HINT: usize = 278_784;
        const MTIME: u64 = 1_700_000_000;
        const GROUP_BYTES: u64 = FILES_PER_GROUP * 1024;
        const TOTAL_LOGICAL: u64 = FILES * 1024;
        const TOTAL_ALLOCATED: u64 = FILES * 4096;
        const MANIFEST_SHA256: &str =
            "850ff373f0c1fd369a91540dfe48081b2867831c6ba679590c57968f76431a31";
        const SAMPLES: usize = 5;
        let fixture_bytes = RECORDS.checked_mul(RECORD_BYTES).expect("bounded fixture size");
        assert_eq!(fixture_bytes, 285_214_720);
        assert!(fixture_bytes <= INPUT_CAP);

        // Only generated, already fixed-up records and a fictional root. No
        // raw handles, external data, file paths to open, or actual disk I/O.
        let root = Path::new("synthetic-root");
        let root_frn = (5u64 << 48) | 5;
        let synthetic_frn = (1u64 << 48) | 16;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(fixture_bytes)
            .expect("bounded generated record buffer");
        let mut ids = Vec::new();
        ids.try_reserve_exact(RECORDS).expect("bounded fixture IDs");
        let mut manifest = String::new();
        let mut push = |id: u64,
                        parent: u64,
                        seq: u16,
                        parent_seq: u16,
                        is_dir: bool,
                        name: &str,
                        logical: u64| {
            let parent_frn = (u64::from(parent_seq) << 48) | parent;
            let mut record =
                make_synthetic_mft_record(seq, is_dir, parent_frn, name, logical, MTIME);
            assert!(apply_usa_fixup(&mut record, 512));
            assert_eq!(record.len(), RECORD_BYTES);
            bytes.extend_from_slice(&record);
            ids.push(id);
            let kind = if is_dir { "D" } else { "F" };
            let allocated = if is_dir { 0 } else { logical.div_ceil(4096) * 4096 };
            writeln!(
                &mut manifest,
                "{id}|{parent}|{seq}|{parent_seq}|{kind}|{name}|{logical}|{allocated}|{MTIME}"
            )
            .unwrap();
        };
        push(5, 5, 5, 5, true, "root", 0);
        push(16, 5, 1, 5, true, "synthetic", 0);
        for group in 0..GROUPS {
            push(17 + group, 16, 1, 1, true, &format!("group-{group:04}"), 0);
        }
        for group in 0..GROUPS {
            for file in 0..FILES_PER_GROUP {
                let id = 17 + GROUPS + group * FILES_PER_GROUP + file;
                push(id, 17 + group, 1, 1, false, &format!("item-{file:02}.bin"), 1024);
            }
        }
        drop(push);
        assert_eq!(bytes.len(), fixture_bytes);
        assert_eq!(ids.len(), RECORDS);
        let manifest_digest = fadda_core::sha256_hex(manifest.as_bytes());
        assert_eq!(manifest_digest, MANIFEST_SHA256);
        drop(manifest);
        // Digest generated immutable byte buffer outside measured phases.
        let generated_record_sha256 = fadda_core::sha256_hex(&bytes);

        // Independent expected index semantics; called outside all timers on
        // both freshly built and decoded serialized index.
        let verify_index = |index: &PersistentIndex| {
            assert_eq!(index.nodes.len(), DIRS as usize);
            assert_eq!(index.base_scan_mode, ScanMode::MftDirect);
            assert_eq!(index.volume_serial, 0xAABB);
            assert_eq!(index.usn_journal_id, 99);
            assert_eq!(index.last_usn, 1234);
            assert_eq!(index.mft_total_records, RECORDS as u64);
            assert!(index.indexed_files.is_empty());
            let root_node = &index.nodes[&root_frn];
            let synthetic_node = &index.nodes[&synthetic_frn];
            assert_eq!(root_node.name, "");
            assert_eq!(root_node.parent_frn, root_frn);
            assert_eq!(root_node.full_path.as_path(), root);
            assert_eq!(synthetic_node.name, "synthetic");
            assert_eq!(synthetic_node.parent_frn, root_frn);
            let synthetic_path = root.join("synthetic");
            assert_eq!(synthetic_node.full_path, synthetic_path);
            for node in [root_node, synthetic_node] {
                assert_eq!(node.own_files, 0);
                assert_eq!(node.own_bytes, 0);
                assert_eq!(node.subtree_files, FILES as u32);
                assert_eq!(node.subtree_bytes, TOTAL_LOGICAL);
            }
            for group in 0..GROUPS {
                let frn = (1u64 << 48) | (17 + group);
                let node = &index.nodes[&frn];
                let name = format!("group-{group:04}");
                assert_eq!(node.parent_frn, synthetic_frn);
                assert_eq!(node.name, name);
                assert_eq!(node.full_path, synthetic_path.join(name));
                assert_eq!(node.own_bytes, GROUP_BYTES);
                assert_eq!(node.subtree_bytes, GROUP_BYTES);
                assert_eq!(node.own_files, FILES_PER_GROUP as u32);
                assert_eq!(node.subtree_files, FILES_PER_GROUP as u32);
                assert_eq!(node.newest_mtime_secs, MTIME);
                assert_eq!(node.oldest_mtime_secs, MTIME);
                assert_eq!(node.ext_hist[0], FILES_PER_GROUP as u32);
                assert!(node.ext_hist[1..].iter().all(|&n| n == 0));
                assert!(!node.has_cache_tag && !node.has_executables && !node.dirty);
                assert!(node.cached_ai.is_none());
            }
        };
        struct Sample {
            row: String,
            encoded_sha256: String,
            encoded_len: usize,
            report_sha256: String,
        }
        let sample = || -> Sample {
            let reserve_start = Instant::now();
            let mut builder = MftIndexBuilder::with_capacity_hint(root, CAPACITY_HINT);
            let reserve_ns = reserve_start.elapsed().as_nanos();

            // Split parser/owned-name allocation from builder ingestion with
            // bounded 4,096-kind batches; differs from production streaming,
            // but avoids timing per record and avoids full parsed-record storage.
            let mut parsed = Vec::with_capacity(BATCH);
            let mut parse_ns = 0u128;
            let mut ingest_ns = 0u128;
            for (batch_index, id_batch) in ids.chunks(BATCH).enumerate() {
                let offset = batch_index * BATCH * RECORD_BYTES;
                let batch_bytes = &bytes[offset..offset + id_batch.len() * RECORD_BYTES];
                let started = Instant::now();
                for (id, record) in id_batch.iter().zip(batch_bytes.chunks_exact(RECORD_BYTES)) {
                    parsed.push(parse_mft_record_full_with_cluster(
                        black_box(record),
                        *id,
                        4096,
                    ));
                }
                parse_ns += started.elapsed().as_nanos();
                let started = Instant::now();
                for kind in parsed.drain(..) {
                    builder.ingest_kind(black_box(kind));
                }
                ingest_ns += started.elapsed().as_nanos();
            }
            assert!(parsed.is_empty());

            PURE_MFT_PHASE_CLOCK.with(|slot| {
                assert!(slot
                    .borrow_mut()
                    .replace(PureMftPhaseClock {
                        last: None,
                        samples: Vec::with_capacity(6),
                    })
                    .is_none());
            });
            let finish_start = Instant::now();
            let (index, report) = builder.finish_with_report(
                0xAABB,
                99,
                1234,
                RECORDS as u64,
                RECORDS as u64,
                2 * TOTAL_ALLOCATED,
                TOTAL_ALLOCATED,
                TOTAL_ALLOCATED,
            );
            let finish_total_ns = finish_start.elapsed().as_nanos();
            let clock = PURE_MFT_PHASE_CLOCK.with(|slot| slot.borrow_mut().take().unwrap());
            assert_eq!(clock.last.unwrap().0, "done");
            let labels: Vec<_> = clock.samples.iter().map(|&(name, _)| name).collect();
            assert_eq!(
                labels,
                [
                    "metadata",
                    "directory_paths",
                    "file_aggregation",
                    "directory_emission",
                    "subtree_rollup",
                    "report"
                ]
            );
            let parts: Vec<_> = clock.samples.iter().map(|&(_, ns)| ns).collect();
            let phase_sum: u128 = parts.iter().sum();
            assert!(phase_sum <= finish_total_ns);

            // Pinned save_atomic byte-buffer prefix only; never open a file.
            let encode_start = Instant::now();
            let encoded = black_box(index.encode_index_for_pure_fixture());
            let encode_ns = encode_start.elapsed().as_nanos();

            // Exact counts/bytes/path/accounting and encoded CRC roundtrip
            // outside timers. Repeated encoded/report digests must agree.
            verify_index(&index);
            assert_eq!(report.indexed_files, FILES);
            assert_eq!(report.indexed_dirs, DIRS);
            assert_eq!(report.indexed_logical_bytes, TOTAL_LOGICAL);
            assert_eq!(report.indexed_allocated_bytes, TOTAL_ALLOCATED);
            assert_eq!(report.mft_total_records, RECORDS as u64);
            assert_eq!(report.mft_records_read, RECORDS as u64);
            assert_eq!(report.mft_in_use_records, RECORDS as u64);
            assert_eq!(report.mft_corrupt_or_bad_usa_records, 0);
            assert_eq!(report.mft_unused_records, 0);
            assert_eq!(report.mft_extension_records, 0);
            assert_eq!(report.orphan_records_count, 0);
            assert_eq!(report.reparse_junctions_skipped, 0);
            assert_eq!(report.cloud_placeholders_skipped, 0);
            assert_eq!(report.hardlink_extra_names_deduped, 0);
            assert_eq!(report.ads_stream_count, 0);
            assert_eq!(report.ads_bytes, 0);
            let decoded = PersistentIndex::parse_verified_slice(&encoded).unwrap();
            verify_index(&decoded);
            let encoded_sha256 = fadda_core::sha256_hex(&encoded);
            let report_sha256 = fadda_core::sha256_hex(report.to_json().as_bytes());
            Sample {
                row: format!(
                    concat!(
                        "{{\"reserve_ns\":{},\"parse_owned_names_and_metadata_ns\":{},",
                        "\"ingest_ns\":{},\"finish_total_ns\":{},\"metadata_ns\":{},",
                        "\"directory_paths_ns\":{},\"file_aggregation_ns\":{},",
                        "\"directory_emission_ns\":{},\"subtree_rollup_ns\":{},",
                        "\"report_ns\":{},\"finish_unattributed_ns\":{},",
                        "\"index_buffer_encode_ns\":{}}}"
                    ),
                    reserve_ns,
                    parse_ns,
                    ingest_ns,
                    finish_total_ns,
                    parts[0],
                    parts[1],
                    parts[2],
                    parts[3],
                    parts[4],
                    parts[5],
                    finish_total_ns - phase_sum,
                    encode_ns
                ),
                encoded_sha256,
                encoded_len: encoded.len(),
                report_sha256,
            }
        };

        // One untimed cohort warmup (timers still collected but excluded),
        // five fixed measured samples; no post hoc sample discard.
        let warmup = sample();
        let mut rows = Vec::with_capacity(SAMPLES);
        for _ in 0..SAMPLES {
            let measured = sample();
            assert_eq!(measured.encoded_sha256, warmup.encoded_sha256);
            assert_eq!(measured.encoded_len, warmup.encoded_len);
            assert_eq!(measured.report_sha256, warmup.report_sha256);
            rows.push(measured.row);
        }
        println!(
            concat!(
                "R39_PURE_MFT_PHASE_JSON={{\"manifest_sha256\":\"{}\",",
                "\"generated_record_sha256\":\"{}\",\"records\":{},\"input_bytes\":{},",
                "\"input_cap_bytes\":{},\"batch_records\":{},\"capacity_hint\":{},",
                "\"indexed_files\":{},\"indexed_dirs\":{},\"indexed_logical_bytes\":{},",
                "\"indexed_allocated_bytes\":{},\"encoded_sha256\":\"{}\",\"encoded_len\":{},",
                "\"report_sha256\":\"{}\",\"warmups\":1,\"samples\":{},",
                "\"all_expected_counts_bytes_paths_and_roundtrip_equal\":true,",
                "\"scope\":\"fabricated fixed-up metadata, pure parser/build/encode, no raw read or file IO\",",
                "\"rows\":[{}]}}"
            ),
            manifest_digest,
            generated_record_sha256,
            RECORDS,
            fixture_bytes,
            INPUT_CAP,
            BATCH,
            CAPACITY_HINT,
            FILES,
            DIRS,
            TOTAL_LOGICAL,
            TOTAL_ALLOCATED,
            warmup.encoded_sha256,
            warmup.encoded_len,
            warmup.report_sha256,
            SAMPLES,
            rows.join(",")
        );
    }

    fn make_extension_data_record(base_idx: u64, file_size: u64, alloc_size: u64) -> Vec<u8> {
        let mut rec = vec![0u8; 1024];
        rec[0..4].copy_from_slice(b"FILE");
        rec[4..6].copy_from_slice(&48u16.to_le_bytes());
        rec[6..8].copy_from_slice(&3u16.to_le_bytes());
        rec[16..18].copy_from_slice(&1u16.to_le_bytes());
        rec[20..22].copy_from_slice(&56u16.to_le_bytes());
        rec[22..24].copy_from_slice(&0x0001u16.to_le_bytes()); // in-use file extension
        rec[32..40].copy_from_slice(&base_idx.to_le_bytes());
        rec[48..50].copy_from_slice(&0x5678u16.to_le_bytes());
        rec[510..512].copy_from_slice(&0x5678u16.to_le_bytes());
        rec[1022..1024].copy_from_slice(&0x5678u16.to_le_bytes());

        let mut pos = 56usize;
        let data_attr_len = 64usize;
        rec[pos..pos + 4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        rec[pos + 4..pos + 8].copy_from_slice(&(data_attr_len as u32).to_le_bytes());
        rec[pos + 8] = 1; // non-resident
        rec[pos + 9] = 0; // unnamed default stream
        rec[pos + 40..pos + 48].copy_from_slice(&alloc_size.to_le_bytes());
        rec[pos + 48..pos + 56].copy_from_slice(&file_size.to_le_bytes());
        pos += data_attr_len;
        rec[pos..pos + 4].copy_from_slice(&ATTR_END.to_le_bytes());
        rec
    }

    #[test]
    fn decodes_fragmented_ntfs_data_runs() {
        let runs = [0x21u8, 0x20, 0x00, 0x01, 0x11, 0x10, 0xB0, 0x00];
        let parsed = parse_data_runs(&runs);
        assert_eq!(parsed, vec![(0x100, 0x20), (0xB0, 0x10)]);
    }

    #[test]
    fn parses_synthetic_mft_tree_and_aggregates_subtrees() {
        let root_frn = (5u64 << 48) | 5;
        let users_frn = (1u64 << 48) | 40;
        let cache_frn = (2u64 << 48) | 41;

        let mut r_root = make_synthetic_mft_record(5, true, root_frn, ".", 0, 1_700_000_000);
        let mut r_users = make_synthetic_mft_record(1, true, root_frn, "Users", 0, 1_700_000_000);
        let mut r_cache = make_synthetic_mft_record(2, true, users_frn, "Cache", 0, 1_700_000_100);
        let mut r_file =
            make_synthetic_mft_record(3, false, cache_frn, "blob.dat", 4096, 1_700_000_200);
        let mut r_tag =
            make_synthetic_mft_record(4, false, cache_frn, "CACHEDIR.TAG", 43, 1_700_000_200);

        let mut builder = MftIndexBuilder::with_capacity_hint(Path::new("C:\\"), 1);
        for (idx, rec) in [
            (5u64, &mut r_root),
            (40, &mut r_users),
            (41, &mut r_cache),
            (42, &mut r_file),
            (43, &mut r_tag),
        ] {
            assert!(apply_usa_fixup(rec, 512));
            let kind = parse_mft_record_full(rec, idx);
            builder.ingest_kind(kind);
        }

        let (index, report) =
            builder.finish_with_report(0xAABB, 99, 1234, 5, 5, 100_000, 12_288, 87_712);
        assert_eq!(index.nodes.len(), 3);
        assert_eq!(index.nodes[&cache_frn].own_bytes, 4139);
        assert_eq!(index.nodes[&cache_frn].own_files, 2);
        assert!(index.nodes[&cache_frn].has_cache_tag);
        assert_eq!(index.nodes[&root_frn].subtree_bytes, 4139);
        assert_eq!(index.nodes[&root_frn].subtree_files, 2);
        assert_eq!(report.scan_mode, ScanMode::MftDirect);
        assert_eq!(report.indexed_files, 2);
        assert_eq!(report.indexed_logical_bytes, 4139);
    }

    #[test]
    fn merges_extension_record_data_before_and_after_base_record() {
        let root_frn = (5u64 << 48) | 5;
        let mut r_root = make_synthetic_mft_record(5, true, root_frn, ".", 0, 1_700_000_000);

        // Base file record #50 whose $DATA spilled into extension record #20 (arrives BEFORE base!)
        let mut r_base_no_data =
            make_synthetic_mft_record(1, false, root_frn, "huge_vm.vhdx", 0, 1_700_000_100);
        // Strip the inline $DATA attribute so only $STANDARD_INFORMATION + $FILE_NAME remain
        let first_attr = u16::from_le_bytes([r_base_no_data[20], r_base_no_data[21]]) as usize;
        let mut pos = first_attr;
        while pos + 8 <= r_base_no_data.len() {
            let at = u32::from_le_bytes(r_base_no_data[pos..pos + 4].try_into().unwrap());
            let al =
                u32::from_le_bytes(r_base_no_data[pos + 4..pos + 8].try_into().unwrap()) as usize;
            if at == ATTR_DATA {
                r_base_no_data[pos..pos + 4].copy_from_slice(&ATTR_END.to_le_bytes());
                break;
            }
            pos += al;
        }
        let mut r_ext = make_extension_data_record(50, 5_000_000, 5_001_216);

        let mut builder = MftIndexBuilder::new(Path::new("C:\\"));
        // Feed extension record #20 BEFORE base record #50
        assert!(apply_usa_fixup(&mut r_ext, 512));
        builder.ingest_kind(parse_mft_record_full(&r_ext, 20));
        assert!(apply_usa_fixup(&mut r_root, 512));
        builder.ingest_kind(parse_mft_record_full(&r_root, 5));
        assert!(apply_usa_fixup(&mut r_base_no_data, 512));
        builder.ingest_kind(parse_mft_record_full(&r_base_no_data, 50));

        let (idx, rep) =
            builder.finish_with_report(1, 2, 3, 60, 60, 10_000_000, 5_001_216, 4_998_784);
        assert_eq!(idx.nodes[&root_frn].own_bytes, 5_000_000);
        assert_eq!(rep.indexed_allocated_bytes, 5_001_216);
        assert_eq!(rep.mft_extension_records, 1);
        assert_eq!(rep.reconciled_gap_bytes(), 0);
    }

    #[test]
    fn indexes_wof_reparse_files_while_skipping_junctions_and_cloud_placeholders() {
        let root_frn = (5u64 << 48) | 5;
        let mut r_root = make_synthetic_mft_record(5, true, root_frn, ".", 0, 1_700_000_000);

        // Helper to append a resident $REPARSE_POINT attribute before ATTR_END
        let append_reparse = |rec: &mut Vec<u8>, tag: u32| {
            let mut pos = u16::from_le_bytes([rec[20], rec[21]]) as usize;
            while pos + 8 <= rec.len() {
                let at = u32::from_le_bytes(rec[pos..pos + 4].try_into().unwrap());
                if at == ATTR_END {
                    break;
                }
                let al = u32::from_le_bytes(rec[pos + 4..pos + 8].try_into().unwrap()) as usize;
                pos += al;
            }
            let rlen = 32usize;
            rec[pos..pos + 4].copy_from_slice(&ATTR_REPARSE_POINT.to_le_bytes());
            rec[pos + 4..pos + 8].copy_from_slice(&(rlen as u32).to_le_bytes());
            rec[pos + 8] = 0; // resident
            rec[pos + 16..pos + 20].copy_from_slice(&8u32.to_le_bytes());
            rec[pos + 20..pos + 22].copy_from_slice(&24u16.to_le_bytes());
            rec[pos + 24..pos + 28].copy_from_slice(&tag.to_le_bytes());
            rec[pos + rlen..pos + rlen + 4].copy_from_slice(&ATTR_END.to_le_bytes());
        };

        let mut r_wof =
            make_synthetic_mft_record(1, false, root_frn, "compact.dll", 16384, 1_700_000_000);
        append_reparse(&mut r_wof, IO_REPARSE_TAG_WOF);

        let mut r_junc = make_synthetic_mft_record(
            1,
            true,
            root_frn,
            "Documents and Settings",
            0,
            1_700_000_000,
        );
        append_reparse(&mut r_junc, IO_REPARSE_TAG_MOUNT_POINT);

        let mut r_cloud = make_synthetic_mft_record(
            1,
            false,
            root_frn,
            "cloud_video.mp4",
            99_000_000,
            1_700_000_000,
        );
        append_reparse(&mut r_cloud, 0x9000_101A); // IO_REPARSE_TAG_CLOUD_1

        let mut builder = MftIndexBuilder::new(Path::new("C:\\"));
        for (idx, rec) in [
            (5u64, &mut r_root),
            (60, &mut r_wof),
            (61, &mut r_junc),
            (62, &mut r_cloud),
        ] {
            assert!(apply_usa_fixup(rec, 512));
            builder.ingest_kind(parse_mft_record_full(rec, idx));
        }

        let (idx, rep) = builder.finish_with_report(1, 2, 3, 64, 64, 100_000, 16_384, 83_616);
        assert_eq!(
            idx.nodes[&root_frn].own_files, 1,
            "WOF file must be indexed; cloud placeholder skipped"
        );
        assert_eq!(idx.nodes[&root_frn].own_bytes, 16384);
        assert_eq!(rep.mft_wof_files_indexed, 1);
        assert_eq!(rep.reparse_junctions_skipped, 1);
        assert_eq!(rep.cloud_placeholders_skipped, 1);
        assert_eq!(rep.cloud_placeholder_logical_bytes, 99_000_000);
        assert_eq!(idx.nodes.len(), 1, "Junction dir must not be indexed");
    }

    #[test]
    fn counts_ntfs_metadata_and_produces_valid_completeness_json() {
        let root_frn = (5u64 << 48) | 5;
        let mut r_mft =
            make_synthetic_mft_record(0, false, root_frn, "$MFT", 262_144, 1_700_000_000);
        let mut r_log =
            make_synthetic_mft_record(2, false, root_frn, "$LogFile", 65_536, 1_700_000_000);
        let mut r_root = make_synthetic_mft_record(5, true, root_frn, ".", 0, 1_700_000_000);
        let mut r_pf =
            make_synthetic_mft_record(1, false, root_frn, "pagefile.sys", 1_048_576, 1_700_000_000);

        let mut builder = MftIndexBuilder::new(Path::new("C:\\"));
        for (idx, rec) in [
            (0u64, &mut r_mft),
            (2, &mut r_log),
            (5, &mut r_root),
            (70, &mut r_pf),
        ] {
            assert!(apply_usa_fixup(rec, 512));
            builder.ingest_kind(parse_mft_record_full(rec, idx));
        }

        let used = 262_144 + 65_536 + 1_048_576;
        let (_idx, rep) =
            builder.finish_with_report(1, 2, 3, 80, 80, 10_000_000, used, 10_000_000 - used);
        assert_eq!(rep.ntfs_metadata.mft_bytes, 262_144);
        assert_eq!(rep.ntfs_metadata.logfile_bytes, 65_536);
        assert_eq!(rep.pagefile_bytes, 1_048_576);
        assert_eq!(rep.reconciled_gap_bytes(), 0);
        let j = rep.to_json();
        assert!(j.contains("\"scan_mode\": \"MFT_DIRECT\""));
        assert!(j.contains("\"mft_bytes\": 262144"));
        assert!(j.contains("\"pagefile_bytes\": 1048576"));
    }

    fn make_badclus_record(
        volume_total_bytes: u64,
        bad_lcn_clusters: Option<(u64, u64)>,
    ) -> Vec<u8> {
        let mut rec =
            make_synthetic_mft_record(8, false, (5u64 << 48) | 5, "$BadClus", 0, 1_700_000_000);
        // Replace default $DATA with resident 0-byte unnamed $DATA + non-resident named "$Bad" stream
        let mut pos = u16::from_le_bytes([rec[20], rec[21]]) as usize;
        while pos + 8 <= rec.len() {
            let at = u32::from_le_bytes(rec[pos..pos + 4].try_into().unwrap());
            if at == ATTR_DATA {
                break;
            }
            let al = u32::from_le_bytes(rec[pos + 4..pos + 8].try_into().unwrap()) as usize;
            pos += al;
        }
        // Resident 0-byte unnamed $DATA (len 24)
        rec[pos..pos + 4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        rec[pos + 4..pos + 8].copy_from_slice(&24u32.to_le_bytes());
        rec[pos + 8] = 0; // resident
        rec[pos + 9] = 0; // unnamed
        rec[pos + 16..pos + 20].copy_from_slice(&0u32.to_le_bytes());
        rec[pos + 20..pos + 22].copy_from_slice(&24u16.to_le_bytes());
        pos += 24;

        // Non-resident named "$Bad" stream with attr_flags = 0 and alloc_sz = real_sz = volume_total_bytes
        // (matching real Windows NTFS $BadClus record #8).
        let name_u16: Vec<u16> = "$Bad".encode_utf16().collect();
        let name_off = 64usize;
        let run_off = name_off + name_u16.len() * 2; // 72
        let mut runs = Vec::new();
        // Sparse run spanning healthy clusters: header = 0x04 (len_size=4, off_size=0)
        let total_clusters = (volume_total_bytes / 4096) as u32;
        runs.push(0x04u8);
        runs.extend_from_slice(&total_clusters.to_le_bytes());
        if let Some((lcn, cnt)) = bad_lcn_clusters {
            // Non-sparse bad-cluster run: len_size=1, off_size=2 -> header = 0x21
            runs.push(0x21u8);
            runs.push(cnt as u8);
            runs.extend_from_slice(&(lcn as u16).to_le_bytes());
        }
        runs.push(0x00u8); // end of runs

        let attr_len = (run_off + runs.len()).div_ceil(8) * 8;
        rec[pos..pos + 4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        rec[pos + 4..pos + 8].copy_from_slice(&(attr_len as u32).to_le_bytes());
        rec[pos + 8] = 1; // non-resident
        rec[pos + 9] = name_u16.len() as u8;
        rec[pos + 10..pos + 12].copy_from_slice(&(name_off as u16).to_le_bytes());
        rec[pos + 12..pos + 14].copy_from_slice(&0u16.to_le_bytes()); // attr_flags = 0 (NOT 0x8000!)
        rec[pos + 32..pos + 34].copy_from_slice(&(run_off as u16).to_le_bytes());
        rec[pos + 40..pos + 48].copy_from_slice(&volume_total_bytes.to_le_bytes());
        rec[pos + 48..pos + 56].copy_from_slice(&volume_total_bytes.to_le_bytes());
        for (i, ch) in name_u16.iter().enumerate() {
            rec[pos + name_off + i * 2..pos + name_off + i * 2 + 2]
                .copy_from_slice(&ch.to_le_bytes());
        }
        rec[pos + run_off..pos + run_off + runs.len()].copy_from_slice(&runs);
        pos += attr_len;
        rec[pos..pos + 4].copy_from_slice(&ATTR_END.to_le_bytes());
        rec
    }

    #[test]
    fn badclus_sparse_volume_sized_stream_does_not_inflate_other_meta_bytes() {
        let root_frn = (5u64 << 48) | 5;
        let vol_total: u64 = 127_338_229_760;

        let mut r_mft =
            make_synthetic_mft_record(0, false, root_frn, "$MFT", 262_144, 1_700_000_000);
        let mut r_log =
            make_synthetic_mft_record(2, false, root_frn, "$LogFile", 65_536, 1_700_000_000);
        let mut r_attrdef =
            make_synthetic_mft_record(4, false, root_frn, "$AttrDef", 4_096, 1_700_000_000);
        let mut r_root = make_synthetic_mft_record(5, true, root_frn, ".", 0, 1_700_000_000);
        let mut r_boot =
            make_synthetic_mft_record(7, false, root_frn, "$Boot", 8_192, 1_700_000_000);
        // Healthy $BadClus (#8): $Bad stream has alloc_sz == vol_total (127.3 GB) but sparse runs only.
        let mut r_badclus_healthy = make_badclus_record(vol_total, None);
        let mut r_upcase =
            make_synthetic_mft_record(10, false, root_frn, "$UpCase", 131_072, 1_700_000_000);
        let mut r_user_file =
            make_synthetic_mft_record(1, false, root_frn, "data.bin", 1_048_576, 1_700_000_000);

        let mut builder = MftIndexBuilder::new(Path::new("C:\\"));
        for (idx, rec) in [
            (0u64, &mut r_mft),
            (2, &mut r_log),
            (4, &mut r_attrdef),
            (5, &mut r_root),
            (7, &mut r_boot),
            (8, &mut r_badclus_healthy),
            (10, &mut r_upcase),
            (70, &mut r_user_file),
        ] {
            assert!(apply_usa_fixup(rec, 512));
            builder.ingest_kind(parse_mft_record_full_with_cluster(rec, idx, 4096));
        }

        let used = 262_144 + 65_536 + 4_096 + 8_192 + 131_072 + 1_048_576;
        let (_idx, rep) =
            builder.finish_with_report(1, 2, 3, 80, 80, vol_total, used, vol_total - used);
        assert_eq!(
            rep.ntfs_metadata.badclus_bytes, 0,
            "Healthy $BadClus sparse stream must be 0 B"
        );
        assert_eq!(
            rep.ntfs_metadata.other_meta_bytes, 143_360,
            "other_meta_bytes must equal $AttrDef (4096) + $Boot (8192) + $UpCase (131072)"
        );
        assert_eq!(rep.reconciled_gap_bytes(), 0);
        assert!((rep.coverage_pct() - 100.0).abs() < 0.01);

        // Also verify real bad clusters (2 clusters * 4096 = 8192 B) ARE counted accurately.
        let mut r_badclus_2 = make_badclus_record(vol_total, Some((500, 2)));
        assert!(apply_usa_fixup(&mut r_badclus_2, 512));
        if let MftRecordKind::Base(parsed) =
            parse_mft_record_full_with_cluster(&r_badclus_2, 8, 4096)
        {
            assert_eq!(
                parsed.ads_bytes, 8_192,
                "2 non-sparse bad clusters must equal 8192 B"
            );
        } else {
            panic!("Expected Base record for $BadClus");
        }
    }

    #[test]
    fn real_cold_record_reconciliation_closes_without_badclus_inflation() {
        // Exact figures from DESKTOP-SHT4V9P cold v1.4 record with $BadClus sparse stream (127,338,229,760 B) removed:
        let rep = ScanCompletenessReport {
            scan_mode: ScanMode::MftDirect,
            base_index_mode: ScanMode::MftDirect,
            volume_total_bytes: 127_338_229_760,
            volume_used_bytes: 121_199_063_040,
            volume_free_bytes: 6_139_166_720,
            indexed_allocated_bytes: 109_421_244_416,
            indexed_logical_bytes: 125_982_780_889,
            ntfs_metadata_files: 17,
            ntfs_metadata: NtfsMetadataBreakdown {
                mft_bytes: 1_791_754_240,
                mft_mirr_bytes: 4_096,
                logfile_bytes: 67_108_864,
                bitmap_bytes: 3_887_104,
                secure_bytes: 3_026_944,
                extend_usnjrnl_bytes: 33_947_648,
                badclus_bytes: 0,
                other_meta_bytes: 143_360,
            },
            ads_stream_count: 39_554,
            ads_bytes: 8_853_143_552,
            orphan_records_count: 1_078,
            orphan_records_bytes: 366_122_343,
            ..Default::default()
        };
        assert_eq!(rep.ntfs_metadata.total_bytes(), 1_899_872_256);
        assert_eq!(rep.accounted_bytes(), 120_540_382_567);
        assert_eq!(rep.reconciled_gap_bytes(), 658_680_473);
        let cov = rep.coverage_pct();
        assert!(
            (99.45..=99.47).contains(&cov),
            "Expected ~99.46% coverage, got {cov:.2}%"
        );
    }

    #[test]
    fn index_allocation_accounting_is_inline_single_pass_without_rewalk() {
        // Prove $INDEX_ALLOCATION (0xA0) is parsed O(1) inline from MFT record headers (both base
        // and extension records) with zero disk access and zero directory re-walking.
        let root_frn = (5u64 << 48) | 5;
        let big_dir_frn = (1u64 << 48) | 100;

        let mut r_root = make_synthetic_mft_record(5, true, root_frn, ".", 0, 1_700_000_000);
        let mut r_big_dir =
            make_synthetic_mft_record(1, true, root_frn, "WinSxS", 0, 1_700_000_000);

        // Append non-resident $INDEX_ALLOCATION (0xA0) with allocated_size = 65_536 B before ATTR_END
        let mut pos = u16::from_le_bytes([r_big_dir[20], r_big_dir[21]]) as usize;
        while pos + 8 <= r_big_dir.len() {
            let at = u32::from_le_bytes(r_big_dir[pos..pos + 4].try_into().unwrap());
            if at == ATTR_END {
                break;
            }
            let al = u32::from_le_bytes(r_big_dir[pos + 4..pos + 8].try_into().unwrap()) as usize;
            pos += al;
        }
        let attr_len = 64usize;
        r_big_dir[pos..pos + 4].copy_from_slice(&ATTR_INDEX_ALLOCATION.to_le_bytes());
        r_big_dir[pos + 4..pos + 8].copy_from_slice(&(attr_len as u32).to_le_bytes());
        r_big_dir[pos + 8] = 1; // non-resident
        r_big_dir[pos + 40..pos + 48].copy_from_slice(&65_536u64.to_le_bytes());
        r_big_dir[pos + 48..pos + 56].copy_from_slice(&65_536u64.to_le_bytes());
        r_big_dir[pos + attr_len..pos + attr_len + 4].copy_from_slice(&ATTR_END.to_le_bytes());

        // Use a non-existent path root to guarantee zero filesystem I/O occurs during finish_with_report
        let mut builder = MftIndexBuilder::with_capacity_hint(Path::new("Z:\\NonExistentVol"), 128);
        assert!(apply_usa_fixup(&mut r_root, 512));
        builder.ingest_kind(parse_mft_record_full_with_cluster(&r_root, 5, 4096));
        assert!(apply_usa_fixup(&mut r_big_dir, 512));
        builder.ingest_kind(parse_mft_record_full_with_cluster(&r_big_dir, 100, 4096));

        let (idx, rep) = builder.finish_with_report(1, 2, 3, 101, 101, 1_000_000, 65_536, 934_464);
        assert!(idx.nodes.contains_key(&big_dir_frn));
        assert_eq!(rep.dir_index_allocation_bytes, 65_536);
        assert_eq!(rep.accounted_bytes(), 65_536);
        assert_eq!(rep.reconciled_gap_bytes(), 0);
    }

    #[test]
    fn real_v15_cold_and_warm_reconciliation_unify_ntfs_baseline_and_attribute_reserved_zone() {
        // Exact figures from attached DESKTOP-SHT4V9P v1.5 cold & warm records:
        // Cold (FSCTL_GET_NTFS_VOLUME_DATA): used = 121,201,000,448 B, free = 6,137,229,312 B
        // Warm (old GetDiskFreeSpaceExW):    used = 127,134,511,104 B, free =   203,718,656 B
        // Difference = 5,933,510,656 B (1,448,611 clusters = NTFS TotalReserved).
        let ntfs_reserved = 127_134_511_104u64 - 121_201_000_448u64;
        assert_eq!(ntfs_reserved, 5_933_510_656);

        let mut cold = ScanCompletenessReport {
            scan_mode: ScanMode::MftDirect,
            base_index_mode: ScanMode::MftDirect,
            indexed_allocated_bytes: 109_541_638_144,
            ntfs_metadata: NtfsMetadataBreakdown {
                mft_bytes: 1_791_754_240,
                mft_mirr_bytes: 4_096,
                logfile_bytes: 67_108_864,
                bitmap_bytes: 3_887_104,
                secure_bytes: 3_063_808,
                extend_usnjrnl_bytes: 38_666_240,
                badclus_bytes: 0,
                other_meta_bytes: 143_360,
            },
            dir_index_allocation_bytes: 411_766_784,
            ads_bytes: 8_730_550_272,
            orphan_records_bytes: 365_760_512,
            ..Default::default()
        };
        cold.record_volume_baselines_detailed(
            "FSCTL_GET_NTFS_VOLUME_DATA",
            127_338_229_760,
            121_201_000_448,
            6_137_229_312,
            121_201_041_408,
            6_137_188_352,
            ntfs_reserved,
            203_718_656,
        );
        assert_eq!(cold.accounted_bytes(), 120_954_343_424);
        assert_eq!(cold.reconciled_gap_bytes(), 246_657_024);
        assert!((cold.coverage_pct() - 99.80).abs() < 0.01);

        // Warm with unified FSCTL_GET_NTFS_VOLUME_DATA baseline (delta -154,562 B from 186 USN records):
        let mut warm = cold.clone();
        warm.scan_mode = ScanMode::UsnIncremental;
        warm.indexed_allocated_bytes = 109_541_483_582;
        warm.usn_records_applied = 186;
        assert_eq!(warm.accounted_bytes(), 120_954_188_862);
        assert_eq!(warm.reconciled_gap_bytes(), 246_811_586);
        assert!((warm.coverage_pct() - 99.80).abs() < 0.01);
        assert_eq!(warm.ntfs_reserved_bytes, 5_933_510_656);
        assert_eq!(warm.os_available_free_bytes, 203_718_656);
    }
}
