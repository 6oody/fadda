//! Pure and mocked transport regression tests for the public NTFS inventory module.
use crate::enum_baseline::{
    decode_page, enumerate, enumerate_ntfs, native_error, Budget, FileId, Limits, NativeProblem,
    NativeStage, Reply, SelectedVolume, Unavailable,
};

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
                Err(native_error(NativeStage::Enumerate, 5))
            },
            || false,
            BUDGET,
        ),
        Err(native_error(NativeStage::Enumerate, 5)),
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

#[test]
fn selection_is_an_explicit_drive_root_exact_guid_and_nonzero_serial() {
    const GUID: &str = r"\\?\Volume{00000000-1111-2222-3333-444444444444}\";
    let selection = SelectedVolume::new(r"h:\", GUID, 77).unwrap();
    assert_eq!(selection.drive_letter(), b'H');
    assert_eq!(selection.guid_root(), GUID);
    assert_eq!(selection.expected_serial(), 77);
    for invalid in [
        r"H:\folder",
        r"H:",
        r"\\.\PhysicalDrive0",
        r"\\server\share\",
        r"\\?\Volume{00000000-1111-2222-3333-444444444444}\",
    ] {
        assert_eq!(
            SelectedVolume::new(invalid, GUID, 77).err(),
            Some(Unavailable::InvalidSelection)
        );
    }
    assert_eq!(
        SelectedVolume::new(r"H:\", &GUID[..GUID.len() - 1], 77).err(),
        Some(Unavailable::InvalidSelection)
    );
    assert_eq!(
        SelectedVolume::new(r"H:\", GUID, 0).err(),
        Some(Unavailable::InvalidSelection)
    );
}

#[test]
fn limits_and_pre_cancel_stop_before_any_native_volume_call() {
    let selection = SelectedVolume::new(
        r"H:\",
        r"\\?\Volume{00000000-1111-2222-3333-444444444444}\",
        1,
    )
    .unwrap();
    assert_eq!(
        enumerate_ntfs(&selection, Limits::default(), || true).err(),
        Some(Unavailable::Cancelled)
    );
    assert_eq!(
        enumerate_ntfs(
            &selection,
            Limits {
                page_bytes: 0,
                ..Limits::default()
            },
            || false
        )
        .err(),
        Some(Unavailable::InvalidLimits)
    );
    assert_eq!(
        enumerate_ntfs(
            &selection,
            Limits {
                max_calls: usize::MAX,
                ..Limits::default()
            },
            || false
        )
        .err(),
        Some(Unavailable::InvalidLimits)
    );
}

#[test]
fn native_status_keeps_permission_unsupported_and_unverified_end_distinct() {
    for (code, reason) in [
        (5, NativeProblem::PermissionDenied),
        (50, NativeProblem::Unsupported),
        (38, NativeProblem::UnverifiedEnd),
    ] {
        assert_eq!(
            native_error(NativeStage::Enumerate, code),
            Unavailable::Native {
                stage: NativeStage::Enumerate,
                reason,
                code,
            }
        );
    }
}
