//! Read-only native NTFS identity inventory, with no content/cleanup or index-codec coupling.
//! A successful result proves bounded pagination completed, not a point-in-time snapshot.

#[cfg(any(windows, test))]
use std::collections::HashSet;

#[cfg(windows)]
mod windows;

pub const MODE_LABEL: &str = "USN_ENUM_BASELINE";

/// An explicitly chosen drive mount and identity previously obtained from Windows.
/// Constructing this validates the spelling only; enumeration re-verifies the live binding.
#[derive(Clone)]
pub struct SelectedVolume {
    letter: u8,
    guid_root: String,
    serial: u32,
}

impl SelectedVolume {
    pub fn new(
        drive_root: &str,
        guid_root: &str,
        expected_serial: u32,
    ) -> Result<Self, Unavailable> {
        let [letter, b':', b'\\'] = drive_root.as_bytes() else {
            return Err(Unavailable::InvalidSelection);
        };
        let canonical = guid_root.to_ascii_lowercase();
        let body = canonical
            .strip_prefix(r"\\?\volume{")
            .and_then(|s| s.strip_suffix("}\\"))
            .ok_or(Unavailable::InvalidSelection)?;
        let guid_valid = body.len() == 36
            && body.bytes().enumerate().all(|(i, byte)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    byte == b'-'
                } else {
                    byte.is_ascii_hexdigit()
                }
            });
        if !letter.is_ascii_alphabetic() || !guid_valid || expected_serial == 0 {
            return Err(Unavailable::InvalidSelection);
        }
        Ok(Self {
            letter: letter.to_ascii_uppercase(),
            guid_root: guid_root.to_owned(),
            serial: expected_serial,
        })
    }

    pub fn drive_letter(&self) -> u8 {
        self.letter
    }
    pub fn guid_root(&self) -> &str {
        &self.guid_root
    }
    pub fn expected_serial(&self) -> u32 {
        self.serial
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub page_bytes: usize,
    pub max_calls: usize,
    pub max_bytes: usize,
    pub max_records: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            page_bytes: 64 * 1024,
            max_calls: 4096,
            max_bytes: 128 * 1024 * 1024,
            max_records: 1_000_000,
        }
    }
}

impl Limits {
    fn validate(self) -> Result<(), Unavailable> {
        if !(4096..=256 * 1024).contains(&self.page_bytes)
            || !(1..=8192).contains(&self.max_calls)
            || !(self.page_bytes..=256 * 1024 * 1024).contains(&self.max_bytes)
            || !(1..=1_000_000).contains(&self.max_records)
        {
            return Err(Unavailable::InvalidLimits);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileId {
    Ntfs64(u64),
    Extended128([u8; 16]),
}

/// Metadata only. The name is a native UTF-16 leaf, not a path.
/// Neither logical/allocated size nor evidence of safe deletion is present.
#[derive(Debug, PartialEq, Eq)]
pub struct Record {
    pub id: FileId,
    pub parent: FileId,
    pub minor: u16,
    pub last_usn: i64,
    pub attributes: u32,
    pub name: Vec<u16>,
}

pub struct Inventory {
    records: Vec<Record>,
}

impl Inventory {
    pub fn mode_label(&self) -> &'static str {
        MODE_LABEL
    }
    pub fn records(&self) -> &[Record] {
        &self.records
    }
    pub fn into_records(self) -> Vec<Record> {
        self.records
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeStage {
    VerifyMount,
    OpenVolume,
    Enumerate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeProblem {
    PermissionDenied,
    Unsupported,
    RequestRejected,
    BufferLimit,
    JournalUnavailable,
    UnverifiedEnd,
    Other,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Unavailable {
    InvalidSelection,
    InvalidLimits,
    NotLocalNtfs,
    IdentityChanged,
    UnsupportedPlatform,
    Cancelled,
    Native {
        stage: NativeStage,
        reason: NativeProblem,
        code: u32,
    },
    Malformed,
    UnsupportedMajor(u16),
    StalledCursor,
    DuplicateIdentity,
    Budget,
    Empty,
}

#[cfg(any(windows, test))]
pub(crate) fn native_error(stage: NativeStage, code: u32) -> Unavailable {
    let reason = match code {
        5 | 1314 => NativeProblem::PermissionDenied,
        1 | 50 => NativeProblem::Unsupported,
        87 => NativeProblem::RequestRejected,
        122 | 234 => NativeProblem::BufferLimit,
        1178 | 1179 => NativeProblem::JournalUnavailable,
        38 => NativeProblem::UnverifiedEnd,
        _ => NativeProblem::Other,
    };
    Unavailable::Native {
        stage,
        reason,
        code,
    }
}

/// Enumerate the explicitly selected local NTFS drive as the current process.
/// Never elevates, enables a journal, or reads file data. No partial inventory is
/// returned on errors, limits, identity changes, or cancellation. Cancellation
/// is cooperative between kernel calls and records, not an interrupt of a call.
pub fn enumerate_ntfs(
    selection: &SelectedVolume,
    limits: Limits,
    mut cancelled: impl FnMut() -> bool,
) -> Result<Inventory, Unavailable> {
    if cancelled() {
        return Err(Unavailable::Cancelled);
    }
    limits.validate()?;
    #[cfg(windows)]
    {
        windows::scan(selection, limits, cancelled).map(|records| Inventory { records })
    }
    #[cfg(not(windows))]
    {
        let _ = selection;
        Err(Unavailable::UnsupportedPlatform)
    }
}

#[cfg(any(windows, test))]
pub(crate) enum Reply {
    Page(Vec<u8>),
    // Empty/short output and arbitrary errors must not become End.
    End,
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy)]
pub(crate) struct Budget {
    pub(crate) calls: usize,
    pub(crate) bytes: usize,
    pub(crate) records: usize,
}

#[cfg(any(windows, test))]
fn bytes_at<const N: usize>(buf: &[u8], at: usize) -> Result<[u8; N], Unavailable> {
    let end = at.checked_add(N).ok_or(Unavailable::Malformed)?;
    buf.get(at..end)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(Unavailable::Malformed)
}

#[cfg(any(windows, test))]
pub(crate) fn decode_page(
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

#[cfg(any(windows, test))]
pub(crate) fn enumerate(
    mut read: impl FnMut(u64) -> Result<Reply, Unavailable>,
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
        let Reply::Page(bytes) = reply? else {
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
