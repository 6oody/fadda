//! Strict, read-only MFT slot census. No file names, content, index/cache, or cleanup decisions.
//!
//! Use an authoritative VCN map and pinned source handle. This module validates the
//! supplied geometry/ranges but cannot establish that they came from the prepared
//! volume. The Windows adapter must verify volume identity before/after the scan,
//! never pass guessed or truncated extents, and report metadata fallback explicitly.

#[cfg(all(test, windows))]
mod handle_probe;
pub mod retrieval;

use std::io;

pub const MAX_CHUNK_BYTES: usize = 1024 * 1024;
pub const MAX_EXTENTS: usize = 4096;
const ROOT_RECORD: u64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub bytes_per_sector: usize,
    pub bytes_per_cluster: usize,
    pub bytes_per_record: usize,
    pub volume_clusters: u64,
    /// Valid MFT bytes, not the allocated run capacity.
    pub valid_mft_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extent {
    pub vcn: u64,
    /// None means a sparse or unmapped run, which this fast path does not accept.
    pub lcn: Option<u64>,
    pub clusters: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PlanError {
    UnsupportedGeometry,
    InvalidMftLength,
    TooManyExtents,
    LogicalGapOrOverlap,
    SparseOrInvalidPhysicalExtent,
    PhysicalOverlap,
    IncompleteExtentMap,
}

/// Validated, bounded plan. The input vector must come from the complete kernel map.
#[derive(Debug, PartialEq, Eq)]
pub struct CensusPlan {
    geometry: Geometry,
    extents: Vec<Extent>,
}

impl CensusPlan {
    pub fn new(geometry: Geometry, extents: Vec<Extent>) -> Result<Self, PlanError> {
        let Geometry {
            bytes_per_sector: sector,
            bytes_per_cluster: cluster,
            bytes_per_record: record,
            volume_clusters,
            valid_mft_bytes,
        } = geometry;
        // Conservative initial subset: every record fits within a cluster, and both
        // records and read requests are sector-aligned. Odd layouts need fallback.
        if sector < 512
            || sector > record
            || record > MAX_CHUNK_BYTES
            || !sector.is_power_of_two()
            || !record.is_power_of_two()
            || !cluster.is_power_of_two()
            || cluster < record
            || volume_clusters == 0
        {
            return Err(PlanError::UnsupportedGeometry);
        }
        let volume_bytes = volume_clusters
            .checked_mul(cluster as u64)
            .filter(|&size| size <= i64::MAX as u64)
            .ok_or(PlanError::UnsupportedGeometry)?;
        if !valid_mft_bytes.is_multiple_of(record as u64)
            || valid_mft_bytes > volume_bytes
            || valid_mft_bytes / record as u64 <= ROOT_RECORD
        {
            return Err(PlanError::InvalidMftLength);
        }
        if extents.len() > MAX_EXTENTS {
            return Err(PlanError::TooManyExtents);
        }
        let mut next_vcn = 0u64;
        let mut physical = Vec::with_capacity(extents.len());
        for extent in &extents {
            if extent.vcn != next_vcn || extent.clusters == 0 {
                return Err(PlanError::LogicalGapOrOverlap);
            }
            next_vcn = next_vcn
                .checked_add(extent.clusters)
                .ok_or(PlanError::LogicalGapOrOverlap)?;
            let lcn = extent.lcn.ok_or(PlanError::SparseOrInvalidPhysicalExtent)?;
            let end = lcn
                .checked_add(extent.clusters)
                .filter(|&end| end <= volume_clusters)
                .ok_or(PlanError::SparseOrInvalidPhysicalExtent)?;
            physical.push((lcn, end));
        }
        if next_vcn < valid_mft_bytes.div_ceil(cluster as u64) {
            return Err(PlanError::IncompleteExtentMap);
        }
        physical.sort_unstable();
        if physical.windows(2).any(|pair| pair[0].1 > pair[1].0) {
            return Err(PlanError::PhysicalOverlap);
        }
        Ok(Self { geometry, extents })
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SlotCensus {
    pub expected_slots: u64,
    pub visited_slots: u64,
    /// Base record slots, including NTFS metadata. Not a browsable file count.
    pub base_file_slots: u64,
    pub base_directory_slots: u64,
    pub extension_slots: u64,
    pub unused_slots: u64,
    pub invalid_slots: u64,
    pub directory_root_seen: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PartialReason {
    ShortRead,
    Io(io::ErrorKind),
    InvalidSlots,
    MissingRoot,
    MissingSlots,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CensusOutcome {
    /// All supplied slots verified as headers; not an atomic filesystem snapshot.
    Complete(SlotCensus),
    Partial(SlotCensus, PartialReason),
    /// No terminal report is usable. A caller must not start a fallback on cancel.
    Interrupted,
}

#[derive(Clone, Copy)]
enum Slot {
    BaseFile,
    BaseDirectory,
    Extension,
    Unused,
    Invalid,
}

fn classify_header(bytes: &[u8], sector: usize) -> Slot {
    if &bytes[..4] != b"FILE" {
        return Slot::Invalid;
    }
    let usa_start = usize::from(u16::from_le_bytes([bytes[4], bytes[5]]));
    let usa_count = usize::from(u16::from_le_bytes([bytes[6], bytes[7]]));
    let usa_end = usa_start + usa_count * 2;
    let first_attr = usize::from(u16::from_le_bytes([bytes[20], bytes[21]]));
    // Validate the complete fixup array, including sector signatures even when the
    // sequence value is zero. No decoding of attributes or names is needed.
    if usa_start < 42
        || !usa_start.is_multiple_of(2)
        || usa_count != bytes.len() / sector + 1
        || usa_end > sector - 2
        || first_attr < usa_end
        || first_attr >= bytes.len()
        || !first_attr.is_multiple_of(8)
    {
        return Slot::Invalid;
    }
    let signature = &bytes[usa_start..usa_start + 2];
    if bytes
        .chunks_exact(sector)
        .any(|part| &part[sector - 2..] != signature)
    {
        return Slot::Invalid;
    }

    let flags = u16::from_le_bytes([bytes[22], bytes[23]]);
    if flags & 1 == 0 {
        Slot::Unused
    } else if bytes[32..40] != [0; 8] {
        Slot::Extension
    } else if flags & 2 != 0 {
        Slot::BaseDirectory
    } else {
        Slot::BaseFile
    }
}

/// Read slots in logical order using one reusable buffer of at most 1 MiB.
/// Reads are synchronous: cancellation is observed around each read and chunk,
/// not during an in-flight system call. The caller should run one volume at a time.
pub fn scan_census(
    plan: &CensusPlan,
    mut read_at: impl FnMut(u64, &mut [u8]) -> io::Result<usize>,
    mut cancelled: impl FnMut() -> bool,
    mut progress: impl FnMut(&SlotCensus),
) -> CensusOutcome {
    if cancelled() {
        return CensusOutcome::Interrupted;
    }
    let Geometry {
        bytes_per_sector,
        bytes_per_cluster,
        bytes_per_record,
        valid_mft_bytes,
        ..
    } = plan.geometry;
    let cluster = bytes_per_cluster as u64;
    let max_chunk = (MAX_CHUNK_BYTES / bytes_per_record) * bytes_per_record;
    let mut buffer = vec![0u8; (max_chunk as u64).min(valid_mft_bytes) as usize];
    let mut remaining = valid_mft_bytes;
    let mut counts = SlotCensus {
        expected_slots: valid_mft_bytes / bytes_per_record as u64,
        ..SlotCensus::default()
    };
    for extent in &plan.extents {
        if remaining == 0 {
            break;
        }
        // Constructor proved all extents are mapped and bounded by volume_bytes.
        let mut offset = extent.lcn.expect("validated mapped extent") * cluster;
        let mut in_extent = (extent.clusters * cluster).min(remaining);
        while in_extent > 0 {
            if cancelled() {
                return CensusOutcome::Interrupted;
            }
            let len = in_extent.min(max_chunk as u64) as usize;
            let chunk = &mut buffer[..len];
            let read = read_at(offset, chunk);
            if cancelled() {
                return CensusOutcome::Interrupted;
            }
            match read {
                Ok(n) if n == len => {}
                Ok(_) => return CensusOutcome::Partial(counts, PartialReason::ShortRead),
                Err(e) => return CensusOutcome::Partial(counts, PartialReason::Io(e.kind())),
            }
            for record in chunk.chunks_exact(bytes_per_record) {
                match classify_header(record, bytes_per_sector) {
                    Slot::BaseFile => counts.base_file_slots += 1,
                    Slot::BaseDirectory => {
                        counts.base_directory_slots += 1;
                        counts.directory_root_seen |= counts.visited_slots == ROOT_RECORD;
                    }
                    Slot::Extension => counts.extension_slots += 1,
                    Slot::Unused => counts.unused_slots += 1,
                    Slot::Invalid => counts.invalid_slots += 1,
                }
                counts.visited_slots += 1;
            }
            offset += len as u64;
            in_extent -= len as u64;
            remaining -= len as u64;
            progress(&counts);
        }
    }
    if cancelled() {
        CensusOutcome::Interrupted
    } else if counts.visited_slots != counts.expected_slots {
        CensusOutcome::Partial(counts, PartialReason::MissingSlots)
    } else if counts.invalid_slots != 0 {
        CensusOutcome::Partial(counts, PartialReason::InvalidSlots)
    } else if !counts.directory_root_seen {
        CensusOutcome::Partial(counts, PartialReason::MissingRoot)
    } else {
        CensusOutcome::Complete(counts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const GEOMETRY: Geometry = Geometry {
        bytes_per_sector: 512,
        bytes_per_cluster: 4096,
        bytes_per_record: 1024,
        volume_clusters: 16,
        valid_mft_bytes: 8192,
    };

    fn extent(vcn: u64, lcn: u64) -> Extent {
        Extent {
            vcn,
            lcn: Some(lcn),
            clusters: 1,
        }
    }

    fn record(flags: u16, base: u64) -> [u8; 1024] {
        let mut record = [0u8; 1024];
        record[..4].copy_from_slice(b"FILE");
        record[4..6].copy_from_slice(&48u16.to_le_bytes());
        record[6..8].copy_from_slice(&3u16.to_le_bytes());
        record[20..22].copy_from_slice(&56u16.to_le_bytes());
        record[22..24].copy_from_slice(&flags.to_le_bytes());
        record[32..40].copy_from_slice(&base.to_le_bytes());
        record[48..50].copy_from_slice(&17u16.to_le_bytes());
        for offset in [510, 1022] {
            record[offset..offset + 2].copy_from_slice(&17u16.to_le_bytes());
        }
        record
    }

    fn fixture_chunk(disk_offset: u64, out: &mut [u8], root_flags: u16) {
        assert_eq!(out.len(), 4096);
        let records = match disk_offset / 4096 {
            // Logical order intentionally differs from disk order.
            7 => [record(0, 0), record(1, 0), record(0, 0), record(0, 0)],
            2 => [
                record(0, 0),
                record(root_flags, 0),
                record(1, 0),
                record(1, 6),
            ],
            _ => panic!("unexpected physical read"),
        };
        for (dst, src) in out.as_chunks_mut::<1024>().0.iter_mut().zip(records) {
            dst.copy_from_slice(&src);
        }
    }

    #[test]
    fn fragmented_census_keeps_logical_order_without_materializing_paths() {
        let plan = CensusPlan::new(GEOMETRY, vec![extent(0, 7), extent(1, 2)]).unwrap();
        let mut progress = Vec::new();
        let outcome = scan_census(
            &plan,
            |offset, out| {
                fixture_chunk(offset, out, 3);
                Ok(out.len())
            },
            || false,
            |c| progress.push(c.visited_slots),
        );
        assert_eq!(progress, [4, 8]);
        assert_eq!(
            outcome,
            CensusOutcome::Complete(SlotCensus {
                expected_slots: 8,
                visited_slots: 8,
                base_file_slots: 2,
                base_directory_slots: 1,
                extension_slots: 1,
                unused_slots: 4,
                invalid_slots: 0,
                directory_root_seen: true,
            })
        );
    }

    #[test]
    fn missing_sparse_or_overlapping_ranges_do_not_make_a_plan() {
        assert_eq!(
            CensusPlan::new(GEOMETRY, vec![extent(0, 7)]).err(),
            Some(PlanError::IncompleteExtentMap)
        );
        assert_eq!(
            CensusPlan::new(GEOMETRY, vec![extent(0, 7), extent(2, 2)]).err(),
            Some(PlanError::LogicalGapOrOverlap)
        );
        assert_eq!(
            CensusPlan::new(GEOMETRY, vec![extent(0, 7), extent(1, 7)]).err(),
            Some(PlanError::PhysicalOverlap)
        );
        assert_eq!(
            CensusPlan::new(
                GEOMETRY,
                vec![
                    extent(0, 7),
                    Extent {
                        lcn: None,
                        ..extent(1, 2)
                    }
                ],
            )
            .err(),
            Some(PlanError::SparseOrInvalidPhysicalExtent)
        );
        assert_eq!(
            CensusPlan::new(GEOMETRY, vec![extent(0, 7); MAX_EXTENTS + 1]).err(),
            Some(PlanError::TooManyExtents)
        );
    }

    #[test]
    fn short_read_and_bad_header_are_partial_and_cancel_prevents_next_read() {
        let plan = CensusPlan::new(GEOMETRY, vec![extent(0, 7), extent(1, 2)]).unwrap();
        let short = scan_census(
            &plan,
            |offset, out| {
                fixture_chunk(offset, out, 3);
                Ok(if offset == 2 * 4096 { 63 } else { out.len() })
            },
            || false,
            |_| {},
        );
        assert!(matches!(
            short,
            CensusOutcome::Partial(c, PartialReason::ShortRead) if c.visited_slots == 4
        ));
        let damaged = scan_census(
            &plan,
            |offset, out| {
                fixture_chunk(offset, out, 3);
                if offset == 2 * 4096 {
                    out[510] = 0;
                }
                Ok(out.len())
            },
            || false,
            |_| {},
        );
        assert!(matches!(
            damaged,
            CensusOutcome::Partial(c, PartialReason::InvalidSlots)
                if c.visited_slots == 8 && c.invalid_slots == 1
        ));

        let stop = Cell::new(false);
        let mut reads = 0;
        let cancelled = scan_census(
            &plan,
            |offset, out| {
                reads += 1;
                fixture_chunk(offset, out, 3);
                Ok(out.len())
            },
            || stop.get(),
            |_| stop.set(true),
        );
        assert_eq!(cancelled, CensusOutcome::Interrupted);
        assert_eq!(reads, 1);
    }

    #[test]
    fn bounds_large_extent_reads_and_does_not_accept_missing_directory_root() {
        let geometry = Geometry {
            valid_mft_bytes: MAX_CHUNK_BYTES as u64 + 4096,
            volume_clusters: 512,
            ..GEOMETRY
        };
        let plan = CensusPlan::new(
            geometry,
            vec![Extent {
                clusters: geometry.valid_mft_bytes / 4096,
                ..extent(0, 1)
            }],
        )
        .unwrap();
        let mut sizes = Vec::new();
        let outcome = scan_census(
            &plan,
            |_, out| {
                sizes.push(out.len());
                for dst in out.as_chunks_mut::<1024>().0 {
                    dst.copy_from_slice(&record(0, 0));
                }
                Ok(out.len())
            },
            || false,
            |_| {},
        );
        assert_eq!(sizes, [MAX_CHUNK_BYTES, 4096]);
        assert!(matches!(
            outcome,
            CensusOutcome::Partial(c, PartialReason::MissingRoot)
                if c.visited_slots == c.expected_slots
        ));
    }
}
