//! Read-Only FAT32 & exFAT Deleted-File Scanner (USB drives, SD cards, external disks).
//!
//! Pure-Rust parser requiring zero external crates:
//! - Scans FAT32 root-directory deleted entries, retaining an observed short-name suffix,
//!   declared size, and starting cluster. The erased initial byte and long name are not inferred.
//! - Scans exFAT root-directory deleted entry sets, retaining a complete, strictly decoded
//!   residual name where available and declared stream metadata, not a verified original path.

use crate::{DeletedFileEntry, PayloadLocation, Recoverability, ScanSource, UndeleteScanReport};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeFilesystem {
    Ntfs,
    Fat32,
    ExFat,
    Unknown,
}

/// Identifies the filesystem directly from the 512-byte boot sector (VBR).
pub fn detect_filesystem_from_boot_sector(boot: &[u8]) -> VolumeFilesystem {
    if boot.len() < 512 {
        return VolumeFilesystem::Unknown;
    }
    if &boot[3..11] == b"NTFS    " {
        VolumeFilesystem::Ntfs
    } else if &boot[3..11] == b"EXFAT   " {
        VolumeFilesystem::ExFat
    } else if &boot[82..90] == b"FAT32   " {
        VolumeFilesystem::Fat32
    } else {
        VolumeFilesystem::Unknown
    }
}

// The Quick fallback does not resolve allocation chains or prove ownership of
// deleted clusters. Do not turn a contiguous guess or a clipped slice into a
// complete-looking payload. Retaining an entire single-cluster slice preserves
// the existing heuristic only; it still does not establish original content.
fn complete_single_cluster_payload(
    volume: &[u8],
    offset: Option<usize>,
    size: u64,
    cluster_size: u64,
) -> PayloadLocation {
    if size == 0 || size > cluster_size {
        return PayloadLocation::Missing;
    }
    let Some(start) = offset else {
        return PayloadLocation::Missing;
    };
    let Ok(len) = usize::try_from(size) else {
        return PayloadLocation::Missing;
    };
    let Some(end) = start.checked_add(len) else {
        return PayloadLocation::Missing;
    };
    match volume.get(start..end) {
        Some(data) => PayloadLocation::Resident(data.to_vec()),
        None => PayloadLocation::Missing,
    }
}

// FAT short-name bytes use an OEM code page, which this fallback does not know.
// Only the surviving ASCII subset is unambiguous for this display alias;
// remove the prescribed trailing space padding, never repair or decode OEM bytes as UTF-8.
fn observed_short_component(bytes: &[u8]) -> Option<&str> {
    let end = bytes
        .iter()
        .rposition(|&byte| byte != b' ')
        .map_or(0, |idx| idx + 1);
    let bytes = &bytes[..end];
    if !bytes
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || b" $%'-_@~\x60!(){}^#&".contains(byte))
    {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

fn observed_fat32_alias(entry: &[u8]) -> Option<(String, String)> {
    let base = observed_short_component(&entry[1..8])?;
    let ext = observed_short_component(&entry[8..11])?.to_ascii_lowercase();
    if base.is_empty() && ext.is_empty() {
        return None; // No surviving name bytes, not even an extension.
    }
    // '_' is a placeholder for the absent first byte, not a recovered character.
    let name = if ext.is_empty() {
        format!("_{base}")
    } else {
        format!("_{base}.{ext}")
    };
    Some((name, ext))
}

const ROOT_RANGE_INVALID: &str = "تعذّر حساب نطاق الكلاستر الأول من الدليل الجذري؛ لم يُفحص الدليل.";
const ROOT_PREFIX_INCOMPLETE: &str =
    "الكلاستر الأول من الدليل الجذري غير موجود بالكامل في الجزء المقروء؛ لم يُفحص الدليل.";

// A short read prefix is not proof of an empty root. Admit only the full first
// root cluster; this does not imply the remainder of the root chain was read.
fn complete_root_cluster(volume: &[u8], start: usize, cluster_size: u64) -> Result<&[u8], String> {
    let len = usize::try_from(cluster_size).map_err(|_| ROOT_RANGE_INVALID.to_owned())?;
    if len < 32 || (len & 31) != 0 {
        return Err(ROOT_RANGE_INVALID.into());
    }
    let end = start
        .checked_add(len)
        .ok_or_else(|| ROOT_RANGE_INVALID.to_owned())?;
    volume
        .get(start..end)
        .ok_or_else(|| ROOT_PREFIX_INCOMPLETE.to_owned())
}

/// Scans an in-memory or slice-backed FAT32 image for deleted (`0xE5`) files in the root cluster.
pub fn scan_fat32_image(
    drive_letter: &str,
    volume: &[u8],
    limit: usize,
) -> Result<UndeleteScanReport, String> {
    let t0 = Instant::now();
    if volume.len() < 512 || &volume[82..90] != b"FAT32   " {
        return Err("هذا القرص ليس بنظام ملفات FAT32 صالح".into());
    }
    let bytes_per_sector = u16::from_le_bytes([volume[11], volume[12]]) as u64;
    let sectors_per_cluster = volume[13] as u64;
    let reserved_sectors = u16::from_le_bytes([volume[14], volume[15]]) as u64;
    let num_fats = volume[16] as u64;
    let sectors_per_fat =
        u32::from_le_bytes([volume[36], volume[37], volume[38], volume[39]]) as u64;
    let root_cluster = u32::from_le_bytes([volume[44], volume[45], volume[46], volume[47]]) as u64;

    // Validate the geometry fields used to address the first root cluster,
    // not the full FAT specification or allocation chain.
    if !matches!(bytes_per_sector, 512 | 1024 | 2048 | 4096)
        || !sectors_per_cluster.is_power_of_two()
        || sectors_per_cluster > 128
        || reserved_sectors == 0
        || num_fats == 0
        || sectors_per_fat == 0
        || root_cluster < 2
    {
        return Err("ترويسة FAT32 تالفة أو غير مدعومة؛ لم يُفحص الدليل الجذري.".into());
    }
    let cluster_size = bytes_per_sector * sectors_per_cluster;
    let first_data_sector = num_fats
        .checked_mul(sectors_per_fat)
        .and_then(|fat_sectors| reserved_sectors.checked_add(fat_sectors))
        .ok_or_else(|| ROOT_RANGE_INVALID.to_owned())?;
    let cluster_to_offset = |c: u64| -> Option<usize> {
        if c < 2 {
            return None;
        }
        let sec = first_data_sector.checked_add((c - 2).checked_mul(sectors_per_cluster)?)?;
        let off = sec.checked_mul(bytes_per_sector)?;
        usize::try_from(off).ok()
    };

    let root_off = cluster_to_offset(root_cluster).ok_or_else(|| ROOT_RANGE_INVALID.to_owned())?;
    let root_bytes = complete_root_cluster(volume, root_off, cluster_size)?;

    let mut files = Vec::new();
    let mut entries_scanned = 0u64;
    let total_entries = root_bytes.len() / 32;
    for idx in 0..total_entries {
        let ent = &root_bytes[idx * 32..(idx + 1) * 32];
        entries_scanned += 1;
        if ent[0] == 0x00 {
            break;
        }
        if ent[0] != 0xE5 {
            continue;
        }
        let attr = ent[11];
        // Skip LFN, volume label, and subdirectories
        if attr == 0x0F || (attr & 0x18) != 0 {
            continue;
        }
        let size = u32::from_le_bytes([ent[28], ent[29], ent[30], ent[31]]) as u64;
        if size == 0 {
            continue;
        }
        let clus_hi = u16::from_le_bytes([ent[20], ent[21]]) as u64;
        let clus_lo = u16::from_le_bytes([ent[26], ent[27]]) as u64;
        let first_clus = (clus_hi << 16) | clus_lo;

        let observed = observed_fat32_alias(ent);
        let name_observed = observed.is_some();
        let (name, ext) = observed.unwrap_or_else(|| (format!("fat32-entry-{idx}"), String::new()));

        // Unknown/malformed short-name metadata is information only, not
        // a recoverable output under an invented original filename.
        let payload = if name_observed {
            complete_single_cluster_payload(
                volume,
                cluster_to_offset(first_clus),
                size,
                cluster_size,
            )
        } else {
            PayloadLocation::Missing
        };

        let recov = if matches!(payload, PayloadLocation::Resident(_)) {
            Recoverability::Recoverable
        } else {
            Recoverability::Unrecoverable
        };

        files.push(DeletedFileEntry {
            id: format!("fat32-{idx}-{first_clus}"),
            source_drive: drive_letter.to_ascii_uppercase(),
            mft_record: Some(first_clus),
            name,
            original_path: None,
            extension: ext.clone(),
            category: classify_ext(&ext),
            size_bytes: size,
            modified_unix_secs: 0,
            scan_source: ScanSource::QuickMft,
            recoverability: recov,
            total_clusters: size.div_ceil(cluster_size),
            overwritten_clusters: 0,
            note_ar: if !name_observed {
                "اسم FAT32 مش متاح؛ الترميز غير معروف أو الاسم ناقص. تسمية للعرض بس؛ الحفظ غير متاح."
            } else if recov == Recoverability::Unrecoverable {
                "اسم قصير ناقص؛ _ بدل الحرف الأول، والاسم الطويل مش معروف. الحفظ غير متاح."
            } else {
                "اسم قصير ناقص؛ _ بدل الحرف الأول، والاسم الطويل والمحتوى الأصلي مش مؤكدين."
            }
            .into(),
            payload,
        });
        if files.len() >= limit {
            break;
        }
    }

    let recoverable_count = files
        .iter()
        .filter(|f| f.recoverability == Recoverability::Recoverable)
        .count();
    Ok(UndeleteScanReport {
        drive_letter: drive_letter.to_ascii_uppercase(),
        scan_source: ScanSource::QuickMft,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        records_or_clusters_scanned: entries_scanned,
        recoverable_count,
        partial_count: 0,
        unrecoverable_count: files.len().saturating_sub(recoverable_count),
        files,
        scope_note_ar:
            "فحص FAT32 محدود بأول كلاستر من الدليل الجذري؛ قراءة فقط، اكتمال الفحص مش مؤكد.".into(),
    })
}

// NameLength counts UTF-16 code units. The required filename secondaries
// immediately follow the stream and must cover exactly the declared name;
// trailing deleted benign secondaries may exist but are not name evidence.
// No checksum, upcase-table hash or historical ownership proof is provided.
fn observed_exfat_name(secondaries: &[&[u8]], name_len: usize) -> Option<String> {
    if !(1..=255).contains(&name_len) {
        return None;
    }
    let count = name_len.div_ceil(15);
    let names = secondaries.get(..count)?;
    let following = secondaries.get(count..)?;
    if names.iter().any(|entry| entry[0] != 0x41)
        || following.iter().any(|entry| entry[0] & 0xE0 != 0x60)
    {
        return None;
    }
    let mut words = Vec::with_capacity(count * 15);
    for entry in names {
        for p in 0..15 {
            let off = 2 + p * 2;
            words.push(u16::from_le_bytes([entry[off], entry[off + 1]]));
        }
    }
    words.truncate(name_len);
    let name = String::from_utf16(&words).ok()?;
    if name == "."
        || name == ".."
        || name.chars().any(|ch| {
            ch <= '\u{1f}' || matches!(ch, '"' | '*' | '/' | ':' | '<' | '>' | '?' | '\\' | '|')
        })
    {
        return None;
    }
    Some(name)
}

/// Scans an in-memory or slice-backed exFAT volume for deleted directory entry sets (`0x05`/`0x40`/`0x41`).
pub fn scan_exfat_image(
    drive_letter: &str,
    volume: &[u8],
    limit: usize,
) -> Result<UndeleteScanReport, String> {
    let t0 = Instant::now();
    if volume.len() < 512 || &volume[3..11] != b"EXFAT   " {
        return Err("هذا القرص ليس بنظام ملفات exFAT صالح".into());
    }
    let cluster_heap_offset =
        u32::from_le_bytes([volume[88], volume[89], volume[90], volume[91]]) as u64;
    let root_cluster = u32::from_le_bytes([volume[96], volume[97], volume[98], volume[99]]) as u64;
    let bps_shift = volume[108] as u32;
    let spc_shift = volume[109] as u32;
    // exFAT 3.1.14–15: sector 512..4096 B and cluster at most 32 MiB.
    if !(9..=12).contains(&bps_shift)
        || spc_shift > 25 - bps_shift
        || cluster_heap_offset == 0
        || root_cluster < 2
    {
        return Err("ترويسة exFAT تالفة أو غير مدعومة؛ لم يُفحص الدليل الجذري.".into());
    }
    let bytes_per_sector = 1u64 << bps_shift;
    let sectors_per_cluster = 1u64 << spc_shift;
    let cluster_size = bytes_per_sector * sectors_per_cluster;

    let cluster_to_offset = |c: u64| -> Option<usize> {
        if c < 2 {
            return None;
        }
        let sec = cluster_heap_offset.checked_add((c - 2).checked_mul(sectors_per_cluster)?)?;
        let off = sec.checked_mul(bytes_per_sector)?;
        usize::try_from(off).ok()
    };

    let root_off = cluster_to_offset(root_cluster).ok_or_else(|| ROOT_RANGE_INVALID.to_owned())?;
    let root_bytes = complete_root_cluster(volume, root_off, cluster_size)?;
    let total_ents = root_bytes.len() / 32;
    let entries: Vec<&[u8]> = (0..total_ents)
        .map(|k| &root_bytes[k * 32..(k + 1) * 32])
        .collect();

    let mut files = Vec::new();
    let mut i = 0usize;
    while i < entries.len() {
        let ent = entries[i];
        if ent[0] == 0x00 {
            break;
        }
        // 0x05 = deleted File directory entry (0x85 with bit7 cleared)
        if ent[0] == 0x05 {
            let sec_count = ent[1] as usize;
            let file_attr = u16::from_le_bytes([ent[4], ent[5]]);
            let is_dir = (file_attr & 0x0010) != 0;
            if !is_dir && sec_count >= 2 && i + sec_count < entries.len() {
                let stream = entries[i + 1];
                if stream[0] == 0x40 {
                    let name_len = stream[3] as usize;
                    // Stream Extension: ValidDataLength is at offset 8;
                    // DataLength, the declared logical stream size, is at offset 24.
                    let valid_data_len = u64::from_le_bytes([
                        stream[8], stream[9], stream[10], stream[11], stream[12], stream[13],
                        stream[14], stream[15],
                    ]);
                    let data_len = u64::from_le_bytes([
                        stream[24], stream[25], stream[26], stream[27], stream[28], stream[29],
                        stream[30], stream[31],
                    ]);
                    let first_clus =
                        u32::from_le_bytes([stream[20], stream[21], stream[22], stream[23]]) as u64;
                    let observed = observed_exfat_name(&entries[i + 2..=i + sec_count], name_len);
                    let name_observed = observed.is_some();
                    let ext = observed
                        .as_deref()
                        .and_then(|name| std::path::Path::new(name).extension())
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let name = observed.unwrap_or_else(|| format!("exfat-entry-{i}"));

                    // A shorter initialized prefix is not a complete smaller file.
                    // Reject inconsistent or uninitialized lengths; do not invent
                    // data for the tail or trust a deleted multi-cluster marker.
                    let payload = if name_observed && valid_data_len == data_len {
                        complete_single_cluster_payload(
                            volume,
                            cluster_to_offset(first_clus),
                            data_len,
                            cluster_size,
                        )
                    } else {
                        PayloadLocation::Missing
                    };
                    let recov = if matches!(payload, PayloadLocation::Resident(_)) {
                        Recoverability::Recoverable
                    } else {
                        Recoverability::Unrecoverable
                    };
                    // Preserve the nonempty declared stream metadata even when its
                    // name cannot be admitted. No original name or payload is invented.
                    // Ordinary zero-length entries remain outside this fallback.
                    if data_len > 0 || valid_data_len > 0 {
                        files.push(DeletedFileEntry {
                            id: format!("exfat-{i}-{first_clus}"),
                            source_drive: drive_letter.to_ascii_uppercase(),
                            mft_record: Some(first_clus),
                            name,
                            original_path: None,
                            extension: ext.clone(),
                            category: classify_ext(&ext),
                            size_bytes: data_len,
                            modified_unix_secs: 0,
                            scan_source: ScanSource::QuickMft,
                            recoverability: recov,
                            total_clusters: data_len.div_ceil(cluster_size),
                            overwritten_clusters: 0,
                            note_ar: if !name_observed {
                                "اسم exFAT مش متاح؛ تسمية للعرض بس، الحفظ غير متاح."
                            } else if recov == Recoverability::Unrecoverable {
                                "اسم مقروء من سجل محذوف؛ الاسم الأصلي مش مؤكد. الحفظ غير متاح."
                            } else {
                                "اسم مقروء من سجل محذوف؛ الاسم والمحتوى الأصلي مش مؤكدين."
                            }
                            .into(),
                            payload,
                        });
                    }
                }
            }
            i += sec_count + 1;
            if files.len() >= limit {
                break;
            }
            continue;
        }
        i += 1;
    }

    let recoverable_count = files
        .iter()
        .filter(|f| f.recoverability == Recoverability::Recoverable)
        .count();
    Ok(UndeleteScanReport {
        drive_letter: drive_letter.to_ascii_uppercase(),
        scan_source: ScanSource::QuickMft,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        records_or_clusters_scanned: entries.len() as u64,
        recoverable_count,
        partial_count: 0,
        unrecoverable_count: files.len().saturating_sub(recoverable_count),
        files,
        scope_note_ar:
            "فحص exFAT محدود بأول كلاستر من الدليل الجذري؛ قراءة فقط، اكتمال الفحص مش مؤكد.".into(),
    })
}

fn classify_ext(ext: &str) -> String {
    match ext {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "cr2" | "cr3" | "tif" => {
            "Images".into()
        }
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "rtf" => {
            "Documents".into()
        }
        "mp4" | "mov" | "avi" | "mkv" | "wmv" => "Video".into(),
        "mp3" | "wav" | "flac" | "ogg" | "m4a" => "Audio".into(),
        "zip" | "rar" | "7z" | "gz" => "Archives".into(),
        _ => "Other".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_fat32(size: u32, first_cluster: u16, len: usize) -> Vec<u8> {
        let mut volume = vec![0u8; len];
        volume[11..13].copy_from_slice(&512u16.to_le_bytes());
        volume[13] = 1;
        volume[14..16].copy_from_slice(&1u16.to_le_bytes());
        volume[16] = 1;
        volume[36..40].copy_from_slice(&1u32.to_le_bytes());
        volume[44..48].copy_from_slice(&2u32.to_le_bytes());
        volume[82..90].copy_from_slice(b"FAT32   ");
        let root = 1024;
        volume[root] = 0xE5;
        volume[root + 1..root + 8].copy_from_slice(b"HOTO   ");
        volume[root + 8..root + 11].copy_from_slice(b"JPG");
        volume[root + 11] = 0x20;
        volume[root + 26..root + 28].copy_from_slice(&first_cluster.to_le_bytes());
        volume[root + 28..root + 32].copy_from_slice(&size.to_le_bytes());
        // Harmless marker bytes only. A contiguous reader could incorrectly
        // include the first byte of the adjacent cluster for a 513-byte row.
        let end = len.min(2048);
        volume[1536..end].fill(b'A');
        if len > 2048 {
            volume[2048] = b'N';
        }
        volume
    }

    #[test]
    fn fat32_multi_cluster_and_clipped_payloads_are_review_only() {
        for (size, first_cluster, len) in [
            (513u32, 3u16, 4096usize), // same-length contiguous neighbor would be included
            (12, 3, 1536 + 11),        // clipped one-cluster data
            (12, 1, 4096),             // invalid first cluster
            (12, 65535, 4096),         // beyond supplied slice
        ] {
            let volume = synthetic_fat32(size, first_cluster, len);
            let report = scan_fat32_image("E", &volume, 10).unwrap();
            assert_eq!(report.files.len(), 1);
            let entry = &report.files[0];
            assert_eq!(entry.size_bytes, u64::from(size));
            assert_eq!(entry.total_clusters, u64::from(size).div_ceil(512));
            assert_eq!(entry.payload, PayloadLocation::Missing);
            assert_eq!(entry.recoverability, Recoverability::Unrecoverable);
            assert_eq!(
                (
                    report.recoverable_count,
                    report.partial_count,
                    report.unrecoverable_count
                ),
                (0, 0, 1)
            );
        }

        // Existing one-cluster complete-slice heuristic remains a candidate,
        // not evidence that these marker bytes belong to the deleted file.
        let volume = synthetic_fat32(512, 3, 2048);
        let report = scan_fat32_image("E", &volume, 10).unwrap();
        assert_eq!(
            report.files[0].payload,
            PayloadLocation::Resident(vec![b'A'; 512])
        );
        assert_eq!(report.files[0].recoverability, Recoverability::Recoverable);
        assert_eq!(
            (report.recoverable_count, report.unrecoverable_count),
            (1, 0)
        );
    }

    fn synthetic_exfat(
        valid_data_len: u64,
        data_len: u64,
        flags: u8,
        first_cluster: u32,
        len: usize,
    ) -> Vec<u8> {
        let mut volume = vec![0u8; len];
        volume[3..11].copy_from_slice(b"EXFAT   ");
        volume[88..92].copy_from_slice(&2u32.to_le_bytes());
        volume[96..100].copy_from_slice(&2u32.to_le_bytes());
        volume[108] = 9;
        volume[109] = 0;
        let root = 1024;
        volume[root] = 0x05;
        volume[root + 1] = 2;
        let stream = root + 32;
        volume[stream] = 0x40;
        volume[stream + 1] = flags;
        volume[stream + 3] = 8;
        volume[stream + 8..stream + 16].copy_from_slice(&valid_data_len.to_le_bytes());
        volume[stream + 20..stream + 24].copy_from_slice(&first_cluster.to_le_bytes());
        volume[stream + 24..stream + 32].copy_from_slice(&data_len.to_le_bytes());
        volume[root + 64] = 0x41;
        for (idx, ch) in "note.pdf".encode_utf16().enumerate() {
            let off = root + 64 + 2 + idx * 2;
            volume[off..off + 2].copy_from_slice(&ch.to_le_bytes());
        }
        let end = len.min(2048);
        volume[1536..end].fill(b'X');
        if len > 2048 {
            volume[2048] = b'N';
        }
        volume
    }

    #[test]
    fn exfat_initialized_prefix_is_not_a_complete_shorter_file() {
        for (valid_data_len, data_len, flags, first_cluster, len) in [
            (7u64, 11u64, 1u8, 3u32, 4096usize), // initialized prefix only
            (0, 11, 1, 3, 4096),                 // no initialized contents
            (11, 7, 1, 3, 4096),                 // inconsistent stream lengths
            (11, 0, 1, 3, 4096),                 // malformed zero logical length
            (513, 513, 1, 3, 4096),              // missing allocation chain
            (513, 513, 3, 3, 4096),              // stale NoFatChain marker is not proof
            (11, 11, 1, 3, 1536 + 10),           // clipped initialized bytes
            (11, 11, 1, 1, 4096),                // invalid first cluster
            (u64::MAX, u64::MAX, 3, 3, 4096),    // oversized declaration, no allocation
        ] {
            let volume = synthetic_exfat(valid_data_len, data_len, flags, first_cluster, len);
            let report = scan_exfat_image("F", &volume, 10).unwrap();
            assert_eq!(report.files.len(), 1);
            let entry = &report.files[0];
            assert_eq!(entry.name, "note.pdf");
            assert_eq!(entry.size_bytes, data_len);
            assert_eq!(entry.total_clusters, data_len.div_ceil(512));
            assert_eq!(entry.payload, PayloadLocation::Missing);
            assert_eq!(entry.recoverability, Recoverability::Unrecoverable);
            assert_eq!(
                (
                    report.recoverable_count,
                    report.partial_count,
                    report.unrecoverable_count
                ),
                (0, 0, 1)
            );
        }

        // Matching initialized and logical lengths with a complete one-cluster
        // test slice retain the old heuristic, not a recovery guarantee.
        let volume = synthetic_exfat(11, 11, 1, 3, 1536 + 11);
        let report = scan_exfat_image("F", &volume, 10).unwrap();
        assert_eq!(report.files[0].size_bytes, 11);
        assert_eq!(
            report.files[0].payload,
            PayloadLocation::Resident(vec![b'X'; 11])
        );
        assert_eq!(report.files[0].recoverability, Recoverability::Recoverable);
        assert_eq!(
            (report.recoverable_count, report.unrecoverable_count),
            (1, 0)
        );
    }

    #[test]
    fn fat32_deleted_alias_does_not_claim_original_name_or_lfn() {
        let mut volume = synthetic_fat32(12, 3, 4096);
        let report = scan_fat32_image("E", &volume, 10).unwrap();
        let entry = &report.files[0];
        assert_eq!(entry.name, "_HOTO.jpg");
        assert_eq!(entry.extension, "jpg");
        assert!(
            entry.original_path.is_none(),
            "erased first byte is not an original path"
        );
        assert!(entry.note_ar.contains("الحرف الأول"));
        assert_eq!(entry.recoverability, Recoverability::Recoverable);

        // Deleted LFN metadata can exist beside a short alias. Its lost ordinal
        // and association are not reconstructed in this deliberately bounded scanner.
        volume.copy_within(1024..1056, 1056);
        volume[1024..1056].fill(0);
        volume[1024] = 0xE5;
        volume[1035] = 0x0F;
        for (off, word) in [1usize, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30]
            .into_iter()
            .zip("maybe-long-name".encode_utf16())
        {
            volume[1024 + off..1024 + off + 2].copy_from_slice(&word.to_le_bytes());
        }
        let report = scan_fat32_image("E", &volume, 10).unwrap();
        assert_eq!(report.files.len(), 1);
        let entry = &report.files[0];
        assert_eq!(entry.name, "_HOTO.jpg");
        assert!(entry.original_path.is_none());
        assert!(entry.note_ar.contains("الاسم الطويل"));
        assert_eq!(entry.id, "fat32-1-3");

        // 0x05 represents an active escaped leading byte, not the deletion marker.
        volume[1056] = 0x05;
        assert!(scan_fat32_image("E", &volume, 10).unwrap().files.is_empty());
    }

    #[test]
    fn fat32_unknown_oem_or_forbidden_short_bytes_are_review_only() {
        for (offset, bytes) in [
            (1usize, &[0x82][..]),  // OEM byte without known code page
            (1, &[0xC3, 0xA9][..]), // valid UTF-8 is still not proof of OEM decoding
            (2, b"/" as &[u8]),
            (2, b"\\" as &[u8]),
            (2, &[0x00][..]),
            (2, &[0x09][..]),
            (8, b"?" as &[u8]),
            (8, &[0xE9][..]),
        ] {
            let mut volume = synthetic_fat32(12, 3, 4096);
            volume[1024 + offset..1024 + offset + bytes.len()].copy_from_slice(bytes);
            let report = scan_fat32_image("E", &volume, 10).unwrap();
            let entry = &report.files[0];
            assert_eq!(entry.id, "fat32-0-3");
            assert_eq!(entry.name, "fat32-entry-0");
            assert!(entry.original_path.is_none());
            assert!(entry.extension.is_empty());
            assert_eq!(entry.category, "Other");
            assert_eq!(entry.size_bytes, 12);
            assert_eq!(entry.payload, PayloadLocation::Missing);
            assert_eq!(entry.recoverability, Recoverability::Unrecoverable);
            assert_eq!(
                (report.recoverable_count, report.unrecoverable_count),
                (0, 1)
            );
        }
    }

    #[test]
    fn fat32_no_surviving_name_bytes_is_only_metadata() {
        let mut volume = synthetic_fat32(12, 3, 4096);
        volume[1025..1032].fill(b' ');
        // One-character short name with a surviving extension; '_' remains an alias.
        let report = scan_fat32_image("E", &volume, 10).unwrap();
        assert_eq!(report.files[0].name, "_.jpg");
        assert!(report.files[0].original_path.is_none());
        assert_eq!(report.files[0].recoverability, Recoverability::Recoverable);

        // The erased character was all the name evidence; no fabricated output alias.
        volume[1032..1035].fill(b' ');
        let report = scan_fat32_image("E", &volume, 10).unwrap();
        assert_eq!(report.files.len(), 1);
        assert_eq!(report.files[0].name, "fat32-entry-0");
        assert!(report.files[0].original_path.is_none());
        assert_eq!(report.files[0].payload, PayloadLocation::Missing);
        assert_eq!(
            report.files[0].recoverability,
            Recoverability::Unrecoverable
        );
    }

    fn exfat_with_name_entries(name_len: u8, chunks: &[(u8, Vec<u16>)]) -> Vec<u8> {
        let mut volume = synthetic_exfat(11, 11, 1, 3, 4096);
        volume[1025] = (1 + chunks.len()) as u8;
        volume[1059] = name_len;
        volume[1088..1536].fill(0);
        for (idx, (kind, words)) in chunks.iter().enumerate() {
            assert!(words.len() <= 15);
            let offset = 1088 + idx * 32;
            volume[offset] = *kind;
            for (n, word) in words.iter().enumerate() {
                let p = offset + 2 + n * 2;
                volume[p..p + 2].copy_from_slice(&word.to_le_bytes());
            }
        }
        volume
    }

    #[test]
    fn exfat_residual_name_is_exact_utf16_observation_not_original_path() {
        for name in [
            "note.pdf",
            "تقرير-تجربة-ملف.txt",
            "abcdefghijklmn😀.png",
            "literal-\u{fffd}.txt",
        ] {
            let utf16: Vec<_> = name.encode_utf16().collect();
            let chunks: Vec<_> = utf16.chunks(15).map(|part| (0x41, part.to_vec())).collect();
            let volume = exfat_with_name_entries(utf16.len() as u8, &chunks);
            let report = scan_exfat_image("F", &volume, 10).unwrap();
            assert_eq!(report.files.len(), 1);
            let entry = &report.files[0];
            assert_eq!(entry.name, name);
            assert!(
                entry.original_path.is_none(),
                "readable deleted name is not a verified original path"
            );
            assert!(entry.note_ar.contains("سجل محذوف"));
            assert_eq!(entry.size_bytes, 11);
            assert_eq!(entry.recoverability, Recoverability::Recoverable);
        }
        // A trailing benign deleted secondary need not be interpreted as a name.
        let words: Vec<_> = "note.pdf".encode_utf16().collect();
        let volume = exfat_with_name_entries(8, &[(0x41, words), (0x60, vec![])]);
        let report = scan_exfat_image("F", &volume, 10).unwrap();
        assert_eq!(report.files[0].name, "note.pdf");
        assert!(report.files[0].original_path.is_none());
        assert_eq!(report.files[0].recoverability, Recoverability::Recoverable);
    }

    #[test]
    fn exfat_missing_ambiguous_or_invalid_name_stays_review_only() {
        let short: Vec<_> = "note.pdf".encode_utf16().collect();
        let cases = vec![
            (0u8, vec![(0x41, short.clone())]),
            (16, vec![(0x41, vec![u16::from(b'a'); 15])]),
            (255, vec![(0x41, short.clone())]),
            (8, vec![(0xC1, short.clone())]), // active not deleted
            (8, vec![(0x60, vec![]), (0x41, short.clone())]), // not consecutive after stream
            (8, vec![(0x41, short.clone()), (0x41, short.clone())]), // extra name entry
            (8, vec![(0x41, short.clone()), (0x40, vec![])]), // second critical stream
            (2, vec![(0x41, vec![u16::from(b'a'), 0xD800])]), // isolated high surrogate
            (1, vec![(0x41, vec![0xDC00])]),  // isolated low surrogate
            (3, vec![(0x41, vec![u16::from(b'a'), 0, u16::from(b'b')])]),
            (3, vec![(0x41, "a/b".encode_utf16().collect())]),
            (3, vec![(0x41, "a\\b".encode_utf16().collect())]),
            (3, vec![(0x41, "a:b".encode_utf16().collect())]),
            (2, vec![(0x41, "..".encode_utf16().collect())]),
            (1, vec![(0x41, ".".encode_utf16().collect())]),
        ];
        for (name_len, chunks) in cases {
            let volume = exfat_with_name_entries(name_len, &chunks);
            let report = scan_exfat_image("F", &volume, 10).unwrap();
            assert_eq!(
                report.files.len(),
                1,
                "retain only observed stream metadata"
            );
            let entry = &report.files[0];
            assert_eq!(entry.id, "exfat-0-3");
            assert_eq!(entry.name, "exfat-entry-0");
            assert!(entry.original_path.is_none());
            assert!(entry.extension.is_empty());
            assert_eq!(entry.size_bytes, 11);
            assert_eq!(entry.payload, PayloadLocation::Missing);
            assert_eq!(entry.recoverability, Recoverability::Unrecoverable);
            assert_eq!(
                (report.recoverable_count, report.unrecoverable_count),
                (0, 1)
            );
        }
    }

    // Boot-only synthetic prefix. This exercises bounds admission, not an
    // on-disk fixture or live scan. The root begins at byte 1024 and is 512 B.
    fn root_prefix_for_bounds(exfat: bool, len: usize) -> Vec<u8> {
        let mut volume = vec![0u8; len];
        if exfat {
            volume[3..11].copy_from_slice(b"EXFAT   ");
            volume[88..92].copy_from_slice(&2u32.to_le_bytes());
            volume[96..100].copy_from_slice(&2u32.to_le_bytes());
            volume[108] = 9;
            volume[109] = 0;
        } else {
            volume[11..13].copy_from_slice(&512u16.to_le_bytes());
            volume[13] = 1;
            volume[14..16].copy_from_slice(&1u16.to_le_bytes());
            volume[16] = 1;
            volume[36..40].copy_from_slice(&1u32.to_le_bytes());
            volume[44..48].copy_from_slice(&2u32.to_le_bytes());
            volume[82..90].copy_from_slice(b"FAT32   ");
        }
        volume
    }

    #[test]
    fn fat32_root_beyond_read_prefix_is_error_not_panic() {
        let volume = root_prefix_for_bounds(false, 512);
        let result = std::panic::catch_unwind(|| scan_fat32_image("X", &volume, 10));
        assert!(
            matches!(result, Ok(Err(_))),
            "FAT32 root outside prefix must return Error"
        );
    }

    #[test]
    fn fat32_partial_root_cluster_is_error_not_empty_success() {
        for len in [1024usize, 1056, 1535] {
            let volume = root_prefix_for_bounds(false, len);
            let result = std::panic::catch_unwind(|| scan_fat32_image("X", &volume, 10));
            assert!(
                matches!(result, Ok(Err(_))),
                "FAT32 incomplete root must return Error"
            );
        }
    }

    #[test]
    fn exfat_root_beyond_read_prefix_is_error_not_panic() {
        let volume = root_prefix_for_bounds(true, 512);
        let result = std::panic::catch_unwind(|| scan_exfat_image("X", &volume, 10));
        assert!(
            matches!(result, Ok(Err(_))),
            "exFAT root outside prefix must return Error"
        );
    }

    #[test]
    fn exfat_partial_root_cluster_is_error_not_empty_success() {
        for len in [1024usize, 1056, 1535] {
            let volume = root_prefix_for_bounds(true, len);
            let result = std::panic::catch_unwind(|| scan_exfat_image("X", &volume, 10));
            assert!(
                matches!(result, Ok(Err(_))),
                "exFAT incomplete root must return Error"
            );
        }
    }

    #[test]
    fn fat32_malformed_or_extreme_geometry_refuses_scan() {
        for (bps, spc, reserved, fats, fat_size, root) in [
            (1u16, 1u8, 1u16, 1u8, 1u32, 2u32),
            (512, 3, 1, 1, 1, 2), // cluster sectors not power-of-two
            (512, 1, 0, 1, 1, 2),
            (512, 1, 1, 0, 1, 2),
            (512, 1, 1, 1, 0, 2),
            (512, 1, 1, 1, 1, 1),
            (4096, 128, u16::MAX, u8::MAX, u32::MAX, u32::MAX),
        ] {
            let mut volume = root_prefix_for_bounds(false, 4096);
            volume[11..13].copy_from_slice(&bps.to_le_bytes());
            volume[13] = spc;
            volume[14..16].copy_from_slice(&reserved.to_le_bytes());
            volume[16] = fats;
            volume[36..40].copy_from_slice(&fat_size.to_le_bytes());
            volume[44..48].copy_from_slice(&root.to_le_bytes());
            let result = std::panic::catch_unwind(|| scan_fat32_image("X", &volume, 10));
            assert!(
                matches!(result, Ok(Err(_))),
                "FAT32 unsupported geometry must return Error"
            );
        }
    }

    #[test]
    fn exfat_malformed_or_extreme_geometry_refuses_scan() {
        for (heap, bps_shift, spc_shift, root) in [
            (2u32, 0u8, 0u8, 2u32),
            (2, 13, 0, 2),
            (2, 12, 14, 2), // combined shift exceeds documented 32 MiB maximum
            (0, 9, 0, 2),
            (2, 9, 0, 1),
            (u32::MAX, 12, 13, u32::MAX),
            (2, u8::MAX, u8::MAX, 2),
        ] {
            let mut volume = root_prefix_for_bounds(true, 4096);
            volume[88..92].copy_from_slice(&heap.to_le_bytes());
            volume[96..100].copy_from_slice(&root.to_le_bytes());
            volume[108] = bps_shift;
            volume[109] = spc_shift;
            let result = std::panic::catch_unwind(|| scan_exfat_image("X", &volume, 10));
            assert!(
                matches!(result, Ok(Err(_))),
                "exFAT unsupported geometry must return Error"
            );
        }
    }

    #[test]
    fn complete_first_root_cluster_remains_valid_bounded_observation() {
        for exfat in [false, true] {
            let volume = root_prefix_for_bounds(exfat, 1536);
            let report = if exfat {
                scan_exfat_image("X", &volume, 10)
            } else {
                scan_fat32_image("X", &volume, 10)
            }
            .unwrap();
            assert!(report.files.is_empty());
            assert_eq!(
                (report.recoverable_count, report.unrecoverable_count),
                (0, 0)
            );
            assert!(report.scope_note_ar.contains("أول كلاستر"));
            assert!(report.scope_note_ar.contains("اكتمال الفحص مش مؤكد"));
            // Empty bounded observation is not full filesystem completeness.
        }
    }

    #[test]
    fn root_cluster_range_uses_checked_length_end_and_full_slice() {
        let volume = root_prefix_for_bounds(false, 1536);
        assert_eq!(
            complete_root_cluster(&volume, 1024, 512).unwrap().len(),
            512
        );
        for (start, size) in [
            (usize::MAX - 255, 512u64),
            (1024, 0),
            (1024, 31),
            (1024, 33),
            (1024, u64::MAX - 31),
        ] {
            assert_eq!(
                complete_root_cluster(&volume, start, size).unwrap_err(),
                ROOT_RANGE_INVALID
            );
        }
        for (start, size) in [(1536usize, 512u64), (1537, 512), (1024, 1024)] {
            assert_eq!(
                complete_root_cluster(&volume, start, size).unwrap_err(),
                ROOT_PREFIX_INCOMPLETE
            );
        }
    }


    const FIXTURE_SMALL_BYTES: &[u8] = b"FADDA-RECOVERY-ASCII-V1\n";
    const FIXTURE_SMALL_SHA: &str =
        "6b0b47b3633a81c48df52f9b7ed00f07b82386cac607ef100239357f2d279220";
    const FIXTURE_NEGATIVE_BYTES: &[u8] = b"FADDA-RECOVERY-NEGATIVE-NOT-DELETED-V1\n";
    const FIXTURE_NEGATIVE_SHA: &str =
        "ddeb278275163054e0360b9bdb41f9316859b5b75b001b84ba388480eabb6b12";

    // Exact planned synthetic leaf bytes and cluster sizes, not a real volume.
    // Both layouts contain a single deleted entry and a distinct retained ordinary
    // control. No filesystem, raw reader, recovery writer or actual CLI is used.
    fn planned_small_fixture(exfat: bool, flags: u8) -> (Vec<u8>, usize, usize) {
        let cluster = if exfat { 4096 } else { 2048 };
        let root = 1024;
        let target = root + cluster;
        let negative = target + cluster;
        let mut vol = vec![0u8; root + cluster * 3];
        if exfat {
            vol[3..11].copy_from_slice(b"EXFAT   ");
            vol[88..92].copy_from_slice(&2u32.to_le_bytes());
            vol[96..100].copy_from_slice(&2u32.to_le_bytes());
            vol[108] = 9; // 512-byte sector
            vol[109] = 3; // eight sectors per cluster
            for (off, deleted, name, first, size) in [
                (root, true, "تقرير.txt", 3u32, FIXTURE_SMALL_BYTES.len()),
                (root + 96, false, "KEEP.DAT", 4u32, FIXTURE_NEGATIVE_BYTES.len()),
            ] {
                vol[off] = if deleted { 0x05 } else { 0x85 };
                vol[off + 1] = 2;
                vol[off + 4..off + 6].copy_from_slice(&0x20u16.to_le_bytes());
                let stream = off + 32;
                vol[stream] = if deleted { 0x40 } else { 0xc0 };
                vol[stream + 1] = flags;
                vol[stream + 3] = name.encode_utf16().count() as u8;
                vol[stream + 8..stream + 16].copy_from_slice(&(size as u64).to_le_bytes());
                vol[stream + 20..stream + 24].copy_from_slice(&first.to_le_bytes());
                vol[stream + 24..stream + 32].copy_from_slice(&(size as u64).to_le_bytes());
                vol[off + 64] = if deleted { 0x41 } else { 0xc1 };
                for (i, c) in name.encode_utf16().enumerate() {
                    let p = off + 66 + i * 2;
                    vol[p..p + 2].copy_from_slice(&c.to_le_bytes());
                }
            }
        } else {
            vol[82..90].copy_from_slice(b"FAT32   ");
            vol[11..13].copy_from_slice(&512u16.to_le_bytes());
            vol[13] = 4; // four sectors per cluster
            vol[14..16].copy_from_slice(&1u16.to_le_bytes());
            vol[16] = 1;
            vol[36..40].copy_from_slice(&1u32.to_le_bytes());
            vol[44..48].copy_from_slice(&2u32.to_le_bytes());
            let live = root + 32;
            vol[root..root + 11].copy_from_slice(b"DROP    TXT");
            vol[root] = 0xe5; // only the surviving suffix is known
            vol[root + 11] = 0x20;
            vol[root + 26..root + 28].copy_from_slice(&3u16.to_le_bytes());
            vol[root + 28..root + 32]
                .copy_from_slice(&(FIXTURE_SMALL_BYTES.len() as u32).to_le_bytes());
            vol[live..live + 11].copy_from_slice(b"KEEP    DAT");
            vol[live + 11] = 0x20;
            vol[live + 26..live + 28].copy_from_slice(&4u16.to_le_bytes());
            vol[live + 28..live + 32]
                .copy_from_slice(&(FIXTURE_NEGATIVE_BYTES.len() as u32).to_le_bytes());
        }
        vol[target..target + FIXTURE_SMALL_BYTES.len()].copy_from_slice(FIXTURE_SMALL_BYTES);
        vol[negative..negative + FIXTURE_NEGATIVE_BYTES.len()]
            .copy_from_slice(FIXTURE_NEGATIVE_BYTES);
        (vol, root, target)
    }

    fn planned_small_report(exfat: bool, vol: &[u8]) -> UndeleteScanReport {
        if exfat {
            scan_exfat_image("X", vol, 200).unwrap()
        } else {
            scan_fat32_image("X", vol, 200).unwrap()
        }
    }

    #[test]
    fn planned_single_cluster_known_fixture_is_review_candidate_only() {
        use std::path::Path;

        assert_eq!(FIXTURE_SMALL_BYTES.len(), 24);
        assert_eq!(fadda_core::crypto::sha256_hex(FIXTURE_SMALL_BYTES), FIXTURE_SMALL_SHA);
        assert_eq!(FIXTURE_NEGATIVE_BYTES.len(), 39);
        assert_eq!(fadda_core::crypto::sha256_hex(FIXTURE_NEGATIVE_BYTES), FIXTURE_NEGATIVE_SHA);

        for (exfat, flags, expected_id, expected_name) in [
            (false, 0, "fat32-0-3", "_ROP.txt"),
            (true, 1, "exfat-0-3", "تقرير.txt"),
            (true, 3, "exfat-0-3", "تقرير.txt"),
        ] {
            let (vol, _, _) = planned_small_fixture(exfat, flags);
            let report = planned_small_report(exfat, &vol);
            assert_eq!((report.recoverable_count, report.partial_count, report.unrecoverable_count), (1, 0, 0));
            assert_eq!(report.files.len(), 1, "retained negative must not enter deleted rows");
            let entry = &report.files[0];
            assert_eq!(entry.id, expected_id);
            assert_eq!(entry.name, expected_name);
            assert_eq!(entry.original_path, None);
            assert_eq!(entry.source_drive, "X");
            assert_eq!(entry.size_bytes, 24);
            assert_eq!(entry.total_clusters, 1);
            assert_eq!(entry.recoverability, Recoverability::Recoverable);
            assert_eq!(entry.payload, PayloadLocation::Resident(FIXTURE_SMALL_BYTES.to_vec()));
            assert_eq!(entry.mft_record, Some(3));
            assert!(crate::supported_recovery_leaf(&entry.name));
            assert!(report.scope_note_ar.contains("أول كلاستر"));

            // Test only the actual high-level admission callback; no writer,
            // volume reader, dispatcher, or recovery operation is invoked.
            let dest = Path::new(r"G:\FaddaRecoveryOutput");
            let mut admitted = 0;
            crate::with_recovery_admission(entry, dest, |candidate, destination| {
                admitted += 1;
                assert!(std::ptr::eq(candidate, entry));
                assert_eq!(destination, dest);
                Ok(())
            }).unwrap();
            assert_eq!(admitted, 1);
        }
    }

    #[test]
    fn planned_small_fixture_refuses_malformed_or_clipped_metadata_and_needs_hash() {
        use std::path::Path;

        for exfat in [false, true] {
            for fault in ["multi-cluster", "invalid-cluster", "clipped", "invalid-name", "short-initialized"] {
                if !exfat && fault == "short-initialized" {
                    continue;
                }
                let (mut vol, root, target) = planned_small_fixture(exfat, 1);
                let cluster = if exfat { 4096u64 } else { 2048u64 };
                match (exfat, fault) {
                    (false, "multi-cluster") => vol[root + 28..root + 32]
                        .copy_from_slice(&(cluster as u32 + 1).to_le_bytes()),
                    (true, "multi-cluster") => {
                        vol[root + 40..root + 48].copy_from_slice(&(cluster + 1).to_le_bytes());
                        vol[root + 56..root + 64].copy_from_slice(&(cluster + 1).to_le_bytes());
                    }
                    (false, "invalid-cluster") => vol[root + 26..root + 28]
                        .copy_from_slice(&1u16.to_le_bytes()),
                    (true, "invalid-cluster") => vol[root + 52..root + 56]
                        .copy_from_slice(&1u32.to_le_bytes()),
                    (_, "clipped") => vol.truncate(target + FIXTURE_SMALL_BYTES.len() - 1),
                    (false, "invalid-name") => vol[root + 1] = 0x80,
                    (true, "invalid-name") => vol[root + 66..root + 68]
                        .copy_from_slice(&0xd800u16.to_le_bytes()),
                    (true, "short-initialized") => vol[root + 40..root + 48]
                        .copy_from_slice(&23u64.to_le_bytes()),
                    _ => unreachable!(),
                }
                let report = planned_small_report(exfat, &vol);
                assert_eq!(report.files.len(), 1);
                let entry = &report.files[0];
                assert_eq!(entry.payload, PayloadLocation::Missing, "{fault}");
                assert_eq!(entry.recoverability, Recoverability::Unrecoverable, "{fault}");
                let mut admitted = 0;
                let refusal = crate::with_recovery_admission(entry, Path::new(r"G:\FaddaRecoveryOutput"), |_, _| {
                    admitted += 1;
                    Ok(())
                });
                assert!(refusal.is_err(), "{fault}");
                assert_eq!(admitted, 0, "{fault}");
            }

            // A pure equal-length different marker still looks plausible to
            // this parser. This is why any *known fixture* must independently
            // confirm its exact hash before save. Not an overwritten-disk
            // experiment; no writer/admission is invoked for this control.
            let (mut vol, _, target) = planned_small_fixture(exfat, 1);
            vol[target..target + FIXTURE_SMALL_BYTES.len()].fill(b'N');
            let report = planned_small_report(exfat, &vol);
            let entry = &report.files[0];
            assert_eq!(entry.recoverability, Recoverability::Recoverable);
            if let PayloadLocation::Resident(bytes) = &entry.payload {
                assert_eq!(bytes.len(), 24);
                assert_ne!(fadda_core::crypto::sha256_hex(bytes), FIXTURE_SMALL_SHA);
            } else {
                panic!("expected heuristic data slice in inert negative control");
            }
        }
    }

    #[test]
    fn parses_synthetic_fat32_and_exfat_deleted_files() {
        // Synthetic FAT32: 512 B/sector, 1 sec/cluster, 1 reserved, 1 FAT of 1 sector, root=2
        let mut fat32 = vec![0u8; 4096];
        fat32[11..13].copy_from_slice(&512u16.to_le_bytes());
        fat32[13] = 1;
        fat32[14..16].copy_from_slice(&1u16.to_le_bytes());
        fat32[16] = 1;
        fat32[36..40].copy_from_slice(&1u32.to_le_bytes());
        fat32[44..48].copy_from_slice(&2u32.to_le_bytes());
        fat32[82..90].copy_from_slice(b"FAT32   ");
        assert_eq!(
            detect_filesystem_from_boot_sector(&fat32),
            VolumeFilesystem::Fat32
        );

        // Root dir at sector 2 (offset 1024): deleted file "PHOTO   JPG" at cluster 3, size 12
        let root_off = 1024;
        fat32[root_off] = 0xE5;
        fat32[root_off + 1..root_off + 8].copy_from_slice(b"HOTO   ");
        fat32[root_off + 8..root_off + 11].copy_from_slice(b"JPG");
        fat32[root_off + 11] = 0x20;
        fat32[root_off + 26..root_off + 28].copy_from_slice(&3u16.to_le_bytes());
        fat32[root_off + 28..root_off + 32].copy_from_slice(&12u32.to_le_bytes());
        fat32[1536..1548].copy_from_slice(b"FAT32_BYTES!");

        let rep = scan_fat32_image("E", &fat32, 100).unwrap();
        assert_eq!(rep.files.len(), 1);
        assert_eq!(rep.files[0].extension, "jpg");
        assert_eq!(
            rep.files[0].payload,
            PayloadLocation::Resident(b"FAT32_BYTES!".to_vec())
        );

        // Synthetic exFAT: 512 B/sec (shift 9), 1 sec/clus (shift 0), heap at sector 2, root=2
        let mut exfat = vec![0u8; 4096];
        exfat[3..11].copy_from_slice(b"EXFAT   ");
        exfat[88..92].copy_from_slice(&2u32.to_le_bytes());
        exfat[96..100].copy_from_slice(&2u32.to_le_bytes());
        exfat[108] = 9;
        exfat[109] = 0;
        assert_eq!(
            detect_filesystem_from_boot_sector(&exfat),
            VolumeFilesystem::ExFat
        );

        let ro = 1024;
        // 0x05 deleted file entry, 2 secondary entries
        exfat[ro] = 0x05;
        exfat[ro + 1] = 2;
        // 0x40 deleted stream entry: name_len=8, both lengths=11, first_cluster=3
        exfat[ro + 32] = 0x40;
        exfat[ro + 32 + 3] = 8;
        exfat[ro + 32 + 8..ro + 32 + 16].copy_from_slice(&11u64.to_le_bytes());
        exfat[ro + 32 + 20..ro + 32 + 24].copy_from_slice(&3u32.to_le_bytes());
        exfat[ro + 32 + 24..ro + 32 + 32].copy_from_slice(&11u64.to_le_bytes());
        // 0x41 deleted filename: "note.pdf"
        exfat[ro + 64] = 0x41;
        for (idx, ch) in "note.pdf".encode_utf16().enumerate() {
            let p = ro + 64 + 2 + idx * 2;
            exfat[p..p + 2].copy_from_slice(&ch.to_le_bytes());
        }
        exfat[1536..1547].copy_from_slice(b"%PDF-exFAT!");

        let exrep = scan_exfat_image("F", &exfat, 100).unwrap();
        assert_eq!(exrep.files.len(), 1);
        assert_eq!(exrep.files[0].name, "note.pdf");
        assert_eq!(
            exrep.files[0].payload,
            PayloadLocation::Resident(b"%PDF-exFAT!".to_vec())
        );
    }
}
