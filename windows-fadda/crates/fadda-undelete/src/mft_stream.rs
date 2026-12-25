//! Map logical $MFT offsets to the physical extents declared in record zero.
//! Only a complete, ordinary unnamed root $DATA runlist is supported here.
//! An attribute list, sparse/compressed mapping, or incomplete coverage is
//! an error rather than permission to fall back to a guessed contiguous MFT.

use crate::{RawVolumeReader, ATTR_DATA, ATTR_END};
use fadda_index::mft::apply_usa_fixup;
use std::io;

const ATTR_ATTRIBUTE_LIST: u32 = 0x20;
const MAX_BOOTSTRAP_RECORD_BYTES: usize = 64 * 1024;

#[derive(Debug)]
struct Extent {
    logical_start: u64,
    logical_end: u64,
    physical_start: u64,
}

#[derive(Debug)]
pub(super) struct MftStream {
    valid_bytes: u64,
    extents: Vec<Extent>,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn unsigned_le(bytes: &[u8]) -> u64 {
    let mut word = [0; 8];
    word[..bytes.len()].copy_from_slice(bytes);
    u64::from_le_bytes(word)
}

fn signed_le(bytes: &[u8]) -> i64 {
    let pad = if bytes[bytes.len() - 1] & 0x80 != 0 {
        0xff
    } else {
        0
    };
    let mut word = [pad; 8];
    word[..bytes.len()].copy_from_slice(bytes);
    i64::from_le_bytes(word)
}

/// Unlike the generic deleted-file run decoder, do not drop sparse runs,
/// negative offsets, or malformed suffixes from this trusted mapping.
fn decode_extents(runs: &[u8], cluster_bytes: u64, total_clusters: u64) -> io::Result<Vec<Extent>> {
    let mut extents = Vec::new();
    let mut pos = 0;
    let mut lcn = 0i64;
    let mut logical = 0u64;
    let mut terminated = false;
    while pos < runs.len() {
        let header = runs[pos];
        pos += 1;
        if header == 0 {
            terminated = true;
            break;
        }
        let length_size = usize::from(header & 0x0f);
        let offset_size = usize::from(header >> 4);
        if !(1..=8).contains(&length_size)
            || !(1..=8).contains(&offset_size)
            || length_size + offset_size > runs.len() - pos
        {
            return Err(invalid("Invalid or sparse $MFT data run"));
        }
        let count = unsigned_le(&runs[pos..pos + length_size]);
        pos += length_size;
        let delta = signed_le(&runs[pos..pos + offset_size]);
        pos += offset_size;
        lcn = lcn
            .checked_add(delta)
            .ok_or_else(|| invalid("$MFT LCN overflow"))?;
        if lcn <= 0 || count == 0 {
            return Err(invalid("Invalid $MFT LCN or extent length"));
        }
        let lcn_u64 = lcn as u64;
        if lcn_u64
            .checked_add(count)
            .is_none_or(|end| end > total_clusters)
        {
            return Err(invalid("$MFT extent outside declared volume"));
        }
        let bytes = count
            .checked_mul(cluster_bytes)
            .ok_or_else(|| invalid("$MFT extent length overflow"))?;
        let physical = lcn_u64
            .checked_mul(cluster_bytes)
            .ok_or_else(|| invalid("$MFT extent offset overflow"))?;
        let end = logical
            .checked_add(bytes)
            .ok_or_else(|| invalid("$MFT logical range overflow"))?;
        extents.push(Extent {
            logical_start: logical,
            logical_end: end,
            physical_start: physical,
        });
        logical = end;
    }
    if !terminated || extents.is_empty() {
        return Err(invalid("Incomplete $MFT runlist"));
    }

    // Physical ordering need not be monotonic. Physical overlap is not a
    // valid ordinary $MFT stream and must not alias logical records.
    let mut physical = extents
        .iter()
        .map(|extent| {
            (
                extent.physical_start,
                extent.physical_start + (extent.logical_end - extent.logical_start),
            )
        })
        .collect::<Vec<_>>();
    physical.sort_unstable();
    if physical.windows(2).any(|pair| pair[0].1 > pair[1].0) {
        return Err(invalid("Overlapping $MFT extents"));
    }
    Ok(extents)
}

impl MftStream {
    pub(super) fn open(reader: &dyn RawVolumeReader) -> io::Result<Self> {
        let geom = reader.geometry();
        let sector = geom.bytes_per_sector as usize;
        let cluster = u64::from(geom.bytes_per_cluster);
        let record_size = geom.bytes_per_mft_record as usize;
        if sector < 512
            || !sector.is_power_of_two()
            || !cluster.is_power_of_two()
            || cluster < sector as u64
            || record_size < sector
            || record_size > MAX_BOOTSTRAP_RECORD_BYTES
            || !record_size.is_multiple_of(sector)
            || geom.mft_valid_bytes < record_size as u64
            || !geom.mft_valid_bytes.is_multiple_of(record_size as u64)
            || geom.mft_start_lcn == 0
        {
            return Err(invalid("Invalid $MFT geometry"));
        }
        let volume_bytes = geom
            .total_clusters
            .checked_mul(cluster)
            .ok_or_else(|| invalid("Volume geometry overflow"))?;
        let first_physical = geom
            .mft_start_lcn
            .checked_mul(cluster)
            .ok_or_else(|| invalid("$MFT bootstrap offset overflow"))?;
        if first_physical
            .checked_add(record_size as u64)
            .is_none_or(|end| end > volume_bytes)
        {
            return Err(invalid("$MFT bootstrap outside declared volume"));
        }

        // Only record zero is bootstrapped by the known MFT start LCN.
        // All later logical offsets, including record six, use its mapping.
        let mut record = vec![0; record_size];
        reader.read_exact_at(first_physical, &mut record)?;
        if &record[0..4] != b"FILE" {
            return Err(invalid("Missing $MFT record zero"));
        }
        let first_attr = u16::from_le_bytes([record[20], record[21]]) as usize;
        let usa_offset = u16::from_le_bytes([record[4], record[5]]) as usize;
        let usa_count = u16::from_le_bytes([record[6], record[7]]) as usize;
        if first_attr < 48
            || !first_attr.is_multiple_of(8)
            || first_attr + 4 > record.len()
            || usa_offset < 42
            || usa_count != record_size / sector + 1
            || usa_offset + usa_count * 2 > first_attr
        {
            return Err(invalid("Invalid $MFT record-zero fixup layout"));
        }
        // Require all sector trailers to agree even when the stored USN is
        // zero; the shared parser relaxes zero only for old synthetic records.
        let usn = [record[usa_offset], record[usa_offset + 1]];
        if (1..usa_count).any(|index| {
            let off = index * sector - 2;
            record[off..off + 2] != usn
        }) || !apply_usa_fixup(&mut record, sector)
        {
            return Err(invalid("Invalid $MFT record-zero sector fixups"));
        }
        let flags = u16::from_le_bytes([record[22], record[23]]);
        if flags & 3 != 1 || record[32..40] != [0; 8] {
            return Err(invalid(
                "$MFT record zero is not an in-use base file record",
            ));
        }
        let used = u32::from_le_bytes(record[24..28].try_into().unwrap()) as usize;
        if used > record.len() || used < first_attr + 4 {
            return Err(invalid("Invalid $MFT record-zero used length"));
        }
        let mut pos = first_attr;
        let mut mapping = None;
        let mut end_marker = false;
        while pos + 4 <= used {
            let kind = u32::from_le_bytes(record[pos..pos + 4].try_into().unwrap());
            if kind == ATTR_END {
                end_marker = true;
                break;
            }
            if pos + 16 > used {
                return Err(invalid("Truncated $MFT attribute header"));
            }
            let length = u32::from_le_bytes(record[pos + 4..pos + 8].try_into().unwrap()) as usize;
            if length < 16 || !length.is_multiple_of(8) || length > used - pos {
                return Err(invalid("Invalid $MFT record-zero attribute length"));
            }
            let attr = &record[pos..pos + length];
            if kind == ATTR_ATTRIBUTE_LIST {
                return Err(invalid(
                    "$MFT attribute-list mapping is not supported by this reader",
                ));
            }
            if kind == ATTR_DATA && attr[9] == 0 {
                if mapping.is_some()
                    || attr.len() < 64
                    || attr[8] != 1
                    || attr[12..14] != [0; 2]
                    || attr[34..36] != [0; 2]
                {
                    return Err(invalid("Unsupported unnamed $MFT data attribute"));
                }
                let lowest = u64::from_le_bytes(attr[16..24].try_into().unwrap());
                let highest = u64::from_le_bytes(attr[24..32].try_into().unwrap());
                let run_offset = u16::from_le_bytes(attr[32..34].try_into().unwrap()) as usize;
                let allocated = u64::from_le_bytes(attr[40..48].try_into().unwrap());
                let real = u64::from_le_bytes(attr[48..56].try_into().unwrap());
                let initialized = u64::from_le_bytes(attr[56..64].try_into().unwrap());
                if lowest != 0
                    || run_offset < 64
                    || run_offset >= attr.len()
                    || geom.mft_valid_bytes > initialized
                    || initialized > real
                    || real > allocated
                {
                    return Err(invalid("Incomplete root $MFT data coverage"));
                }
                let extents = decode_extents(&attr[run_offset..], cluster, geom.total_clusters)?;
                let mapped = extents.last().unwrap().logical_end;
                if mapped != allocated
                    || highest.checked_add(1) != Some(mapped / cluster)
                    || extents[0].physical_start != first_physical
                    || extents[0].logical_end < record_size as u64
                {
                    return Err(invalid(
                        "$MFT root mapping does not cover the declared stream",
                    ));
                }
                mapping = Some(extents);
            }
            pos += length;
        }
        if !end_marker {
            return Err(invalid("Missing $MFT attribute end marker"));
        }
        let extents = mapping.ok_or_else(|| invalid("Missing unnamed $MFT data mapping"))?;
        Ok(Self {
            valid_bytes: geom.mft_valid_bytes,
            extents,
        })
    }

    pub(super) fn read_at(
        &self,
        reader: &dyn RawVolumeReader,
        mut logical: u64,
        mut buf: &mut [u8],
    ) -> io::Result<()> {
        if logical
            .checked_add(buf.len() as u64)
            .is_none_or(|end| end > self.valid_bytes)
        {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Read beyond valid logical $MFT stream",
            ));
        }
        let first = self
            .extents
            .partition_point(|extent| extent.logical_end <= logical);
        for extent in &self.extents[first..] {
            if buf.is_empty() {
                return Ok(());
            }
            if logical < extent.logical_start {
                return Err(invalid("Gap in logical $MFT stream"));
            }
            let available = extent.logical_end - logical;
            let take = available.min(buf.len() as u64) as usize;
            let offset = extent.physical_start + (logical - extent.logical_start);
            let (head, tail) = buf.split_at_mut(take);
            reader.read_exact_at(offset, head)?;
            logical += take as u64;
            buf = tail;
        }
        if buf.is_empty() {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Incomplete logical $MFT read",
            ))
        }
    }
}
