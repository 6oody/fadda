//! Pure ordered extent-prefix admission for the exact hosted chunk experiment.
//! Never opens/queries a device, changes an extent map, or requests another read.
pub const BUFFER_ALIGNMENT: usize = 64 * 1024;
pub const MAX_PREFIX_BYTES: u64 = 320 * 1024 * 1024;
// Independently predeclared new million-file review scope, not a relaxation
// of the tested 262k bound. Exact logical record geometry before any chunks.
pub const MILLION_RECORDS: u64 = 1_114_368;
pub const MILLION_RECORD_BYTES: usize = 1024;
pub const MILLION_PREFIX_BYTES: u64 = MILLION_RECORDS * MILLION_RECORD_BYTES as u64;
const MAX_EXTENTS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkMode {
    MiB16,
    MiB32,
}

impl ChunkMode {
    pub fn capacity(self) -> usize {
        match self {
            Self::MiB16 => 16 * 1024 * 1024,
            Self::MiB32 => 32 * 1024 * 1024,
        }
    }
}

pub struct ChunkWitness {
    pub cap_bytes: usize,
    pub prefix_bytes: u64,
    pub ranges: usize,
    pub record_size: usize,
    pub sector_size: usize,
    pub cluster_size: u64,
    pub digest: String,
}

pub struct Coverage {
    ranges: Vec<(u64, u64)>,
    next: usize,
    offset: u64,
    processed: u64,
    cap: usize,
    bytes: u64,
    record_size: usize,
    sector_size: usize,
    cluster_size: u64,
    digest: String,
}

impl Coverage {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        authoritative: bool,
        extents: &[(u64, u64)],
        valid_bytes: u64,
        record_size: usize,
        sector_size: usize,
        cluster_size: u64,
        total_clusters: u64,
        mode: ChunkMode,
    ) -> Option<Self> {
        Self::bounded_new(
            authoritative, extents, valid_bytes, record_size, sector_size,
            cluster_size, total_clusters, mode, MAX_PREFIX_BYTES,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_million_review(
        authoritative: bool,
        extents: &[(u64, u64)],
        valid_bytes: u64,
        record_size: usize,
        sector_size: usize,
        cluster_size: u64,
        total_clusters: u64,
        mode: ChunkMode,
    ) -> Option<Self> {
        if record_size != MILLION_RECORD_BYTES || valid_bytes != MILLION_PREFIX_BYTES {
            return None;
        }
        // Existing volume geometry only; no extra volume or storage query.
        if total_clusters.checked_mul(cluster_size)? > 16 * 1024 * 1024 * 1024 {
            return None;
        }
        Self::bounded_new(
            authoritative, extents, valid_bytes, record_size, sector_size,
            cluster_size, total_clusters, mode, MILLION_PREFIX_BYTES,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn bounded_new(
        authoritative: bool,
        extents: &[(u64, u64)],
        valid_bytes: u64,
        record_size: usize,
        sector_size: usize,
        cluster_size: u64,
        total_clusters: u64,
        mode: ChunkMode,
        exact_cap: u64,
    ) -> Option<Self> {
        let cap = mode.capacity();
        if !authoritative
            || extents.is_empty()
            || extents.len() > MAX_EXTENTS
            || valid_bytes == 0
            || valid_bytes > exact_cap
            || record_size < 512
            || !record_size.is_power_of_two()
            || sector_size < 512
            || !sector_size.is_power_of_two()
            || sector_size > BUFFER_ALIGNMENT
            || cluster_size == 0
            || !cluster_size.is_power_of_two()
            || cluster_size % record_size as u64 != 0
            || cluster_size % sector_size as u64 != 0
            || cap % record_size != 0
            || cap % sector_size != 0
            || valid_bytes % record_size as u64 != 0
            || valid_bytes % sector_size as u64 != 0
            || total_clusters == 0
        {
            return None;
        }
        let volume_bytes = total_clusters.checked_mul(cluster_size)?;
        let mut remaining = valid_bytes;
        let mut ranges = Vec::with_capacity(extents.len());
        for &(lcn, clusters) in extents {
            if remaining == 0 {
                break;
            }
            if clusters == 0 || lcn.checked_add(clusters)? > total_clusters {
                return None;
            }
            let start = lcn.checked_mul(cluster_size)?;
            let length = clusters.checked_mul(cluster_size)?;
            let end = start.checked_add(length)?;
            if end > volume_bytes || end > i64::MAX as u64 {
                return None;
            }
            let used = length.min(remaining);
            if used == 0 || used % record_size as u64 != 0 || used % sector_size as u64 != 0 {
                return None;
            }
            // The actual read order remains the authoritative returned order.
            ranges.push((start, used));
            remaining -= used;
        }
        if remaining != 0 {
            return None;
        }
        // Refuse overlapping consumed physical ranges, not a reorder/merge.
        let mut sorted = ranges.clone();
        sorted.sort_unstable_by_key(|r| r.0);
        for pair in sorted.windows(2) {
            if pair[0].0.checked_add(pair[0].1)? > pair[1].0 {
                return None;
            }
        }
        // Path-free digest of exact ordered, uncoalesced consumed extent
        // prefix and existing geometry. Chunk size deliberately excluded.
        let mut canonical = Vec::with_capacity(40 + ranges.len() * 16);
        for n in [
            valid_bytes,
            record_size as u64,
            sector_size as u64,
            cluster_size,
            ranges.len() as u64,
        ] {
            canonical.extend_from_slice(&n.to_le_bytes());
        }
        for &(start, len) in &ranges {
            canonical.extend_from_slice(&start.to_le_bytes());
            canonical.extend_from_slice(&len.to_le_bytes());
        }
        let digest = fadda_core::sha256_hex(&canonical);
        Some(Self {
            ranges,
            next: 0,
            offset: 0,
            processed: 0,
            cap,
            bytes: valid_bytes,
            record_size,
            sector_size,
            cluster_size,
            digest,
        })
    }

    pub fn cap(&self) -> usize {
        self.cap
    }

    fn expected(&self) -> Option<(u64, usize)> {
        let &(start, len) = self.ranges.get(self.next)?;
        let remaining = len.checked_sub(self.offset)?;
        let request = remaining.min(self.cap as u64) as usize;
        if request == 0 {
            return None;
        }
        Some((start.checked_add(self.offset)?, request))
    }

    /// Validate the existing next read, *before* seeking/reading. No rounded
    /// or cross-extent request is admitted.
    pub fn admits(&self, disk_offset: u64, logical: usize, requested: usize) -> bool {
        logical == requested && self.expected() == Some((disk_offset, requested))
    }

    /// Advance only for exact full returned coverage. Partial reads refuse;
    /// no implicit continuation, retry, overlap, or extra request.
    pub fn delivered(&mut self, disk_offset: u64, requested: usize, returned: usize) -> bool {
        if requested != returned || !self.admits(disk_offset, requested, requested) {
            return false;
        }
        self.offset += returned as u64;
        self.processed += returned as u64;
        if self.offset == self.ranges[self.next].1 {
            self.next += 1;
            self.offset = 0;
        }
        true
    }

    pub fn witness(self) -> Option<ChunkWitness> {
        if self.processed != self.bytes || self.next != self.ranges.len() || self.offset != 0 {
            return None;
        }
        Some(ChunkWitness {
            cap_bytes: self.cap,
            prefix_bytes: self.bytes,
            ranges: self.ranges.len(),
            record_size: self.record_size,
            sector_size: self.sector_size,
            cluster_size: self.cluster_size,
            digest: self.digest,
        })
    }
}

/// Strict check of an already-returned retrieval-pointer response before the
/// existing parser consumes it; no second IOCTL/query or scope expansion.
/// For the fixture experiment require exact requested VCN continuity instead
/// of accepting a rounded, sparse, truncated, or non-progressing page.
pub fn retrieval_page_valid(
    buf: &[u8],
    returned: usize,
    requested_vcn: i64,
    prior_extents: usize,
) -> bool {
    if returned < 16 || returned > buf.len() || requested_vcn < 0 {
        return false;
    }
    let count = u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize;
    let start = i64::from_le_bytes(buf[8..16].try_into().unwrap());
    if count == 0
        || count > MAX_EXTENTS
        || prior_extents.checked_add(count).is_none_or(|n| n > MAX_EXTENTS)
        || 16usize.checked_add(count.saturating_mul(16)).is_none_or(|n| n > returned)
        || start != requested_vcn
    {
        return false;
    }
    let mut previous = start;
    for row in buf[16..16 + count * 16].chunks_exact(16) {
        let next = i64::from_le_bytes(row[..8].try_into().unwrap());
        let lcn = i64::from_le_bytes(row[8..16].try_into().unwrap());
        if next <= previous || lcn < 0 {
            return false;
        }
        previous = next;
    }
    true
}

/// Safe aligned slice of a bounded backing buffer, common to both modes.
/// No claim of queried physical-sector alignment or changed handle flags.
pub fn aligned_buffer_offset(backing: &[u8], cap: usize) -> Option<usize> {
    let offset = backing.as_ptr().align_offset(BUFFER_ALIGNMENT);
    if offset >= BUFFER_ALIGNMENT || offset.checked_add(cap)? > backing.len() {
        return None;
    }
    Some(offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXTENTS: &[(u64, u64)] = &[(40_000, 6000), (10, 8000), (20_000, 3000)];
    const BYTES: u64 = 16_000 * 4096;

    fn plan(mode: ChunkMode) -> Coverage {
        Coverage::new(true, EXTENTS, BYTES, 1024, 512, 4096, 100_000, mode).unwrap()
    }

    #[test]
    fn same_authoritative_prefix_no_coalescing_or_reorder() {
        let run = |mode| {
            let mut p = plan(mode);
            let used = p.ranges.clone();
            assert_eq!(
                used,
                [
                    (40_000 * 4096, 6000 * 4096),
                    (10 * 4096, 8000 * 4096),
                    (20_000 * 4096, 2000 * 4096)
                ]
            );
            let mut calls = 0;
            let mut bytes = 0u64;
            while let Some((offset, requested)) = p.expected() {
                assert!(requested <= mode.capacity());
                assert!(p.admits(offset, requested, requested));
                assert!(p.delivered(offset, requested, requested));
                calls += 1;
                bytes += requested as u64;
            }
            assert_eq!(bytes, BYTES);
            (p.witness().unwrap(), calls)
        };
        let (a, a_calls) = run(ChunkMode::MiB16);
        let (b, b_calls) = run(ChunkMode::MiB32);
        assert_eq!(a.prefix_bytes, b.prefix_bytes);
        assert_eq!(a.digest, b.digest);
        assert_eq!(a.ranges, 3);
        assert_eq!(b.ranges, 3);
        assert!(b_calls < a_calls);
    }

    #[test]
    fn million_exact_count_and_prefix_are_separate_from_262k_cap() {
        // 1,114,368 1KiB records = 1,141,112,832 bytes, exactly 278,592
        // 4KiB clusters. Inert noncontiguous logical-order extent fixture.
        let extents = [(1_000_000, 200_000), (100_000, 78_592)];
        assert_eq!(MILLION_PREFIX_BYTES, 1_141_112_832);
        assert_eq!(MILLION_PREFIX_BYTES / 1024, MILLION_RECORDS);
        assert!(Coverage::new(
            true, &extents, MILLION_PREFIX_BYTES, 1024, 512, 4096,
            4_194_304, ChunkMode::MiB16,
        ).is_none());
        let run = |mode| {
            let mut plan = Coverage::new_million_review(
                true, &extents, MILLION_PREFIX_BYTES, 1024, 512, 4096,
                4_194_304, mode,
            ).unwrap();
            let mut calls = 0;
            let mut actual = 0u64;
            while let Some((offset, requested)) = plan.expected() {
                assert!(plan.admits(offset, requested, requested));
                assert!(plan.delivered(offset, requested, requested));
                actual += requested as u64;
                calls += 1;
            }
            assert_eq!(actual, MILLION_PREFIX_BYTES);
            (plan.witness().unwrap(), calls)
        };
        let (a, ac) = run(ChunkMode::MiB16);
        let (b, bc) = run(ChunkMode::MiB32);
        assert_eq!(a.digest, b.digest);
        assert_eq!(a.prefix_bytes, b.prefix_bytes);
        assert_eq!(a.ranges, 2);
        assert!(bc < ac);
    }

    #[test]
    fn million_wrong_size_geometry_authority_or_volume_refused() {
        let extents = [(1_000_000, 200_000), (100_000, 78_592)];
        let plan = |authority, bytes, record, sector, cluster, volume| {
            Coverage::new_million_review(
                authority, &extents, bytes, record, sector, cluster, volume, ChunkMode::MiB32,
            )
        };
        assert!(plan(false, MILLION_PREFIX_BYTES, 1024, 512, 4096, 4_194_304).is_none());
        assert!(plan(true, MILLION_PREFIX_BYTES - 1024, 1024, 512, 4096, 4_194_304).is_none());
        assert!(plan(true, MILLION_PREFIX_BYTES + 1024, 1024, 512, 4096, 4_194_304).is_none());
        assert!(plan(true, MILLION_PREFIX_BYTES, 512, 512, 4096, 4_194_304).is_none());
        assert!(plan(true, MILLION_PREFIX_BYTES, 2048, 512, 4096, 4_194_304).is_none());
        assert!(plan(true, MILLION_PREFIX_BYTES, 1024, 0, 4096, 4_194_304).is_none());
        assert!(plan(true, MILLION_PREFIX_BYTES, 1024, 512, 4096, 4_194_305).is_none());
        assert!(plan(true, MILLION_PREFIX_BYTES, 1024, 4096, 4096, 4_194_304).is_some());
    }

    #[test]
    fn unsupported_geometry_authority_and_unbounded_ranges_refuse() {
        let new = |authority, extents: &[(u64, u64)], bytes, record, sector, cluster, volume| {
            Coverage::new(
                authority, extents, bytes, record, sector, cluster, volume, ChunkMode::MiB32,
            )
        };
        assert!(new(false, EXTENTS, BYTES, 1024, 512, 4096, 100_000).is_none());
        assert!(new(true, EXTENTS, 0, 1024, 512, 4096, 100_000).is_none());
        assert!(new(true, EXTENTS, MAX_PREFIX_BYTES + 4096, 1024, 512, 4096, 100_000).is_none());
        assert!(new(true, EXTENTS, BYTES - 1, 1024, 512, 4096, 100_000).is_none());
        assert!(new(true, EXTENTS, BYTES, 1000, 512, 4096, 100_000).is_none());
        assert!(new(true, EXTENTS, BYTES - 1024, 1024, 4096, 4096, 100_000).is_none());
        assert!(new(true, EXTENTS, BYTES, 1024, 0, 4096, 100_000).is_none());
        assert!(new(true, EXTENTS, BYTES, 1024, 512, 0, 100_000).is_none());
        assert!(new(true, &[(100, 1)], BYTES, 1024, 512, 4096, 100_000).is_none());
        assert!(new(true, &[(99_999, 10)], 4096, 1024, 512, 4096, 100_000).is_none());
        assert!(new(true, &[(u64::MAX, 2)], 4096, 1024, 512, 4096, u64::MAX).is_none());
        assert!(new(true, &[(100, 4), (102, 4)], 6 * 4096, 1024, 512, 4096, 100_000).is_none());
        assert!(new(true, EXTENTS, BYTES, 1024, 4096, 4096, 100_000).is_some());
    }

    #[test]
    fn wrong_range_padding_and_short_delivery_cannot_advance() {
        let mut p = plan(ChunkMode::MiB32);
        let (start, len) = p.expected().unwrap();
        assert!(!p.admits(start + 512, len, len));
        assert!(!p.admits(start, len, len + 512));
        assert!(!p.admits(start, len + 512, len + 512));
        assert!(!p.delivered(start, len, len - 1024));
        assert_eq!(p.expected(), Some((start, len)));
        assert!(p.delivered(start, len, len));
        assert!(!p.admits(start, len, len));
        assert!(p.witness().is_none());
    }

    #[test]
    fn authoritative_retrieval_page_continuity_and_bounds() {
        let mut response = vec![0u8; 48];
        response[..4].copy_from_slice(&2u32.to_le_bytes());
        response[8..16].copy_from_slice(&10i64.to_le_bytes());
        response[16..24].copy_from_slice(&14i64.to_le_bytes());
        response[24..32].copy_from_slice(&200i64.to_le_bytes());
        response[32..40].copy_from_slice(&18i64.to_le_bytes());
        response[40..48].copy_from_slice(&100i64.to_le_bytes());
        assert!(retrieval_page_valid(&response, 48, 10, 0));
        assert!(!retrieval_page_valid(&response, 48, 11, 0));
        assert!(!retrieval_page_valid(&response, 47, 10, 0));
        assert!(!retrieval_page_valid(&response, 49, 10, 0));
        assert!(!retrieval_page_valid(&response, 48, 10, 4095));
        let mut sparse = response.clone();
        sparse[40..48].copy_from_slice(&(-1i64).to_le_bytes());
        assert!(!retrieval_page_valid(&sparse, 48, 10, 0));
        let mut nonprogress = response.clone();
        nonprogress[32..40].copy_from_slice(&14i64.to_le_bytes());
        assert!(!retrieval_page_valid(&nonprogress, 48, 10, 0));
        let mut empty = response.clone();
        empty[..4].copy_from_slice(&0u32.to_le_bytes());
        assert!(!retrieval_page_valid(&empty, 48, 10, 0));
    }

    #[test]
    fn bounded_safe_alignment_for_both_buffer_sizes() {
        for mode in [ChunkMode::MiB16, ChunkMode::MiB32] {
            let cap = mode.capacity();
            let backing = vec![0u8; cap + BUFFER_ALIGNMENT - 1];
            let offset = aligned_buffer_offset(&backing, cap).unwrap();
            let slice = &backing[offset..offset + cap];
            assert_eq!(slice.len(), cap);
            assert_eq!(slice.as_ptr() as usize % BUFFER_ALIGNMENT, 0);
            assert!(aligned_buffer_offset(&backing[..1024], cap).is_none());
        }
    }
}
