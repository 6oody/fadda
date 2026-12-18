//! Test-only decoder for fabricated `FILE_ID_EXTD_DIR_INFO`-layout pages.
//!
//! The simulated transport supplies the exact written slice. The 64 KiB page
//! cap, 255 UTF-16-unit name cap, minimal eight-byte stride between records and
//! optional last-record padding are this fixture's strict envelope, not a claim
//! that every live filesystem/API combination produces that shape. Names are
//! preserved as code units, never interpreted as paths.
//!
//! A zero next offset ends one page. Only independent explicit EOF can complete
//! the parser protocol, not certify a filesystem snapshot. A returned ID, tag,
//! logical size or allocation size is an observation, not proof of volume/scope,
//! reclaimable space, permission, or a file's suitability for cleanup.
//!
//! This module and its status fixtures perform no I/O, issue no Windows queries,
//! and are not reachable from the production scanner. Run:
//! `cargo test -p fadda-index batched_dir --locked`.

mod status;

const HEADER: usize = 88; // Offset of the variable UTF-16 name, not sizeof(C struct).
const MAX_PAGE: usize = 64 * 1024;
const MAX_NAME_BYTES: usize = 255 * 2; // Intentional bound for this synthetic NTFS lane.
const REPARSE_POINT: u32 = 0x0400;

#[derive(Debug, PartialEq, Eq)]
struct Entry {
    name: Vec<u16>,
    file_id: Option<[u8; 16]>,
    last_write_ticks: i64,
    logical_bytes: i64,
    reported_allocation_bytes: i64,
    attributes: u32,
    reparse_tag: Option<u32>,
}

impl Entry {
    fn is_dot_entry(&self) -> bool {
        matches!(self.name.as_slice(), [46] | [46, 46])
    }
}

#[derive(Debug, PartialEq, Eq)]
enum DecodeError {
    PageSize,
    Header,
    NameLength,
    NameCodeUnit,
    Offset,
    TrailingBytes,
    UnexpectedEvent,
    ExternalFailure,
}

fn field<const N: usize>(bytes: &[u8], start: usize) -> Result<[u8; N], DecodeError> {
    let end = start.checked_add(N).ok_or(DecodeError::Header)?;
    bytes
        .get(start..end)
        .and_then(|value| value.try_into().ok())
        .ok_or(DecodeError::Header)
}

fn decode_page(mut bytes: &[u8]) -> Result<Vec<Entry>, DecodeError> {
    if bytes.is_empty() || bytes.len() > MAX_PAGE {
        return Err(DecodeError::PageSize);
    }
    let mut entries = Vec::new();
    loop {
        let header = bytes.get(..HEADER).ok_or(DecodeError::Header)?;
        let next = usize::try_from(u32::from_le_bytes(field(header, 0)?))
            .map_err(|_| DecodeError::Offset)?;
        let name_len = usize::try_from(u32::from_le_bytes(field(header, 60)?))
            .map_err(|_| DecodeError::NameLength)?;
        if name_len == 0 || name_len > MAX_NAME_BYTES || name_len % 2 != 0 {
            return Err(DecodeError::NameLength);
        }
        let end = HEADER
            .checked_add(name_len)
            .ok_or(DecodeError::NameLength)?;
        let name_bytes = bytes.get(HEADER..end).ok_or(DecodeError::NameLength)?;
        let aligned_end = end.checked_add(7).ok_or(DecodeError::Offset)? & !7;
        if next == 0 {
            // The prototype permits optional tail alignment, not another record or spare capacity.
            if bytes.len() > aligned_end {
                return Err(DecodeError::TrailingBytes);
            }
        } else if next != aligned_end || next >= bytes.len() {
            return Err(DecodeError::Offset);
        }

        let mut name = Vec::with_capacity(name_len / 2);
        for &pair in name_bytes.as_chunks::<2>().0 {
            let unit = u16::from_le_bytes(pair);
            if unit == 0 {
                return Err(DecodeError::NameCodeUnit);
            }
            // Preserve the code units without requiring Unicode scalar validity.
            name.push(unit);
        }
        let attributes = u32::from_le_bytes(field(header, 56)?);
        let file_id: [u8; 16] = field(header, 72)?;
        entries.push(Entry {
            name,
            file_id: (file_id != [0; 16]).then_some(file_id),
            last_write_ticks: i64::from_le_bytes(field(header, 24)?),
            logical_bytes: i64::from_le_bytes(field(header, 40)?),
            reported_allocation_bytes: i64::from_le_bytes(field(header, 48)?),
            attributes,
            reparse_tag: if attributes & REPARSE_POINT != 0 {
                Some(u32::from_le_bytes(field(header, 68)?))
            } else {
                None
            },
        });
        if next == 0 {
            // This is only the end of the current buffer.
            return Ok(entries);
        }
        bytes = bytes.get(next..).ok_or(DecodeError::Offset)?;
    }
}

enum Event<'a> {
    Data(&'a [u8]),
    ExternalEnd,
    ExternalFailure,
}

#[derive(Debug, PartialEq, Eq)]
enum Output {
    Records(Vec<Entry>),
    // Parser protocol complete only; not proof of valid filesystem metadata or scope.
    Complete,
}

#[derive(Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    AwaitingEnd,
    Complete,
    Invalid,
}

#[derive(Default)]
struct Decoder {
    state: State,
}

impl Decoder {
    fn feed(&mut self, event: Event<'_>) -> Result<Output, DecodeError> {
        if self.state != State::AwaitingEnd {
            self.state = State::Invalid;
            return Err(DecodeError::UnexpectedEvent);
        }
        let output = match event {
            Event::Data(bytes) => decode_page(bytes).map(Output::Records),
            Event::ExternalEnd => {
                self.state = State::Complete;
                Ok(Output::Complete)
            }
            Event::ExternalFailure => Err(DecodeError::ExternalFailure),
        };
        if output.is_err() {
            self.state = State::Invalid;
        }
        output
    }
}

fn fabricate(name: &[u16], id: u128, attributes: u32, tag: u32) -> Vec<u8> {
    let mut bytes = vec![0; HEADER];
    bytes[24..32].copy_from_slice(&116_444_736_000_000_001i64.to_le_bytes());
    bytes[40..48].copy_from_slice(&321i64.to_le_bytes());
    bytes[48..56].copy_from_slice(&4096i64.to_le_bytes());
    bytes[56..60].copy_from_slice(&attributes.to_le_bytes());
    bytes[60..64].copy_from_slice(&((name.len() * 2) as u32).to_le_bytes());
    bytes[68..72].copy_from_slice(&tag.to_le_bytes());
    bytes[72..88].copy_from_slice(&id.to_le_bytes());
    for unit in name {
        bytes.extend(unit.to_le_bytes());
    }
    bytes
}

fn two_rows() -> Vec<u8> {
    let mut first = fabricate(&[b'a' as u16], 17, 0x20, 39);
    first.resize(96, 0xa5); // Padding values carry no meaning.
    first[..4].copy_from_slice(&96u32.to_le_bytes());
    first.extend(fabricate(&[0xd83d, 0xde42], 19, REPARSE_POINT, 0x8000_0000));
    first
}

#[test]
fn batched_dir_page_reads_documented_offsets_and_preserves_name_units() {
    let rows = decode_page(&two_rows()).unwrap();
    assert_eq!(
        rows[0],
        Entry {
            name: vec![b'a' as u16],
            file_id: Some(17u128.to_le_bytes()),
            last_write_ticks: 116_444_736_000_000_001,
            logical_bytes: 321,
            reported_allocation_bytes: 4096,
            attributes: 0x20,
            reparse_tag: None,
        },
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].name, [0xd83d, 0xde42]);
    assert_eq!(rows[1].file_id, Some(19u128.to_le_bytes()));
    assert_eq!(rows[1].reparse_tag, Some(0x8000_0000));
    let raw = fabricate(&[0xd800], 0, 0x20, 0);
    assert_eq!(decode_page(&raw).unwrap()[0].name, [0xd800]);
}

#[test]
fn batched_dir_page_preserves_dots_and_does_not_promote_an_unknown_id() {
    for name in [&[46u16][..], &[46u16, 46][..]] {
        let page = fabricate(name, 0, 0x10, 0);
        let rows = decode_page(&page).unwrap();
        assert!(rows[0].is_dot_entry());
        assert_eq!(rows[0].name.as_slice(), name);
        assert_eq!(rows[0].file_id, None);
    }
}

#[test]
fn batched_dir_page_checks_used_extent_and_name_length() {
    let row = fabricate(&[65], 1, 0x20, 0);
    assert_eq!(decode_page(&[]), Err(DecodeError::PageSize));
    assert_eq!(
        decode_page(&vec![0; MAX_PAGE + 1]),
        Err(DecodeError::PageSize)
    );
    assert_eq!(decode_page(&row[..HEADER - 1]), Err(DecodeError::Header));
    assert_eq!(
        decode_page(&row[..row.len() - 1]),
        Err(DecodeError::NameLength)
    );
    for len in [0u32, 1, 512, u32::MAX] {
        let mut malformed = row.clone();
        malformed[60..64].copy_from_slice(&len.to_le_bytes());
        assert_eq!(decode_page(&malformed), Err(DecodeError::NameLength));
    }
    assert_eq!(
        decode_page(&fabricate(&[0], 1, 0x20, 0)),
        Err(DecodeError::NameCodeUnit),
    );
}

#[test]
fn batched_dir_page_rejects_overlap_misalignment_and_fake_terminal_padding() {
    for next in [8u32, 88, 95, 104, u32::MAX] {
        let mut malformed = two_rows();
        malformed[..4].copy_from_slice(&next.to_le_bytes());
        assert_eq!(decode_page(&malformed), Err(DecodeError::Offset));
    }
    let mut page = two_rows();
    assert_eq!(
        decode_page(&page[..96 + HEADER - 1]),
        Err(DecodeError::Header)
    );
    page[..4].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(decode_page(&page), Err(DecodeError::TrailingBytes));
    let mut single = fabricate(&[65], 1, 0x20, 0);
    single.resize(96, 0x5a);
    assert_eq!(decode_page(&single).unwrap().len(), 1);
}

#[test]
fn batched_dir_page_requires_external_eof_and_never_completes_a_failed_stream() {
    let mut decoder = Decoder::default();
    let first = two_rows();
    let second = fabricate(&[66], 21, 0x20, 0);
    assert!(
        matches!(decoder.feed(Event::Data(&first)), Ok(Output::Records(rows)) if rows.len() == 2)
    );
    assert_eq!(decoder.state, State::AwaitingEnd);
    assert!(
        matches!(decoder.feed(Event::Data(&second)), Ok(Output::Records(rows)) if rows.len() == 1)
    );
    assert_eq!(decoder.feed(Event::ExternalEnd), Ok(Output::Complete));
    assert_eq!(decoder.state, State::Complete);
    assert_eq!(
        decoder.feed(Event::Data(&second)),
        Err(DecodeError::UnexpectedEvent)
    );
    assert_eq!(decoder.state, State::Invalid);

    let mut empty = Decoder::default();
    assert_eq!(empty.feed(Event::ExternalEnd), Ok(Output::Complete));
    let mut bad = Decoder::default();
    assert_eq!(bad.feed(Event::Data(&[])), Err(DecodeError::PageSize));
    assert_eq!(
        bad.feed(Event::ExternalEnd),
        Err(DecodeError::UnexpectedEvent)
    );
    let mut failed = Decoder::default();
    assert!(matches!(
        failed.feed(Event::Data(&first)),
        Ok(Output::Records(_))
    ));
    assert_eq!(
        failed.feed(Event::ExternalFailure),
        Err(DecodeError::ExternalFailure)
    );
    assert_eq!(
        failed.feed(Event::ExternalEnd),
        Err(DecodeError::UnexpectedEvent)
    );
}

#[test]
fn batched_dir_page_accepts_exact_capacity_and_rejects_every_truncated_prefix() {
    let valid = two_rows();
    for end in 0..valid.len() {
        assert!(decode_page(&valid[..end]).is_err(), "end {end}");
    }

    let mut page = Vec::with_capacity(MAX_PAGE);
    let mut regular = fabricate(&[65], 42, 0x20, 0);
    regular.resize(96, 0x5a);
    regular[..4].copy_from_slice(&96u32.to_le_bytes());
    for _ in 0..681 {
        page.extend_from_slice(&regular);
    }
    page.extend(fabricate(&[66; 36], 43, 0x20, 0));
    assert_eq!(page.len(), MAX_PAGE);
    assert_eq!(decode_page(&page).unwrap().len(), 682);
    assert_eq!(
        decode_page(&fabricate(&[65; 255], 44, 0x20, 0)).unwrap()[0]
            .name
            .len(),
        255
    );
    assert_eq!(
        decode_page(&fabricate(&[65; 256], 44, 0x20, 0)),
        Err(DecodeError::NameLength),
    );
}
