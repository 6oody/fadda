//! HELD: private byte-only candidate completeness receipt and pure merge.
//! No IO, file handles, raw volume reads, persistent publication, or callsites.
//! These types describe evidence a future acquisition issuer must prove;
//! checksums are consistency/integrity, not authenticity or cleanup authority.
use crate::smart::{classify_file_candidate, should_track_mft_file, MAX_TRACKED_FILES};
use fadda_core::{sha256, SmartFileCategory};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const MAGIC: &[u8; 8] = b"FADDCAN1";
const VERSION: u32 = 1;
const HEADER: usize = 221;
const FOOTER: usize = 32;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_LEAF_BYTES: usize = 1020;
const MAX_LEAF_UTF16: usize = 255;
const MAX_PATH_UTF16: usize = 32_767;
const COMPLETE_CENSUS: u8 = 1;
const EXACT_ORDINARY_SINGLE_LINK: u8 = 0b111;
// Semantic policy identifier, NOT a source formatting hash. Change whenever
// admitted candidate/identity/name/ranking semantics change.
const POLICY: &[u8] = b"fadda-candidate-complete-v1;track-and-classify-stage9;min=1048576;special-min=262144;cap=6000;full-set-only;exact-ordinary-single-link;full-frn-sequence;strict-leaf-and-reconstructed-native-path;categories=log,installer,archive,large;no-cleanup-authority";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refuse {
    Binding,
    Header,
    Integrity,
    Bounds,
    Capped,
    UnknownCensus,
    RowIdentity,
    ParentIdentity,
    NameOrPolicy,
    DuplicateIdentityOrPath,
    JournalOrCursor,
    MissingOrPartialSnapshot,
}

fn nz32(v: &[u8; 32]) -> bool {
    v.iter().any(|&b| b != 0)
}
fn full_frn(v: u64) -> bool {
    v != 0 && (v >> 48) != 0
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Binding {
    scope_sha: [u8; 32],
    v6_sha: [u8; 32], // SHA256 of exact serialized V6 bytes including CRC
    policy_sha: [u8; 32],
    epoch_sha: [u8; 32],
    volume_serial: u64,
    root_frn: u64,
    journal_id: u64,
    cursor: i64,
}

impl Binding {
    fn new(
        scope_sha: [u8; 32],
        v6_sha: [u8; 32],
        volume_serial: u64,
        root_frn: u64,
        journal_id: u64,
        cursor: i64,
    ) -> Result<Self, Refuse> {
        let mut b = Self {
            scope_sha,
            v6_sha,
            policy_sha: sha256(POLICY),
            epoch_sha: [0; 32],
            volume_serial,
            root_frn,
            journal_id,
            cursor,
        };
        b.epoch_sha = b.derived_epoch();
        b.validate()?;
        Ok(b)
    }
    // V6 has no random generation nonce. Derive a deterministic epoch from
    // the trusted exact V6/generation binding; never accept an epoch claimed
    // only by the bytes being decoded.
    fn derived_epoch(&self) -> [u8; 32] {
        let mut bytes = b"fadda-candidate-pair-epoch-v1\0".to_vec();
        bytes.extend_from_slice(&self.scope_sha);
        bytes.extend_from_slice(&self.v6_sha);
        bytes.extend_from_slice(&self.policy_sha);
        bytes.extend_from_slice(&self.volume_serial.to_le_bytes());
        bytes.extend_from_slice(&self.root_frn.to_le_bytes());
        bytes.extend_from_slice(&self.journal_id.to_le_bytes());
        bytes.extend_from_slice(&self.cursor.to_le_bytes());
        sha256(&bytes)
    }
    fn validate(&self) -> Result<(), Refuse> {
        if !nz32(&self.scope_sha)
            || !nz32(&self.v6_sha)
            || self.policy_sha != sha256(POLICY)
            || self.epoch_sha != self.derived_epoch()
            || self.volume_serial == 0
            || !full_frn(self.root_frn)
            || self.journal_id == 0
            || self.cursor < 0
        {
            return Err(Refuse::Binding);
        }
        Ok(())
    }
    fn same_policy_scope(&self, other: &Self) -> bool {
        self.scope_sha == other.scope_sha
            && self.policy_sha == other.policy_sha
            && self.volume_serial == other.volume_serial
            && self.root_frn == other.root_frn
            && self.journal_id == other.journal_id
    }
}

#[derive(Clone, Debug)]
struct ParentEvidence {
    frn: u64,
    native_path: String, // exact canonical native spelling independently verified
    identity_and_ordinary: bool,
    exact_name_and_namespace: bool,
}
#[derive(Clone, Debug)]
struct ParentCatalog {
    scope_sha: [u8; 32],
    root_frn: u64,
    root_path: String,
    parents: BTreeMap<u64, ParentEvidence>,
}

fn clean_leaf(name: &str) -> bool {
    if name.is_empty()
        || name.len() > MAX_LEAF_BYTES
        || name.encode_utf16().count() > MAX_LEAF_UTF16
        || name == "."
        || name == ".."
        || name.ends_with('.')
        || name.ends_with(' ')
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    for prefix in ["COM", "LPT"] {
        if let Some(digit) = stem.strip_prefix(prefix) {
            if matches!(
                digit,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            ) {
                return false;
            }
        }
    }
    true
}
fn strict_root(root: &str) -> bool {
    matches!(root.as_bytes(), [letter,b':',b'\\'] if letter.is_ascii_uppercase())
}
fn path_sha(native: &str) -> Result<[u8; 32], Refuse> {
    if native.encode_utf16().count() > MAX_PATH_UTF16 {
        return Err(Refuse::Bounds);
    }
    let bytes: Vec<u8> = native
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    Ok(sha256(&bytes))
}
impl ParentCatalog {
    fn check_scope(&self, binding: &Binding) -> Result<(), Refuse> {
        if self.scope_sha != binding.scope_sha
            || self.root_frn != binding.root_frn
            || !strict_root(&self.root_path)
        {
            return Err(Refuse::Binding);
        }
        let root = self
            .parents
            .get(&self.root_frn)
            .ok_or(Refuse::ParentIdentity)?;
        if root.native_path != self.root_path
            || root.frn != self.root_frn
            || !root.identity_and_ordinary
            || !root.exact_name_and_namespace
        {
            return Err(Refuse::ParentIdentity);
        }
        Ok(())
    }
    fn checked_parent(&self, frn: u64) -> Result<&ParentEvidence, Refuse> {
        let p = self.parents.get(&frn).ok_or(Refuse::ParentIdentity)?;
        if p.frn != frn || !full_frn(frn) || !p.identity_and_ordinary || !p.exact_name_and_namespace
        {
            return Err(Refuse::ParentIdentity);
        }
        let rest = p
            .native_path
            .strip_prefix(&self.root_path)
            .ok_or(Refuse::ParentIdentity)?;
        if (frn == self.root_frn) != rest.is_empty()
            || (!rest.is_empty() && !rest.split('\\').all(clean_leaf))
        {
            return Err(Refuse::ParentIdentity);
        }
        let _ = path_sha(&p.native_path)?;
        Ok(p)
    }
    fn joined(&self, parent: u64, leaf: &str) -> Result<String, Refuse> {
        if !clean_leaf(leaf) {
            return Err(Refuse::NameOrPolicy);
        }
        let p = self.checked_parent(parent)?;
        let mut joined = p.native_path.clone();
        if !joined.ends_with('\\') {
            joined.push('\\');
        }
        joined.push_str(leaf);
        let _ = path_sha(&joined)?;
        Ok(joined)
    }
}

fn category_code(c: SmartFileCategory) -> Option<u8> {
    match c {
        SmartFileCategory::LogOrDump => Some(1),
        SmartFileCategory::OldInstaller => Some(2),
        SmartFileCategory::ArchiveOrBackup => Some(3),
        SmartFileCategory::LargeForgotten => Some(4),
        _ => None,
    }
}
fn decode_category(c: u8) -> Result<SmartFileCategory, Refuse> {
    match c {
        1 => Ok(SmartFileCategory::LogOrDump),
        2 => Ok(SmartFileCategory::OldInstaller),
        3 => Ok(SmartFileCategory::ArchiveOrBackup),
        4 => Ok(SmartFileCategory::LargeForgotten),
        _ => Err(Refuse::NameOrPolicy),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CandidateRow {
    file_frn: u64,
    parent_frn: u64,
    logical_bytes: u64,
    mtime_secs: u64,
    link_count: u32,
    identity_flags: u8,
    category: SmartFileCategory,
    leaf: String,
    full_path_sha: [u8; 32],
}
impl CandidateRow {
    fn validate(&self, catalog: &ParentCatalog) -> Result<(), Refuse> {
        // Issuer must independently establish actual file ID and link count.
        // Do not derive 1 from a failed identity query or extra_hardlinks==0.
        if !full_frn(self.file_frn)
            || !full_frn(self.parent_frn)
            || self.file_frn == self.parent_frn
            || catalog.parents.contains_key(&self.file_frn)
            || self.link_count != 1
            || self.identity_flags != EXACT_ORDINARY_SINGLE_LINK
        {
            return Err(Refuse::RowIdentity);
        }
        let joined = catalog.joined(self.parent_frn, &self.leaf)?;
        if self.full_path_sha != path_sha(&joined)?
            || !should_track_mft_file(&self.leaf, self.logical_bytes)
            || classify_file_candidate(&self.leaf, Path::new(&joined), self.logical_bytes)
                != Some(self.category)
            || category_code(self.category).is_none()
        {
            return Err(Refuse::NameOrPolicy);
        }
        Ok(())
    }
}

fn verify_parent_set(
    parents: impl IntoIterator<Item = u64>,
    catalog: &ParentCatalog,
) -> Result<(), Refuse> {
    let mut used = BTreeMap::new();
    for frn in parents {
        let parent = catalog.checked_parent(frn)?;
        let key = parent.native_path.to_ascii_lowercase();
        if let Some(previous) = used.insert(key, frn) {
            if previous != frn {
                return Err(Refuse::ParentIdentity);
            }
        }
    }
    Ok(())
}

fn verify_rows(rows: &[CandidateRow], catalog: &ParentCatalog) -> Result<(), Refuse> {
    if rows.len() > MAX_TRACKED_FILES {
        return Err(Refuse::Capped);
    }
    verify_parent_set(rows.iter().map(|row| row.parent_frn), catalog)?;
    let mut ids = BTreeSet::new();
    let mut paths = BTreeSet::new();
    let mut leaf_keys = BTreeSet::new();
    for row in rows {
        row.validate(catalog)?;
        // ASCII conflict detection is conservative additional validation.
        // NTFS collation/non-ASCII aliases and exact name resolution must also
        // be independently certified by the parent/row issuer.
        if !ids.insert(row.file_frn)
            || !paths.insert(row.full_path_sha)
            || !leaf_keys.insert((row.parent_frn, row.leaf.to_ascii_lowercase()))
        {
            return Err(Refuse::DuplicateIdentityOrPath);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CensusWitness {
    Complete { eligible: u32 },
    Capped { eligible_lower_bound: u32 },
    Unknown,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct CompleteReceipt {
    binding: Binding,
    eligible: u32,
    rows: Vec<CandidateRow>, // sorted by full file FRN, not display size
}
impl CompleteReceipt {
    fn new(
        binding: Binding,
        census: CensusWitness,
        mut rows: Vec<CandidateRow>,
        catalog: &ParentCatalog,
    ) -> Result<Self, Refuse> {
        binding.validate()?;
        catalog.check_scope(&binding)?;
        let eligible = match census {
            CensusWitness::Complete { eligible } => eligible,
            CensusWitness::Capped { .. } => return Err(Refuse::Capped),
            CensusWitness::Unknown => return Err(Refuse::UnknownCensus),
        };
        if eligible as usize > MAX_TRACKED_FILES {
            return Err(Refuse::Capped);
        }
        if eligible as usize != rows.len() {
            return Err(Refuse::UnknownCensus);
        }
        verify_rows(&rows, catalog)?;
        rows.sort_by_key(|r| r.file_frn);
        Ok(Self {
            binding,
            eligible,
            rows,
        })
    }
}

fn encode(receipt: &CompleteReceipt, catalog: &ParentCatalog) -> Result<Vec<u8>, Refuse> {
    receipt.binding.validate()?;
    catalog.check_scope(&receipt.binding)?;
    if receipt.eligible as usize != receipt.rows.len() {
        return Err(Refuse::UnknownCensus);
    }
    verify_rows(&receipt.rows, catalog)?;
    if !receipt
        .rows
        .windows(2)
        .all(|pair| pair[0].file_frn < pair[1].file_frn)
    {
        return Err(Refuse::DuplicateIdentityOrPath);
    }
    let mut payload = Vec::new();
    for row in &receipt.rows {
        payload.extend_from_slice(&row.file_frn.to_le_bytes());
        payload.extend_from_slice(&row.parent_frn.to_le_bytes());
        payload.extend_from_slice(&row.logical_bytes.to_le_bytes());
        payload.extend_from_slice(&row.mtime_secs.to_le_bytes());
        payload.extend_from_slice(&row.link_count.to_le_bytes());
        payload.push(row.identity_flags);
        payload.push(category_code(row.category).ok_or(Refuse::NameOrPolicy)?);
        let n = u16::try_from(row.leaf.len()).map_err(|_| Refuse::Bounds)?;
        payload.extend_from_slice(&n.to_le_bytes());
        payload.extend_from_slice(&row.full_path_sha);
        payload.extend_from_slice(row.leaf.as_bytes());
        if payload.len() > MAX_BYTES - HEADER - FOOTER {
            return Err(Refuse::Bounds);
        }
    }
    let b = &receipt.binding;
    let mut bytes = Vec::with_capacity(HEADER + payload.len() + FOOTER);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&VERSION.to_le_bytes());
    bytes.extend_from_slice(&(HEADER as u32).to_le_bytes());
    for digest in [&b.scope_sha, &b.v6_sha, &b.policy_sha, &b.epoch_sha] {
        bytes.extend_from_slice(digest);
    }
    bytes.extend_from_slice(&b.volume_serial.to_le_bytes());
    bytes.extend_from_slice(&b.root_frn.to_le_bytes());
    bytes.extend_from_slice(&b.journal_id.to_le_bytes());
    bytes.extend_from_slice(&b.cursor.to_le_bytes());
    bytes.push(COMPLETE_CENSUS);
    bytes.extend_from_slice(&receipt.eligible.to_le_bytes());
    bytes.extend_from_slice(&(receipt.rows.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&sha256(&payload));
    if bytes.len() != HEADER {
        return Err(Refuse::Header);
    }
    bytes.extend_from_slice(&payload);
    let body_sha = sha256(&bytes);
    bytes.extend_from_slice(&body_sha);
    Ok(bytes)
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}
impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], Refuse> {
        let end = self.pos.checked_add(n).ok_or(Refuse::Bounds)?;
        let part = self.bytes.get(self.pos..end).ok_or(Refuse::Bounds)?;
        self.pos = end;
        Ok(part)
    }
    fn arr<const N: usize>(&mut self) -> Result<[u8; N], Refuse> {
        self.take(N)?.try_into().map_err(|_| Refuse::Bounds)
    }
    fn u8(&mut self) -> Result<u8, Refuse> {
        Ok(self.arr::<1>()?[0])
    }
    fn u16(&mut self) -> Result<u16, Refuse> {
        Ok(u16::from_le_bytes(self.arr()?))
    }
    fn u32(&mut self) -> Result<u32, Refuse> {
        Ok(u32::from_le_bytes(self.arr()?))
    }
    fn u64(&mut self) -> Result<u64, Refuse> {
        Ok(u64::from_le_bytes(self.arr()?))
    }
    fn i64(&mut self) -> Result<i64, Refuse> {
        Ok(i64::from_le_bytes(self.arr()?))
    }
    fn ended(&self) -> bool {
        self.pos == self.bytes.len()
    }
}

fn decode(
    bytes: Option<&[u8]>,
    expected: &Binding,
    catalog: &ParentCatalog,
) -> Result<CompleteReceipt, Refuse> {
    expected.validate()?;
    catalog.check_scope(expected)?;
    let bytes = bytes.ok_or(Refuse::UnknownCensus)?;
    if bytes.len() < HEADER + FOOTER || bytes.len() > MAX_BYTES {
        return Err(Refuse::Bounds);
    }
    let (body, footer) = bytes.split_at(bytes.len() - FOOTER);
    if footer != sha256(body).as_slice() {
        return Err(Refuse::Integrity);
    }
    let mut r = Reader::new(body);
    if r.take(MAGIC.len())? != MAGIC || r.u32()? != VERSION || r.u32()? != HEADER as u32 {
        return Err(Refuse::Header);
    }
    let binding = Binding {
        scope_sha: r.arr()?,
        v6_sha: r.arr()?,
        policy_sha: r.arr()?,
        epoch_sha: r.arr()?,
        volume_serial: r.u64()?,
        root_frn: r.u64()?,
        journal_id: r.u64()?,
        cursor: r.i64()?,
    };
    binding.validate()?;
    if &binding != expected {
        return Err(Refuse::Binding);
    }
    if r.u8()? != COMPLETE_CENSUS {
        return Err(Refuse::UnknownCensus);
    }
    let eligible = r.u32()?;
    let row_count = r.u32()?;
    let payload_len = r.u32()? as usize;
    let payload_sha = r.arr::<32>()?;
    if eligible as usize > MAX_TRACKED_FILES || row_count as usize > MAX_TRACKED_FILES {
        return Err(Refuse::Capped);
    }
    if eligible != row_count {
        return Err(Refuse::UnknownCensus);
    }
    if r.pos != HEADER || payload_len > MAX_BYTES - HEADER - FOOTER {
        return Err(Refuse::Bounds);
    }
    let payload = r.take(payload_len)?;
    if !r.ended() || sha256(payload) != payload_sha {
        return Err(Refuse::Integrity);
    }
    // Maximum row count and payload length checked before allocations.
    let mut rows = Vec::with_capacity(row_count as usize);
    let mut pr = Reader::new(payload);
    let mut last = 0u64;
    for _ in 0..row_count {
        let file_frn = pr.u64()?;
        if file_frn <= last {
            return Err(Refuse::DuplicateIdentityOrPath);
        }
        last = file_frn;
        let parent_frn = pr.u64()?;
        let logical_bytes = pr.u64()?;
        let mtime_secs = pr.u64()?;
        let link_count = pr.u32()?;
        let identity_flags = pr.u8()?;
        let category = decode_category(pr.u8()?)?;
        let leaf_len = pr.u16()? as usize;
        if leaf_len == 0 || leaf_len > MAX_LEAF_BYTES {
            return Err(Refuse::Bounds);
        }
        let full_path_sha = pr.arr()?;
        let leaf = std::str::from_utf8(pr.take(leaf_len)?)
            .map_err(|_| Refuse::NameOrPolicy)?
            .to_owned();
        rows.push(CandidateRow {
            file_frn,
            parent_frn,
            logical_bytes,
            mtime_secs,
            link_count,
            identity_flags,
            category,
            leaf,
            full_path_sha,
        });
    }
    if !pr.ended() {
        return Err(Refuse::Bounds);
    }
    CompleteReceipt::new(binding, CensusWitness::Complete { eligible }, rows, catalog)
}

#[derive(Clone, Debug)]
struct JournalProof {
    source_epoch: [u8; 32],
    scope_sha: [u8; 32],
    volume_serial: u64,
    root_frn: u64,
    journal_id: u64,
    start_cursor: i64,
    through_cursor: i64,
    current_after_restat: i64,
    all_required_reasons_covered: bool,
    ordered_complete_pages_and_terminal: bool,
    no_unsupported_topology_reparse_or_link_event: bool,
    dirty_parents: BTreeSet<u64>,
}
#[derive(Clone, Debug)]
struct ParentSnapshot {
    parent_frn: u64,
    exact_parent_path_sha: [u8; 32],
    iteration_and_every_metadata_proven: bool,
    ordinary_single_link_namespace_proven: bool,
    through_cursor: i64,
    rows: Vec<CandidateRow>, // all currently eligible direct files in this parent
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct CurrentProjection {
    source_binding: Binding,
    through_cursor: i64,
    eligible: u32,
    rows: Vec<CandidateRow>,
}

fn replace_dirty_parents(
    base: Option<&CompleteReceipt>,
    expected: &Binding,
    old_catalog: &ParentCatalog,
    current_catalog: &ParentCatalog,
    journal: &JournalProof,
    snapshots: &[ParentSnapshot],
) -> Result<CurrentProjection, Refuse> {
    let base = base.ok_or(Refuse::UnknownCensus)?;
    expected.validate()?;
    if &base.binding != expected {
        return Err(Refuse::Binding);
    }
    old_catalog.check_scope(expected)?;
    current_catalog.check_scope(expected)?;
    verify_rows(&base.rows, old_catalog)?;
    if base.eligible as usize != base.rows.len() {
        return Err(Refuse::UnknownCensus);
    }
    if old_catalog.root_path != current_catalog.root_path
        || journal.source_epoch != expected.epoch_sha
        || journal.scope_sha != expected.scope_sha
        || journal.volume_serial != expected.volume_serial
        || journal.root_frn != expected.root_frn
        || journal.journal_id != expected.journal_id
        || journal.start_cursor != expected.cursor
        || journal.through_cursor < journal.start_cursor
        || journal.current_after_restat != journal.through_cursor
        || (journal.through_cursor == journal.start_cursor && !journal.dirty_parents.is_empty())
        || !journal.all_required_reasons_covered
        || !journal.ordered_complete_pages_and_terminal
        || !journal.no_unsupported_topology_reparse_or_link_event
    {
        return Err(Refuse::JournalOrCursor);
    }
    let mut seen = BTreeSet::new();
    let mut replacements = Vec::new();
    for snap in snapshots {
        if !journal.dirty_parents.contains(&snap.parent_frn)
            || !seen.insert(snap.parent_frn)
            || !snap.iteration_and_every_metadata_proven
            || !snap.ordinary_single_link_namespace_proven
            || snap.through_cursor != journal.through_cursor
            || snap
                .rows
                .iter()
                .any(|row| row.parent_frn != snap.parent_frn)
        {
            return Err(Refuse::MissingOrPartialSnapshot);
        }
        let before = old_catalog.checked_parent(snap.parent_frn)?;
        let after = current_catalog.checked_parent(snap.parent_frn)?;
        // Narrow ordinary-file-only update: no directory rename/move/delete.
        if before.native_path != after.native_path
            || snap.exact_parent_path_sha != path_sha(&after.native_path)?
        {
            return Err(Refuse::ParentIdentity);
        }
        if replacements.len().saturating_add(snap.rows.len()) > MAX_TRACKED_FILES {
            return Err(Refuse::Capped);
        }
        replacements.extend(snap.rows.iter().cloned());
    }
    if seen != journal.dirty_parents {
        return Err(Refuse::MissingOrPartialSnapshot);
    }
    let mut rows: Vec<_> = base
        .rows
        .iter()
        .filter(|row| !journal.dirty_parents.contains(&row.parent_frn))
        .cloned()
        .collect();
    if rows.len().saturating_add(replacements.len()) > MAX_TRACKED_FILES {
        return Err(Refuse::Capped);
    }
    rows.extend(replacements);
    verify_parent_set(
        rows.iter()
            .map(|row| row.parent_frn)
            .chain(journal.dirty_parents.iter().copied()),
        current_catalog,
    )?;
    verify_rows(&rows, current_catalog)?;
    rows.sort_by_key(|row| row.file_frn);
    Ok(CurrentProjection {
        source_binding: expected.clone(),
        through_cursor: journal.through_cursor,
        eligible: rows.len() as u32,
        rows,
    })
}

impl CurrentProjection {
    // Byte-only future pair binding; does not write or serialize V6.
    // Caller must independently supply the exact verified new V6 generation.
    fn bind_next(&self, next: Binding, catalog: &ParentCatalog) -> Result<CompleteReceipt, Refuse> {
        next.validate()?;
        if !self.source_binding.same_policy_scope(&next)
            || next.cursor != self.through_cursor
            || (next.cursor != self.source_binding.cursor
                && next.v6_sha == self.source_binding.v6_sha)
        {
            return Err(Refuse::Binding);
        }
        CompleteReceipt::new(
            next,
            CensusWitness::Complete {
                eligible: self.eligible,
            },
            self.rows.clone(),
            catalog,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MIB: u64 = 1024 * 1024;
    const KIB256: u64 = 256 * 1024;
    fn id(n: u64) -> u64 {
        (3u64 << 48) | n
    }
    fn binding() -> Binding {
        Binding::new([1; 32], [2; 32], 3, id(5), 4, 100).unwrap()
    }
    fn catalog() -> ParentCatalog {
        let mut parents = BTreeMap::new();
        for (record, path) in [
            (5, r"X:\"),
            (10, r"X:\Alpha"),
            (20, r"X:\Beta"),
            (30, r"X:\Gamma"),
        ] {
            let frn = id(record);
            parents.insert(
                frn,
                ParentEvidence {
                    frn,
                    native_path: path.into(),
                    identity_and_ordinary: true,
                    exact_name_and_namespace: true,
                },
            );
        }
        ParentCatalog {
            scope_sha: [1; 32],
            root_frn: id(5),
            root_path: r"X:\".into(),
            parents,
        }
    }
    fn row(
        cat: &ParentCatalog,
        file: u64,
        parent: u64,
        leaf: &str,
        size: u64,
        mtime: u64,
    ) -> CandidateRow {
        let joined = cat.joined(id(parent), leaf).unwrap();
        CandidateRow {
            file_frn: id(file),
            parent_frn: id(parent),
            logical_bytes: size,
            mtime_secs: mtime,
            link_count: 1,
            identity_flags: EXACT_ORDINARY_SINGLE_LINK,
            category: classify_file_candidate(leaf, Path::new(&joined), size).unwrap(),
            leaf: leaf.into(),
            full_path_sha: path_sha(&joined).unwrap(),
        }
    }
    fn base(rows: Vec<CandidateRow>, cat: &ParentCatalog) -> CompleteReceipt {
        CompleteReceipt::new(
            binding(),
            CensusWitness::Complete {
                eligible: rows.len() as u32,
            },
            rows,
            cat,
        )
        .unwrap()
    }
    fn rehash(bytes: &mut [u8], payload: bool) {
        let end = bytes.len() - FOOTER;
        if payload {
            let ph = sha256(&bytes[HEADER..end]);
            bytes[189..221].copy_from_slice(&ph);
        }
        let bh = sha256(&bytes[..end]);
        bytes[end..].copy_from_slice(&bh);
    }
    fn journal(parents: &[u64]) -> JournalProof {
        let b = binding();
        JournalProof {
            source_epoch: b.epoch_sha,
            scope_sha: b.scope_sha,
            volume_serial: b.volume_serial,
            root_frn: b.root_frn,
            journal_id: b.journal_id,
            start_cursor: b.cursor,
            through_cursor: 101,
            current_after_restat: 101,
            all_required_reasons_covered: true,
            ordered_complete_pages_and_terminal: true,
            no_unsupported_topology_reparse_or_link_event: true,
            dirty_parents: parents.iter().map(|&p| id(p)).collect(),
        }
    }
    fn snap(cat: &ParentCatalog, parent: u64, rows: Vec<CandidateRow>) -> ParentSnapshot {
        ParentSnapshot {
            parent_frn: id(parent),
            exact_parent_path_sha: path_sha(&cat.parents[&id(parent)].native_path).unwrap(),
            iteration_and_every_metadata_proven: true,
            ordinary_single_link_namespace_proven: true,
            through_cursor: 101,
            rows,
        }
    }
    #[test]
    fn byte_codec_complete_known_zero_and_exact_unicode_roundtrip() {
        assert_eq!(MAX_TRACKED_FILES, 6000);
        assert_eq!(
            sha256(b"abc"),
            [
                0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
                0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
                0xf2, 0x00, 0x15, 0xad,
            ]
        );
        let cat = catalog();
        let zero = base(vec![], &cat);
        let zb = encode(&zero, &cat).unwrap();
        assert_eq!(zb.len(), HEADER + FOOTER);
        assert_eq!(decode(Some(&zb), &binding(), &cat), Ok(zero));
        assert_eq!(decode(None, &binding(), &cat), Err(Refuse::UnknownCensus));
        assert!(decode(Some(&[]), &binding(), &cat).is_err());
        let a = row(&cat, 1000, 10, "سجل-😀.log", KIB256, 6);
        let b = row(&cat, 1001, 20, "existing.bin", 2 * MIB, 7);
        let receipt = base(vec![b.clone(), a.clone()], &cat);
        assert_eq!(receipt.rows, vec![a.clone(), b.clone()]);
        let encoded = encode(&receipt, &cat).unwrap();
        assert_eq!(
            encoded.len(),
            HEADER + FOOTER + 2 * 72 + a.leaf.len() + b.leaf.len()
        );
        assert_eq!(&encoded[..8], MAGIC);
        assert_eq!(
            decode(Some(&encoded), &binding(), &cat),
            Ok(receipt.clone())
        );
        assert_eq!(encode(&receipt, &cat).unwrap(), encoded);
        assert_eq!(receipt.binding.epoch_sha, binding().derived_epoch());
        // Independent byte-layout golden generated without this Rust codec.
        let golden = base(vec![row(&cat, 1000, 10, "file.log", KIB256, 1)], &cat);
        let exact = encode(&golden, &cat).unwrap();
        assert_eq!(exact.len(), 333);
        assert_eq!(
            fadda_core::sha256_hex(&exact),
            "26831c99ab0c63da33f6de1a73fe130a711b28c45366fa43322d003ef4cf169f"
        );
        assert_eq!(
            fadda_core::sha256_hex(POLICY),
            "77fc94aea4725de7ed10f1a5c8b6a11eee4eaf33c214afe13a06bf2aae79f53f"
        );
    }

    #[test]
    fn codec_rejects_wrong_independent_binding_epoch_policy_and_uncertain_census() {
        let cat = catalog();
        let b = binding();
        let receipt = base(vec![row(&cat, 1000, 10, "file.log", KIB256, 1)], &cat);
        let bytes = encode(&receipt, &cat).unwrap();
        for wrong in [
            Binding::new([1; 32], [9; 32], 3, id(5), 4, 100).unwrap(),
            Binding::new([9; 32], [2; 32], 3, id(5), 4, 100).unwrap(),
            Binding::new([1; 32], [2; 32], 9, id(5), 4, 100).unwrap(),
            Binding::new([1; 32], [2; 32], 3, id(6), 4, 100).unwrap(),
            Binding::new([1; 32], [2; 32], 3, id(5), 9, 100).unwrap(),
            Binding::new([1; 32], [2; 32], 3, id(5), 4, 101).unwrap(),
        ] {
            assert_eq!(decode(Some(&bytes), &wrong, &cat), Err(Refuse::Binding));
        }
        let mut wrong = b.clone();
        wrong.policy_sha = [3; 32];
        assert_eq!(decode(Some(&bytes), &wrong, &cat), Err(Refuse::Binding));
        let mut wrong = b.clone();
        wrong.epoch_sha = [4; 32];
        assert_eq!(decode(Some(&bytes), &wrong, &cat), Err(Refuse::Binding));
        assert_eq!(
            CompleteReceipt::new(
                b.clone(),
                CensusWitness::Capped {
                    eligible_lower_bound: 6001
                },
                vec![],
                &cat
            ),
            Err(Refuse::Capped)
        );
        assert_eq!(
            CompleteReceipt::new(b.clone(), CensusWitness::Unknown, vec![], &cat),
            Err(Refuse::UnknownCensus)
        );
        assert_eq!(
            CompleteReceipt::new(b, CensusWitness::Complete { eligible: 1 }, vec![], &cat),
            Err(Refuse::UnknownCensus)
        );
        let mut wrong_cat = cat.clone();
        wrong_cat
            .parents
            .get_mut(&id(10))
            .unwrap()
            .identity_and_ordinary = false;
        assert_eq!(
            decode(Some(&bytes), &binding(), &wrong_cat),
            Err(Refuse::ParentIdentity)
        );
        let mut moved_cat = cat.clone();
        moved_cat.parents.get_mut(&id(10)).unwrap().native_path = r"X:\Different".into();
        assert_eq!(
            decode(Some(&bytes), &binding(), &moved_cat),
            Err(Refuse::NameOrPolicy)
        );
    }

    #[test]
    fn codec_refuses_bounded_malformed_bytes_even_with_recomputed_hashes() {
        let cat = catalog();
        let receipt = base(vec![row(&cat, 1000, 10, "file.log", KIB256, 1)], &cat);
        let bytes = encode(&receipt, &cat).unwrap();
        let mut bad = bytes.clone();
        bad[0] ^= 1;
        assert_eq!(decode(Some(&bad), &binding(), &cat), Err(Refuse::Integrity));
        assert!(decode(Some(&bytes[..bytes.len() - 1]), &binding(), &cat).is_err());
        assert_eq!(
            decode(Some(&vec![0; MAX_BYTES + 1]), &binding(), &cat),
            Err(Refuse::Bounds)
        );
        let mut bad = bytes.clone();
        bad[8..12].copy_from_slice(&2u32.to_le_bytes());
        rehash(&mut bad, false);
        assert_eq!(decode(Some(&bad), &binding(), &cat), Err(Refuse::Header));
        let mut bad = bytes.clone();
        bad[176] = 2;
        rehash(&mut bad, false);
        assert_eq!(
            decode(Some(&bad), &binding(), &cat),
            Err(Refuse::UnknownCensus)
        );
        let mut bad = bytes.clone();
        bad[177..181].copy_from_slice(&2u32.to_le_bytes());
        rehash(&mut bad, false);
        assert_eq!(
            decode(Some(&bad), &binding(), &cat),
            Err(Refuse::UnknownCensus)
        );
        let mut bad = bytes.clone();
        bad[177..181].copy_from_slice(&6001u32.to_le_bytes());
        bad[181..185].copy_from_slice(&6001u32.to_le_bytes());
        rehash(&mut bad, false);
        assert_eq!(decode(Some(&bad), &binding(), &cat), Err(Refuse::Capped));
        let mut bad = bytes.clone();
        bad[185..189].copy_from_slice(&u32::MAX.to_le_bytes());
        rehash(&mut bad, false);
        assert_eq!(decode(Some(&bad), &binding(), &cat), Err(Refuse::Bounds));
        let mut bad = bytes.clone();
        bad[HEADER + 32..HEADER + 36].copy_from_slice(&2u32.to_le_bytes());
        rehash(&mut bad, true);
        assert_eq!(
            decode(Some(&bad), &binding(), &cat),
            Err(Refuse::RowIdentity)
        );
        let mut bad = bytes.clone();
        bad[HEADER + 36] = 0;
        rehash(&mut bad, true);
        assert_eq!(
            decode(Some(&bad), &binding(), &cat),
            Err(Refuse::RowIdentity)
        );
        let mut bad = bytes.clone();
        bad[HEADER + 37] = 255;
        rehash(&mut bad, true);
        assert_eq!(
            decode(Some(&bad), &binding(), &cat),
            Err(Refuse::NameOrPolicy)
        );
        let mut bad = bytes.clone();
        bad[HEADER + 38..HEADER + 40].copy_from_slice(&1021u16.to_le_bytes());
        rehash(&mut bad, true);
        assert_eq!(decode(Some(&bad), &binding(), &cat), Err(Refuse::Bounds));
        let mut bad = bytes.clone();
        bad[HEADER + 40] ^= 1;
        rehash(&mut bad, true);
        assert_eq!(
            decode(Some(&bad), &binding(), &cat),
            Err(Refuse::NameOrPolicy)
        );
        let mut bad = bytes.clone();
        bad[HEADER + 72] = 0xff;
        rehash(&mut bad, true);
        assert_eq!(
            decode(Some(&bad), &binding(), &cat),
            Err(Refuse::NameOrPolicy)
        );
        // Trailing byte even with coherent payload/whole digests is malformed.
        let mut bad = bytes.clone();
        let end = bad.len() - FOOTER;
        bad.insert(end, 0);
        let payload_len = (bad.len() - HEADER - FOOTER) as u32;
        bad[185..189].copy_from_slice(&payload_len.to_le_bytes());
        rehash(&mut bad, true);
        assert_eq!(decode(Some(&bad), &binding(), &cat), Err(Refuse::Bounds));
    }

    #[test]
    fn codec_refuses_duplicate_full_frn_path_namespace_and_nonordinary_identity() {
        let mut cat = catalog();
        let a = row(&cat, 1000, 10, "file.log", KIB256, 1);
        let b = row(&cat, 1000, 20, "other.log", KIB256, 1);
        assert_eq!(
            CompleteReceipt::new(
                binding(),
                CensusWitness::Complete { eligible: 2 },
                vec![a.clone(), b],
                &cat
            ),
            Err(Refuse::DuplicateIdentityOrPath)
        );
        let c = row(&cat, 1001, 10, "FILE.LOG", KIB256, 1);
        assert_eq!(
            CompleteReceipt::new(
                binding(),
                CensusWitness::Complete { eligible: 2 },
                vec![a.clone(), c],
                &cat
            ),
            Err(Refuse::DuplicateIdentityOrPath)
        );
        let mut bad = a.clone();
        bad.file_frn = 1000; // record index without sequence
        assert_eq!(
            CompleteReceipt::new(
                binding(),
                CensusWitness::Complete { eligible: 1 },
                vec![bad],
                &cat
            ),
            Err(Refuse::RowIdentity)
        );
        let mut bad = a.clone();
        bad.link_count = 2;
        assert_eq!(
            CompleteReceipt::new(
                binding(),
                CensusWitness::Complete { eligible: 1 },
                vec![bad],
                &cat
            ),
            Err(Refuse::RowIdentity)
        );
        cat.parents.insert(
            id(40),
            ParentEvidence {
                frn: id(40),
                native_path: r"X:\alpha".into(),
                identity_and_ordinary: true,
                exact_name_and_namespace: true,
            },
        );
        let alias = row(&cat, 1002, 40, "different.log", KIB256, 1);
        assert_eq!(
            CompleteReceipt::new(
                binding(),
                CensusWitness::Complete { eligible: 2 },
                vec![a.clone(), alias],
                &cat
            ),
            Err(Refuse::ParentIdentity)
        );
        for leaf in [
            "",
            ".",
            "..",
            "a\\b",
            "bad:stream",
            "CON.txt",
            "LPT¹.log",
            "bad.",
            "bad ",
            "bad\0name",
        ] {
            assert!(!clean_leaf(leaf), "{leaf:?}");
        }
        for leaf in ["سجل-😀.log", ".dotfile", "a b.txt", "COM10.log"] {
            assert!(clean_leaf(leaf));
        }
        let b = row(&cat, 1003, 20, "b.log", KIB256, 1);
        let receipt = base(vec![a.clone(), b], &cat);
        let mut bytes = encode(&receipt, &cat).unwrap();
        let second = HEADER + 72 + a.leaf.len();
        bytes[second..second + 8].copy_from_slice(&a.file_frn.to_le_bytes());
        rehash(&mut bytes, true);
        assert_eq!(
            decode(Some(&bytes), &binding(), &cat),
            Err(Refuse::DuplicateIdentityOrPath)
        );
    }

    #[test]
    fn complete_current_replacement_add_delete_rename_resize_and_epoch_rebind() {
        let cat = catalog();
        let keep = row(&cat, 1000, 30, "keep.bin", 2 * MIB, 1);
        let removed = row(&cat, 1001, 10, "deleted.log", MIB, 1);
        let old = row(&cat, 1002, 10, "old.log", MIB, 1);
        let shrunk = row(&cat, 1003, 20, "shrink.log", MIB, 1);
        let old_mod = row(&cat, 1005, 20, "mod.bin", MIB, 1);
        let initial = base(vec![keep.clone(), removed, old, shrunk, old_mod], &cat);
        let initial_copy = initial.clone();
        let moved = row(&cat, 1002, 20, "moved.bin", MIB, 2);
        let grow = row(&cat, 1004, 20, "grew.log", KIB256, 2);
        let modified = row(&cat, 1005, 20, "mod.bin", 3 * MIB, 2);
        let add = row(&cat, 1006, 10, "changed-log.log", KIB256, 2);
        assert!(!should_track_mft_file("shrink.log", KIB256 - 1));
        let next = replace_dirty_parents(
            Some(&initial),
            &binding(),
            &cat,
            &cat,
            &journal(&[10, 20]),
            &[
                snap(&cat, 10, vec![add.clone()]),
                snap(
                    &cat,
                    20,
                    vec![modified.clone(), grow.clone(), moved.clone()],
                ),
            ],
        )
        .unwrap();
        assert_eq!(next.rows, vec![keep, moved, grow, modified, add]);
        assert_eq!(next.eligible, 5);
        assert_eq!(next.through_cursor, 101);
        assert_eq!(initial, initial_copy);
        assert_eq!(next.bind_next(binding(), &cat), Err(Refuse::Binding));
        let advanced_old_hash = Binding::new([1; 32], [2; 32], 3, id(5), 4, 101).unwrap();
        assert_eq!(
            next.bind_next(advanced_old_hash, &cat),
            Err(Refuse::Binding)
        );
        let wrong_journal = Binding::new([1; 32], [8; 32], 3, id(5), 9, 101).unwrap();
        assert_eq!(next.bind_next(wrong_journal, &cat), Err(Refuse::Binding));
        let next_binding = Binding::new([1; 32], [8; 32], 3, id(5), 4, 101).unwrap();
        assert_ne!(next_binding.epoch_sha, initial.binding.epoch_sha);
        let new_receipt = next.bind_next(next_binding.clone(), &cat).unwrap();
        let bytes = encode(&new_receipt, &cat).unwrap();
        assert_eq!(decode(Some(&bytes), &next_binding, &cat), Ok(new_receipt));
        assert_eq!(decode(Some(&bytes), &binding(), &cat), Err(Refuse::Binding));
    }

    #[test]
    fn replacement_refuses_gaps_wrong_epoch_partial_changed_parent_or_alias() {
        let cat = catalog();
        let b = binding();
        let initial = base(vec![], &cat);
        let j = journal(&[10, 20]);
        let snapshots = [snap(&cat, 10, vec![]), snap(&cat, 20, vec![])];
        let run = |j: &JournalProof, snaps: &[ParentSnapshot], current: &ParentCatalog| {
            replace_dirty_parents(Some(&initial), &b, &cat, current, j, snaps)
        };
        assert_eq!(
            replace_dirty_parents(None, &b, &cat, &cat, &j, &snapshots),
            Err(Refuse::UnknownCensus)
        );
        let mut bad = j.clone();
        bad.source_epoch = [7; 32];
        assert_eq!(run(&bad, &snapshots, &cat), Err(Refuse::JournalOrCursor));
        let mut bad = j.clone();
        bad.start_cursor = 99;
        assert_eq!(run(&bad, &snapshots, &cat), Err(Refuse::JournalOrCursor));
        let mut bad = j.clone();
        bad.journal_id = 9;
        assert_eq!(run(&bad, &snapshots, &cat), Err(Refuse::JournalOrCursor));
        let mut bad = j.clone();
        bad.current_after_restat = 102;
        assert_eq!(run(&bad, &snapshots, &cat), Err(Refuse::JournalOrCursor));
        let mut bad = j.clone();
        bad.ordered_complete_pages_and_terminal = false;
        assert_eq!(run(&bad, &snapshots, &cat), Err(Refuse::JournalOrCursor));
        let mut bad = j.clone();
        bad.all_required_reasons_covered = false;
        assert_eq!(run(&bad, &snapshots, &cat), Err(Refuse::JournalOrCursor));
        let mut bad = j.clone();
        bad.no_unsupported_topology_reparse_or_link_event = false;
        assert_eq!(run(&bad, &snapshots, &cat), Err(Refuse::JournalOrCursor));
        let mut bad = j.clone();
        bad.through_cursor = 100;
        bad.current_after_restat = 100;
        assert_eq!(run(&bad, &snapshots, &cat), Err(Refuse::JournalOrCursor));
        assert_eq!(
            run(&j, &snapshots[..1], &cat),
            Err(Refuse::MissingOrPartialSnapshot)
        );
        let mut partial = snapshots.clone();
        partial[0].iteration_and_every_metadata_proven = false;
        assert_eq!(
            run(&j, &partial, &cat),
            Err(Refuse::MissingOrPartialSnapshot)
        );
        let mut partial = snapshots.clone();
        partial[0].ordinary_single_link_namespace_proven = false;
        assert_eq!(
            run(&j, &partial, &cat),
            Err(Refuse::MissingOrPartialSnapshot)
        );
        let mut partial = snapshots.clone();
        partial[0].through_cursor = 100;
        assert_eq!(
            run(&j, &partial, &cat),
            Err(Refuse::MissingOrPartialSnapshot)
        );
        let mut partial = snapshots.clone();
        partial[1] = partial[0].clone();
        assert_eq!(
            run(&j, &partial, &cat),
            Err(Refuse::MissingOrPartialSnapshot)
        );
        let mut partial = snapshots.clone();
        partial[0].exact_parent_path_sha = [9; 32];
        assert_eq!(run(&j, &partial, &cat), Err(Refuse::ParentIdentity));
        let mut moved = cat.clone();
        moved.parents.get_mut(&id(10)).unwrap().native_path = r"X:\Other".into();
        assert_eq!(run(&j, &snapshots, &moved), Err(Refuse::ParentIdentity));
        let a = row(&cat, 1000, 10, "a.log", KIB256, 1);
        let alias = row(&cat, 1000, 20, "alias.log", KIB256, 1);
        assert_eq!(
            run(
                &j,
                &[snap(&cat, 10, vec![a]), snap(&cat, 20, vec![alias])],
                &cat
            ),
            Err(Refuse::DuplicateIdentityOrPath)
        );
        assert_eq!(initial, base(vec![], &cat));
    }

    #[test]
    fn known_cap_exact_membership_cannot_promote_unretained_successor() {
        let cat = catalog();
        let rows: Vec<_> = (0..MAX_TRACKED_FILES)
            .map(|i| {
                row(
                    &cat,
                    1000 + i as u64,
                    if i + 1 == MAX_TRACKED_FILES { 20 } else { 10 },
                    &format!("n{i}.bin"),
                    MIB,
                    1,
                )
            })
            .collect();
        let full = base(rows, &cat);
        let bytes = encode(&full, &cat).unwrap();
        assert!(bytes.len() < MAX_BYTES);
        assert_eq!(decode(Some(&bytes), &binding(), &cat), Ok(full.clone()));
        let new = row(&cat, 9000, 30, "new.bin", 2 * MIB, 2);
        assert_eq!(
            replace_dirty_parents(
                Some(&full),
                &binding(),
                &cat,
                &cat,
                &journal(&[30]),
                &[snap(&cat, 30, vec![new.clone()])]
            ),
            Err(Refuse::Capped)
        );
        let next = replace_dirty_parents(
            Some(&full),
            &binding(),
            &cat,
            &cat,
            &journal(&[20, 30]),
            &[snap(&cat, 20, vec![]), snap(&cat, 30, vec![new.clone()])],
        )
        .unwrap();
        assert_eq!(next.rows.len(), MAX_TRACKED_FILES);
        assert!(next.rows.contains(&new));
        assert_eq!(
            next.rows.iter().filter(|r| r.parent_frn == id(20)).count(),
            0
        );
        assert_eq!(
            CompleteReceipt::new(
                binding(),
                CensusWitness::Capped {
                    eligible_lower_bound: 6001
                },
                full.rows.clone(),
                &cat
            ),
            Err(Refuse::Capped)
        );
    }
}
