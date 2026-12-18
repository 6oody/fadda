//! Strict parser/collector for Win32 FSCTL_GET_RETRIEVAL_POINTERS pages.
//!
//! Feed only responses from a verified $MFT metadata-file handle, not a volume
//! handle (where this FSCTL describes bad clusters). This module does not open
//! any device, infer missing extents, or itself authenticate the handle.

use super::{CensusPlan, Extent, Geometry, PlanError, MAX_EXTENTS};
use std::io;

const PAGE_BYTES: usize = 64 * 1024;
const HEADER_BYTES: usize = 16;
const EXTENT_BYTES: usize = 16;
const ERROR_MORE_DATA: u32 = 234;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageStatus {
    Final,
    MoreData,
}

impl PageStatus {
    /// Use only the DeviceIoControl result and the immediately captured last error.
    /// A failing call other than ERROR_MORE_DATA is never a source of extents.
    pub fn from_win32(succeeded: bool, last_error: u32) -> io::Result<Self> {
        if succeeded {
            Ok(Self::Final)
        } else if last_error == ERROR_MORE_DATA {
            Ok(Self::MoreData)
        } else {
            Err(io::Error::from_raw_os_error(last_error as i32))
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RetrievalError {
    Interrupted,
    Transport {
        kind: io::ErrorKind,
        os_error: Option<i32>,
    },
    InvalidPageLength,
    EmptyPage,
    ExtentLimit,
    UnexpectedStartingVcn {
        requested: i64,
        returned: i64,
    },
    NonAdvancingVcn,
    SparseOrNegativeLcn,
    InvalidCensusPlan(PlanError),
}

/// Collect a complete kernel map in contiguous logical VCN order using one 64
/// KiB scratch buffer. The transport must report the actual returned byte count,
/// request exactly the given VCN, and never synthesize a success page or promote
/// EOF to Final. A failure drops the whole map, even after valid earlier pages.
///
/// Windows may round an arbitrary requested VCN down to its enclosing extent.
/// This collector requests only known boundaries. A rounded-back or forward
/// response here is conservatively unavailable (e.g. the mapping changed).
pub fn collect_plan(
    geometry: Geometry,
    query_page: impl FnMut(i64, &mut [u8]) -> io::Result<(PageStatus, usize)>,
    cancelled: impl FnMut() -> bool,
) -> Result<CensusPlan, RetrievalError> {
    let extents = collect_extents(query_page, cancelled)?;
    CensusPlan::new(geometry, extents).map_err(RetrievalError::InvalidCensusPlan)
}

/// Metadata response only. Geometry/physical coverage is not proven until CensusPlan::new.
pub(super) fn collect_extents(
    mut query_page: impl FnMut(i64, &mut [u8]) -> io::Result<(PageStatus, usize)>,
    mut cancelled: impl FnMut() -> bool,
) -> Result<Vec<Extent>, RetrievalError> {
    if cancelled() {
        return Err(RetrievalError::Interrupted);
    }
    let mut scratch = vec![0u8; PAGE_BYTES];
    let mut extents = Vec::with_capacity(MAX_EXTENTS);
    let mut next_vcn = 0i64;
    loop {
        if cancelled() {
            return Err(RetrievalError::Interrupted);
        }
        let page = query_page(next_vcn, &mut scratch);
        if cancelled() {
            return Err(RetrievalError::Interrupted);
        }
        let (status, actual_bytes) = page.map_err(|error| RetrievalError::Transport {
            kind: error.kind(),
            os_error: error.raw_os_error(),
        })?;
        let bytes = scratch
            .get(..actual_bytes)
            .ok_or(RetrievalError::InvalidPageLength)?;
        next_vcn = append_page(next_vcn, bytes, &mut extents)?;
        if status == PageStatus::Final {
            if cancelled() {
                return Err(RetrievalError::Interrupted);
            }
            return Ok(extents);
        }
        if extents.len() >= MAX_EXTENTS {
            return Err(RetrievalError::ExtentLimit);
        }
    }
}

fn append_page(
    requested_vcn: i64,
    bytes: &[u8],
    extents: &mut Vec<Extent>,
) -> Result<i64, RetrievalError> {
    if bytes.len() < HEADER_BYTES {
        return Err(RetrievalError::InvalidPageLength);
    }

    // RETRIEVAL_POINTERS_BUFFER: u32 count, 4 bytes ABI padding, signed i64
    // StartingVcn, then pairs of signed i64 NextVcn/Lcn. Do not cast kernel bytes
    // into an aligned Rust struct or assume the padding is initialized to zero.
    let count = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    if count == 0 {
        return Err(RetrievalError::EmptyPage);
    }
    if count > MAX_EXTENTS - extents.len() {
        return Err(RetrievalError::ExtentLimit);
    }
    if bytes.len() != HEADER_BYTES + count * EXTENT_BYTES {
        return Err(RetrievalError::InvalidPageLength);
    }
    let mut vcn = i64::from_le_bytes(bytes[8..16].try_into().unwrap());
    if vcn != requested_vcn {
        return Err(RetrievalError::UnexpectedStartingVcn {
            requested: requested_vcn,
            returned: vcn,
        });
    }

    for item in bytes[HEADER_BYTES..].as_chunks::<EXTENT_BYTES>().0 {
        let next = i64::from_le_bytes(item[..8].try_into().unwrap());
        let lcn = i64::from_le_bytes(item[8..].try_into().unwrap());
        if next <= vcn {
            return Err(RetrievalError::NonAdvancingVcn);
        }
        if lcn < 0 {
            return Err(RetrievalError::SparseOrNegativeLcn);
        }
        extents.push(Extent {
            vcn: vcn as u64,
            lcn: Some(lcn as u64),
            clusters: (next - vcn) as u64,
        });
        vcn = next;
    }
    Ok(vcn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const GEOMETRY: Geometry = Geometry {
        bytes_per_sector: 512,
        bytes_per_cluster: 4096,
        bytes_per_record: 1024,
        volume_clusters: 64,
        valid_mft_bytes: 12 * 1024,
    };

    // This is the kernel response ABI, including nonzero padding.
    fn page(start: i64, pairs: &[(i64, i64)]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(pairs.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&[0xaa; 4]);
        bytes.extend_from_slice(&start.to_le_bytes());
        for &(end, lcn) in pairs {
            bytes.extend_from_slice(&end.to_le_bytes());
            bytes.extend_from_slice(&lcn.to_le_bytes());
        }
        bytes
    }

    fn emit(out: &mut [u8], status: PageStatus, bytes: &[u8]) -> (PageStatus, usize) {
        out[..bytes.len()].copy_from_slice(bytes);
        (status, bytes.len())
    }

    #[test]
    fn collects_fragmented_pages_and_requests_only_the_next_boundary() {
        let mut calls = Vec::new();
        let plan = collect_plan(
            GEOMETRY,
            |start, out| {
                assert_eq!(out.len(), PAGE_BYTES);
                calls.push(start);
                Ok(match start {
                    0 => emit(out, PageStatus::MoreData, &page(0, &[(1, 12)])),
                    1 => emit(out, PageStatus::Final, &page(1, &[(3, 2)])),
                    _ => panic!("unexpected continuation"),
                })
            },
            || false,
        )
        .unwrap();
        assert_eq!(calls, [0, 1]);
        assert_eq!(
            plan,
            CensusPlan::new(
                GEOMETRY,
                vec![
                    Extent {
                        vcn: 0,
                        lcn: Some(12),
                        clusters: 1,
                    },
                    Extent {
                        vcn: 1,
                        lcn: Some(2),
                        clusters: 2,
                    }
                ],
            )
            .unwrap()
        );
    }

    #[test]
    fn rejects_partial_failed_truncated_and_sparse_pages() {
        for (raw, expected) in [
            (page(0, &[]), RetrievalError::EmptyPage),
            (page(0, &[(0, 7)]), RetrievalError::NonAdvancingVcn),
            (page(0, &[(3, -1)]), RetrievalError::SparseOrNegativeLcn),
            (
                page(0, &[(3, 7)])[..31].to_vec(),
                RetrievalError::InvalidPageLength,
            ),
        ] {
            let result = collect_plan(
                GEOMETRY,
                |_, out| Ok(emit(out, PageStatus::Final, &raw)),
                || false,
            );
            assert_eq!(result.unwrap_err(), expected);
        }
        let result = collect_plan(
            GEOMETRY,
            |start, out| {
                if start == 0 {
                    // Coverage alone must not seal a map if the kernel still says MORE_DATA.
                    Ok(emit(out, PageStatus::MoreData, &page(0, &[(3, 7)])))
                } else {
                    Err(io::Error::from(io::ErrorKind::UnexpectedEof))
                }
            },
            || false,
        );
        assert_eq!(
            result.unwrap_err(),
            RetrievalError::Transport {
                kind: io::ErrorKind::UnexpectedEof,
                os_error: None,
            }
        );
    }

    #[test]
    fn rejects_rounded_back_continuations_and_incomplete_or_overlapping_maps() {
        let rounded = collect_plan(
            GEOMETRY,
            |start, out| {
                Ok(if start == 0 {
                    emit(out, PageStatus::MoreData, &page(0, &[(1, 8)]))
                } else {
                    emit(out, PageStatus::Final, &page(0, &[(3, 8)]))
                })
            },
            || false,
        );
        assert_eq!(
            rounded.unwrap_err(),
            RetrievalError::UnexpectedStartingVcn {
                requested: 1,
                returned: 0,
            }
        );
        for (raw, expected) in [
            (page(0, &[(1, 5)]), PlanError::IncompleteExtentMap),
            (page(0, &[(1, 5), (3, 5)]), PlanError::PhysicalOverlap),
            (
                page(0, &[(3, 63)]),
                PlanError::SparseOrInvalidPhysicalExtent,
            ),
        ] {
            let result = collect_plan(
                GEOMETRY,
                |_, out| Ok(emit(out, PageStatus::Final, &raw)),
                || false,
            );
            assert_eq!(
                result.unwrap_err(),
                RetrievalError::InvalidCensusPlan(expected)
            );
        }
    }

    #[test]
    fn honors_cancellation_and_bounds_kernel_reply_size_and_extent_count() {
        let stop = Cell::new(false);
        let mut calls = 0;
        let cancelled = collect_plan(
            GEOMETRY,
            |_, out| {
                calls += 1;
                stop.set(true);
                Ok(emit(out, PageStatus::MoreData, &page(0, &[(1, 5)])))
            },
            || stop.get(),
        );
        assert_eq!(cancelled.unwrap_err(), RetrievalError::Interrupted);
        assert_eq!(calls, 1);
        assert_eq!(
            collect_plan(
                GEOMETRY,
                |_, _| Ok((PageStatus::Final, PAGE_BYTES + 1)),
                || false
            )
            .unwrap_err(),
            RetrievalError::InvalidPageLength
        );

        let mut calls = 0;
        let mut next = 0i64;
        let capped = collect_plan(
            GEOMETRY,
            |start, out| {
                calls += 1;
                let end = next + 2048;
                let entries: Vec<_> = (next..end).map(|i| (i + 1, i + 1)).collect();
                let bytes = page(next, &entries);
                assert_eq!(start, next);
                next = end;
                Ok(emit(out, PageStatus::MoreData, &bytes))
            },
            || false,
        );
        assert_eq!(capped.unwrap_err(), RetrievalError::ExtentLimit);
        assert_eq!(calls, 2);
    }

    #[test]
    fn only_success_or_error_more_data_exposes_a_page() {
        assert_eq!(PageStatus::from_win32(true, 0).unwrap(), PageStatus::Final);
        assert_eq!(
            PageStatus::from_win32(false, ERROR_MORE_DATA).unwrap(),
            PageStatus::MoreData
        );
        // ERROR_HANDLE_EOF is not a Final page after a partial map.
        assert_eq!(
            PageStatus::from_win32(false, 38)
                .unwrap_err()
                .raw_os_error(),
            Some(38)
        );
    }
}
