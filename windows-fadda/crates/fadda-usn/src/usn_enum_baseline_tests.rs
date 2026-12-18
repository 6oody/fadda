//! Isolated USN_ENUM_BASELINE wire/transport contract. Test-only: no volume opens or I/O.
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum FileId {
    Ntfs64(u64),
    Extended128([u8; 16]),
}

#[derive(Debug, PartialEq, Eq)]
struct Record {
    id: FileId,
    parent: FileId,
    minor: u16,
    last_usn: i64,
    attributes: u32,
    name: Vec<u16>,
}

#[derive(Debug, PartialEq, Eq)]
enum Unavailable {
    Cancelled,
    Transport(u32),
    Malformed,
    UnsupportedMajor(u16),
    StalledCursor,
    DuplicateIdentity,
    Budget,
    Empty,
}

enum Reply {
    Page(Vec<u8>),
    // Only an adapter-verified terminal result may become End. An ordinary empty
    // or short result, a read error, or a cancelled operation must not become End.
    End,
}

#[derive(Clone, Copy)]
struct Budget {
    calls: usize,
    bytes: usize,
    records: usize,
}

fn bytes_at<const N: usize>(buf: &[u8], at: usize) -> Result<[u8; N], Unavailable> {
    let end = at.checked_add(N).ok_or(Unavailable::Malformed)?;
    buf.get(at..end)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(Unavailable::Malformed)
}

fn decode_page(
    bytes: &[u8],
    current: u64,
    remaining_records: usize,
    cancelled: &mut impl FnMut() -> bool,
) -> Result<(u64, Vec<Record>), Unavailable> {
    let next = u64::from_le_bytes(bytes_at(bytes, 0)?);
    if next <= current {
        return Err(Unavailable::StalledCursor);
    }
    let mut offset = 8usize;
    let mut records = Vec::new();
    while offset < bytes.len() {
        if cancelled() {
            return Err(Unavailable::Cancelled);
        }
        if !offset.is_multiple_of(8) {
            return Err(Unavailable::Malformed);
        }
        if records.len() == remaining_records {
            return Err(Unavailable::Budget);
        }
        let tail = &bytes[offset..];
        let len = u32::from_le_bytes(bytes_at(tail, 0)?) as usize;
        let row = tail.get(..len).ok_or(Unavailable::Malformed)?;
        let major = u16::from_le_bytes(bytes_at(row, 4)?);
        let minor = u16::from_le_bytes(bytes_at(row, 6)?);
        let (id, parent, usn_offset, attr_offset, name_fields, fixed) = match major {
            2 => (
                FileId::Ntfs64(u64::from_le_bytes(bytes_at(row, 8)?)),
                FileId::Ntfs64(u64::from_le_bytes(bytes_at(row, 16)?)),
                24,
                52,
                56,
                60,
            ),
            3 => (
                FileId::Extended128(bytes_at(row, 8)?),
                FileId::Extended128(bytes_at(row, 24)?),
                40,
                68,
                72,
                76,
            ),
            other => return Err(Unavailable::UnsupportedMajor(other)),
        };
        let name_len = usize::from(u16::from_le_bytes(bytes_at(row, name_fields)?));
        let name_offset = usize::from(u16::from_le_bytes(bytes_at(row, name_fields + 2)?));
        let name_end = name_offset
            .checked_add(name_len)
            .ok_or(Unavailable::Malformed)?;
        if name_len == 0
            || !name_len.is_multiple_of(2)
            || name_offset < fixed
            || !name_offset.is_multiple_of(2)
        {
            return Err(Unavailable::Malformed);
        }
        let name_bytes = row
            .get(name_offset..name_end)
            .ok_or(Unavailable::Malformed)?;
        let name: Vec<u16> = name_bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        if name.contains(&0) {
            return Err(Unavailable::Malformed);
        }
        records.push(Record {
            id,
            parent,
            minor,
            last_usn: i64::from_le_bytes(bytes_at(row, usn_offset)?),
            attributes: u32::from_le_bytes(bytes_at(row, attr_offset)?),
            name,
        });
        offset += len;
    }
    Ok((next, records))
}

fn enumerate(
    mut read: impl FnMut(u64) -> Result<Reply, u32>,
    mut cancelled: impl FnMut() -> bool,
    budget: Budget,
) -> Result<Vec<Record>, Unavailable> {
    let mut current = 0;
    let mut received = 0usize;
    let mut all = Vec::new();
    let mut identities = HashSet::new();
    for _ in 0..budget.calls {
        if cancelled() {
            return Err(Unavailable::Cancelled);
        }
        let reply = read(current);
        if cancelled() {
            return Err(Unavailable::Cancelled);
        }
        let Reply::Page(bytes) = reply.map_err(Unavailable::Transport)? else {
            return if all.is_empty() {
                Err(Unavailable::Empty)
            } else {
                Ok(all)
            };
        };
        received = received
            .checked_add(bytes.len())
            .ok_or(Unavailable::Budget)?;
        if received > budget.bytes {
            return Err(Unavailable::Budget);
        }
        let (next, records) =
            decode_page(&bytes, current, budget.records - all.len(), &mut cancelled)?;
        for record in records {
            // Keep same-ID/different-name aliases distinct; never mask file/parent ID bits.
            if !identities.insert((record.id, record.parent, record.name.clone())) {
                return Err(Unavailable::DuplicateIdentity);
            }
            all.push(record);
        }
        current = next;
    }
    Err(Unavailable::Budget)
}

const BUDGET: Budget = Budget {
    calls: 10,
    bytes: 4096,
    records: 16,
};

fn v2(sequence: u16, name: &[u16]) -> Vec<u8> {
    let fixed = 60;
    let name_offset = 64; // exercise the offset, not an assumed fixed tail
    let name_len = name.len() * 2;
    let size = (name_offset + name_len).next_multiple_of(8);
    let mut row = vec![0; size];
    row[..4].copy_from_slice(&(size as u32).to_le_bytes());
    row[4..6].copy_from_slice(&2u16.to_le_bytes());
    row[6..8].copy_from_slice(&1u16.to_le_bytes());
    row[8..16].copy_from_slice(&((u64::from(sequence) << 48) | 27).to_le_bytes());
    row[16..24].copy_from_slice(&0x9123_0000_0000_0005u64.to_le_bytes());
    row[24..32].copy_from_slice(&7i64.to_le_bytes());
    row[52..56].copy_from_slice(&16u32.to_le_bytes());
    row[56..58].copy_from_slice(&(name_len as u16).to_le_bytes());
    row[58..fixed].copy_from_slice(&(name_offset as u16).to_le_bytes());
    for (slot, unit) in row[name_offset..]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(name)
    {
        slot.copy_from_slice(&unit.to_le_bytes());
    }
    row
}

fn page(next: u64, rows: &[&[u8]]) -> Vec<u8> {
    let mut bytes = next.to_le_bytes().to_vec();
    for row in rows {
        bytes.extend_from_slice(row);
    }
    bytes
}

#[test]
fn preserves_sequence_bits_parent_identity_aliases_and_native_utf16() {
    let first = v2(0xbeef, &[0x0639, 0xd800]);
    let alias = v2(0xbeef, &[b'a'.into()]);
    let same_slot_new_sequence = v2(0xbef0, &[0x0639, 0xd800]);
    let result = enumerate(
        |cursor| match cursor {
            0 => Ok(Reply::Page(page(12, &[&first, &alias]))),
            12 => Ok(Reply::Page(page(16, &[]))),
            16 => Ok(Reply::Page(page(18, &[&same_slot_new_sequence]))),
            18 => Ok(Reply::End),
            _ => panic!("unexpected cursor {cursor}"),
        },
        || false,
        BUDGET,
    )
    .unwrap();
    assert_eq!(result.len(), 3);
    assert_eq!(result[0].id, FileId::Ntfs64(0xbeef_0000_0000_001b));
    assert_eq!(result[0].parent, FileId::Ntfs64(0x9123_0000_0000_0005));
    assert_eq!(result[0].minor, 1);
    assert_eq!(result[0].last_usn, 7);
    assert_eq!(result[0].attributes, 16);
    assert_eq!(result[0].name, [0x0639, 0xd800]);
    assert_eq!(result[1].id, result[0].id);
    assert_ne!(result[1].name, result[0].name);
    assert_eq!(result[2].id, FileId::Ntfs64(0xbef0_0000_0000_001b));
}

#[test]
fn retains_all_128_identity_bits_for_major_three() {
    let mut row = [0u8; 80];
    row[..4].copy_from_slice(&80u32.to_le_bytes());
    row[4..6].copy_from_slice(&3u16.to_le_bytes());
    let mut id = [0u8; 16];
    id[15] = 0xf1;
    let mut parent = [0u8; 16];
    parent[15] = 0xb6;
    row[8..24].copy_from_slice(&id);
    row[24..40].copy_from_slice(&parent);
    row[72..74].copy_from_slice(&2u16.to_le_bytes());
    row[74..76].copy_from_slice(&76u16.to_le_bytes());
    row[76..78].copy_from_slice(&u16::from(b'X').to_le_bytes());
    let (_, found) = decode_page(&page(1, &[&row]), 0, 1, &mut || false).unwrap();
    assert_eq!(found[0].id, FileId::Extended128(id));
    assert_eq!(found[0].parent, FileId::Extended128(parent));
    assert_eq!(found[0].name, [u16::from(b'X')]);
}

#[test]
fn rejects_corrupt_record_spans_and_unsupported_versions_instead_of_yielding_a_prefix() {
    let valid = v2(1, &[u16::from(b'x')]);
    let mut unsupported = valid.clone();
    unsupported[4..6].copy_from_slice(&4u16.to_le_bytes());
    let mut odd_name = valid.clone();
    odd_name[56..58].copy_from_slice(&3u16.to_le_bytes());
    let mut overrun_name = valid.clone();
    overrun_name[58..60].copy_from_slice(&(u16::MAX - 1).to_le_bytes());
    let mut zero_len = valid.clone();
    zero_len[..4].fill(0);
    for malformed in [
        &odd_name[..],
        &overrun_name[..],
        &zero_len[..],
        &valid[..32],
    ] {
        assert_eq!(
            decode_page(&page(1, &[&valid, malformed]), 0, 10, &mut || false),
            Err(Unavailable::Malformed),
        );
    }
    assert_eq!(
        decode_page(&page(1, &[&valid, &unsupported]), 0, 10, &mut || false),
        Err(Unavailable::UnsupportedMajor(4)),
    );
    assert_eq!(
        decode_page(&[0; 7], 0, 10, &mut || false),
        Err(Unavailable::Malformed),
    );
}

#[test]
fn denies_partial_success_after_transport_failure_cancellation_or_budget_exhaustion() {
    use std::cell::Cell;

    let one = v2(1, &[u16::from(b'x')]);
    let cancelled = Cell::new(false);
    assert_eq!(
        enumerate(
            |cursor| if cursor == 0 {
                Ok(Reply::Page(page(1, &[&one])))
            } else {
                Err(5)
            },
            || false,
            BUDGET,
        ),
        Err(Unavailable::Transport(5)),
    );
    assert_eq!(
        enumerate(
            |cursor| {
                if cursor == 1 {
                    cancelled.set(true);
                    return Ok(Reply::End);
                }
                Ok(Reply::Page(page(1, &[&one])))
            },
            || cancelled.get(),
            BUDGET,
        ),
        Err(Unavailable::Cancelled),
    );
    assert_eq!(
        enumerate(
            |_| Ok(Reply::Page(page(1, &[&one]))),
            || false,
            Budget { calls: 1, ..BUDGET },
        ),
        Err(Unavailable::Budget),
    );
}

#[test]
fn rejects_duplicate_identity_stalled_cursor_empty_result_and_record_budget() {
    let one = v2(1, &[u16::from(b'x')]);
    assert_eq!(
        enumerate(
            |_| Ok(Reply::Page(page(1, &[&one, &one]))),
            || false,
            BUDGET
        ),
        Err(Unavailable::DuplicateIdentity),
    );
    assert_eq!(
        enumerate(
            |cursor| Ok(Reply::Page(page(cursor, &[]))),
            || false,
            BUDGET
        ),
        Err(Unavailable::StalledCursor),
    );
    assert_eq!(
        enumerate(|_| Ok(Reply::End), || false, BUDGET),
        Err(Unavailable::Empty),
    );
    assert_eq!(
        enumerate(
            |_| Ok(Reply::Page(page(1, &[&one]))),
            || false,
            Budget {
                records: 0,
                ..BUDGET
            },
        ),
        Err(Unavailable::Budget),
    );
}

#[cfg(windows)]
mod hosted_probe;
