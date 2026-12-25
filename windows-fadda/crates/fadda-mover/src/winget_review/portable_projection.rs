//! Bounded source/argument-redacted portable WinGet declaration projection.
//!
//! Independent review metadata, NOT WinGet import JSON, an authenticated
//! inventory/installer, target evidence, or an action capability. Raw source
//! details/arguments and installer switch values are never copied. Declared
//! package IDs, versions, channels and fingerprints may themselves be private;
//! this format is not anonymization or general secret detection. No IO,
//! command generation, source contact, install, transfer or credential-store
//! access occurs in this codec. The checksum and separate original-source
//! comparison prove byte consistency only, not authenticity.
use super::{
    declared_channel, declared_version, review_winget_export_bytes, safe_identifier,
    valid_client_version, WinGetDeclaredChannel, WinGetDeclaredScope, WinGetDeclaredVersion,
    WinGetExportSchema, WinGetReviewError, WinGetReviewEvidence, WinGetWarningDeclaration,
    MAX_PACKAGES, MAX_SOURCES, MAX_WINGET_EXPORT_REVIEW_BYTES,
};
use fadda_core::crypto::sha256_hex;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Independent version of this portable review projection (not Archive v1 or WinGet JSON).
pub const PORTABLE_WINGET_REVIEW_VERSION: u16 = 1;
/// Maximum entire encoded projection, including header and checksum.
pub const MAX_PORTABLE_WINGET_REVIEW_BYTES: usize = 1024 * 1024;
const MAGIC: &[u8; 8] = b"FADWGPR1";
const HEADER: usize = 8 + 2 + 4;
const DIGEST: usize = 64;
const MAX_BODY: usize = MAX_PORTABLE_WINGET_REVIEW_BYTES - HEADER - DIGEST;
const ID_BYTES: usize = 128 * 4;
const VERSION_BYTES: usize = 128 * 4;
const CHANNEL_BYTES: usize = 64 * 4;
const CLIENT_VERSION_BYTES: usize = 64;
const ARGUMENT_PRESENT: u8 = 1;
const OVERRIDE_PRESENT: u8 = 2;
const CUSTOM_PRESENT: u8 = 4;
const UNICODE_REVIEW_DECLARED: u8 = 8;
const KNOWN_FLAGS: u8 =
    ARGUMENT_PRESENT | OVERRIDE_PRESENT | CUSTOM_PRESENT | UNICODE_REVIEW_DECLARED;

/// Refusal of a source or bounded redacted projection. No variant carries raw input values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortableWinGetReviewError {
    SourceRejected(WinGetReviewError),
    TooLarge,
    BadMagic,
    UnsupportedVersion,
    LengthMismatch,
    IntegrityMismatch,
    InvalidDigest,
    InvalidUtf8,
    InvalidField,
    InvalidTag,
    InvalidFlags,
    DuplicateRow,
    NonCanonicalOrder,
    InconsistentGroups,
    NonCanonicalEncoding,
    SourceBindingMismatch,
}
impl fmt::Display for PortableWinGetReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "portable WinGet review rejected: {self:?}")
    }
}
impl std::error::Error for PortableWinGetReviewError {}
type Error = PortableWinGetReviewError;
type CodecResult<T> = Result<T, Error>;

/// Only declared package metadata; no reconstruction of a WinGet review plan,
/// no source authenticity and no ability to install or choose packages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortableWinGetReviewScope {
    DeclarationsOnlyNoActionAuthority,
}

/// One source-redacted package declaration, not a detected application,
/// installer, target review or permission. The source fingerprint is a
/// declared identity hint, never an authenticated source. Debug omits data.
#[derive(Clone, PartialEq, Eq)]
pub struct PortableWinGetReviewRow {
    source_sha: String,
    id: String,
    version: WinGetDeclaredVersion,
    channel: WinGetDeclaredChannel,
    scope: WinGetDeclaredScope,
    flags: u8,
    across_sources_ambiguity: bool,
}
impl PortableWinGetReviewRow {
    pub fn source_binding_sha256(&self) -> &str {
        &self.source_sha
    }
    pub fn package_identifier(&self) -> &str {
        &self.id
    }
    pub fn declared_version(&self) -> &WinGetDeclaredVersion {
        &self.version
    }
    pub fn declared_channel(&self) -> &WinGetDeclaredChannel {
        &self.channel
    }
    pub fn declared_scope(&self) -> WinGetDeclaredScope {
        self.scope
    }
    /// Presence in the supplied declaration, not proof of actual source values.
    pub fn source_argument_nonempty_declared(&self) -> bool {
        self.flags & ARGUMENT_PRESENT != 0
    }
    /// Presence only; the corresponding raw contents are not in the projection.
    pub fn initial_override_arguments_present(&self) -> bool {
        self.flags & OVERRIDE_PRESENT != 0
    }
    pub fn initial_custom_switches_present(&self) -> bool {
        self.flags & CUSTOM_PRESENT != 0
    }
    /// Declared original review flag. A false bit is not verified source identity.
    pub fn unicode_identity_review_declared(&self) -> bool {
        self.flags & UNICODE_REVIEW_DECLARED != 0
    }
    /// The source's metadata is omitted. Separate source identity review is
    /// mandatory even for ASCII-only declarations or a matching checksum.
    pub fn source_identity_review_required(&self) -> bool {
        true
    }
    /// Exact lowercased ID repetitions across distinct declared fingerprints
    /// within this projection. Not full Windows/source Unicode equivalence.
    pub fn same_id_across_sources_ambiguous(&self) -> bool {
        self.across_sources_ambiguity
    }
    pub fn source_trust(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::NotVerified
    }
    pub fn version_availability(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::NotAssessed
    }
    pub fn target_installation(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::NotAssessed
    }
    pub fn offline_package(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::NotAssessed
    }
    pub fn installer_digest(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::NotVerified
    }
    pub fn license_or_activation(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::NotVerified
    }
    pub fn credential_store_access(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::NotPerformed
    }
    pub fn actual_installation(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::NotPerformed
    }
    pub fn binary_transfer(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::NotPerformed
    }
    pub fn settings_transfer(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::NotPerformed
    }
    pub fn command_generated(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::NotPerformed
    }
}
impl fmt::Debug for PortableWinGetReviewRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PortableWinGetReviewRow")
            .field("source_identity_review_required", &true)
            .field("across_sources_ambiguity", &self.across_sources_ambiguity)
            .finish_non_exhaustive()
    }
}

/// Read-only portable declaration set, distinct from WinGetReviewPlan. No
/// public constructor or conversion to that plan and no action authority.
/// The original input length/fingerprint are declarations when decoding
/// without the separately supplied original. Debug omits private values.
#[derive(PartialEq, Eq)]
pub struct PortableWinGetReview {
    input_len: u32,
    input_sha: String,
    schema: WinGetExportSchema,
    declared_client_version: Option<String>,
    creation_date_declared: bool,
    source_count: u8,
    warnings: WinGetWarningDeclaration,
    rows: Vec<PortableWinGetReviewRow>,
}
impl PortableWinGetReview {
    pub fn source_export_byte_length(&self) -> u32 {
        self.input_len
    }
    pub fn source_export_sha256(&self) -> &str {
        &self.input_sha
    }
    pub fn schema(&self) -> WinGetExportSchema {
        self.schema
    }
    pub fn declared_client_version(&self) -> Option<&str> {
        self.declared_client_version.as_deref()
    }
    pub fn creation_date_declared(&self) -> bool {
        self.creation_date_declared
    }
    pub fn source_count(&self) -> usize {
        usize::from(self.source_count)
    }
    pub fn warning_declaration(&self) -> WinGetWarningDeclaration {
        self.warnings
    }
    pub fn rows(&self) -> &[PortableWinGetReviewRow] {
        &self.rows
    }
    pub fn scope(&self) -> PortableWinGetReviewScope {
        PortableWinGetReviewScope::DeclarationsOnlyNoActionAuthority
    }
    pub fn export_coverage(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::ExportOnlyNotComplete
    }
    pub fn manifest_authentication(&self) -> WinGetReviewEvidence {
        WinGetReviewEvidence::NotVerified
    }
}
impl fmt::Debug for PortableWinGetReview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PortableWinGetReview")
            .field("schema", &self.schema)
            .field("source_count", &self.source_count)
            .field("candidate_count", &self.rows.len())
            .field("warning_declaration", &self.warnings)
            .field("scope", &self.scope())
            .finish_non_exhaustive()
    }
}

fn canonical_digest(value: &str) -> bool {
    value.len() == DIGEST
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
fn validate_version(value: &WinGetDeclaredVersion) -> CodecResult<()> {
    let text = match value {
        WinGetDeclaredVersion::Missing => None,
        WinGetDeclaredVersion::EmptyDeclared => Some(""),
        WinGetDeclaredVersion::UnknownOrUnpinnedDeclared(s)
        | WinGetDeclaredVersion::ExactDeclaredString(s) => Some(s.as_str()),
    };
    if &declared_version(text).map_err(|_| Error::InvalidField)? != value {
        return Err(Error::InvalidField);
    }
    Ok(())
}
fn validate_channel(value: &WinGetDeclaredChannel) -> CodecResult<()> {
    let text = match value {
        WinGetDeclaredChannel::Missing => None,
        WinGetDeclaredChannel::EmptyDeclared => Some(""),
        WinGetDeclaredChannel::Named(s) => Some(s.as_str()),
    };
    if &declared_channel(text).map_err(|_| Error::InvalidField)? != value {
        return Err(Error::InvalidField);
    }
    Ok(())
}
fn key(row: &PortableWinGetReviewRow) -> (&str, &str) {
    (&row.source_sha, &row.id)
}
#[derive(Clone, Copy)]
struct Group {
    argument: bool,
    ascii_id_declares_unicode: bool,
    all_rows_declare_unicode: bool,
}
fn validate_and_derive(value: &mut PortableWinGetReview) -> CodecResult<()> {
    if value.input_len == 0 || value.input_len as usize > MAX_WINGET_EXPORT_REVIEW_BYTES {
        return Err(Error::InvalidField);
    }
    if !canonical_digest(&value.input_sha) {
        return Err(Error::InvalidDigest);
    }
    match value.declared_client_version.as_deref() {
        Some(s) if !valid_client_version(s, value.schema) => return Err(Error::InvalidField),
        None if value.schema == WinGetExportSchema::V1 => return Err(Error::InvalidField),
        _ => {}
    }
    if usize::from(value.source_count) > MAX_SOURCES || value.rows.len() > MAX_PACKAGES {
        return Err(Error::InvalidField);
    }
    for window in value.rows.windows(2) {
        match key(&window[0]).cmp(&key(&window[1])) {
            std::cmp::Ordering::Greater => return Err(Error::NonCanonicalOrder),
            std::cmp::Ordering::Equal => return Err(Error::DuplicateRow),
            std::cmp::Ordering::Less => {}
        }
    }
    let mut groups = BTreeMap::<String, Group>::new();
    let mut per_source = BTreeSet::<(String, String)>::new();
    let mut counts = BTreeMap::<String, usize>::new();
    for r in &value.rows {
        if !canonical_digest(&r.source_sha) {
            return Err(Error::InvalidDigest);
        }
        if !safe_identifier(&r.id, 128) {
            return Err(Error::InvalidField);
        }
        validate_version(&r.version)?;
        validate_channel(&r.channel)?;
        if r.flags & !KNOWN_FLAGS != 0
            || (!r.id.is_ascii() && !r.unicode_identity_review_declared())
            || (value.schema == WinGetExportSchema::V1
                && r.flags & (OVERRIDE_PRESENT | CUSTOM_PRESENT) != 0)
        {
            return Err(Error::InvalidFlags);
        }
        let first = Group {
            argument: r.source_argument_nonempty_declared(),
            ascii_id_declares_unicode: r.id.is_ascii() && r.unicode_identity_review_declared(),
            all_rows_declare_unicode: r.unicode_identity_review_declared(),
        };
        let g = groups.entry(r.source_sha.clone()).or_insert(first);
        if g.argument != first.argument {
            return Err(Error::InconsistentGroups);
        }
        g.ascii_id_declares_unicode |= first.ascii_id_declares_unicode;
        g.all_rows_declare_unicode &= first.all_rows_declare_unicode;
        let normalized = r.id.to_lowercase();
        if !per_source.insert((r.source_sha.clone(), normalized.clone())) {
            return Err(Error::DuplicateRow);
        }
        *counts.entry(normalized).or_default() += 1;
    }
    if groups.len() != usize::from(value.source_count)
        || groups
            .values()
            .any(|g| g.ascii_id_declares_unicode && !g.all_rows_declare_unicode)
    {
        return Err(Error::InconsistentGroups);
    }
    for r in &mut value.rows {
        r.across_sources_ambiguity = counts.get(&r.id.to_lowercase()).is_some_and(|n| *n > 1);
    }
    Ok(())
}

fn from_source(
    input: &[u8],
    warnings: WinGetWarningDeclaration,
) -> CodecResult<PortableWinGetReview> {
    // The existing parser owns the source admission rules. No alternate
    // parser, source data retention or caller-supplied typed plan.
    let plan = review_winget_export_bytes(input, warnings).map_err(Error::SourceRejected)?;
    let input_len = u32::try_from(input.len()).map_err(|_| Error::TooLarge)?;
    let source_count = u8::try_from(plan.source_count()).map_err(|_| Error::InvalidField)?;
    let mut rows = Vec::with_capacity(plan.rows().len());
    for r in plan.rows() {
        let mut flags = 0;
        if r.source().argument_nonempty() {
            flags |= ARGUMENT_PRESENT;
        }
        if r.initial_override_arguments_present() {
            flags |= OVERRIDE_PRESENT;
        }
        if r.initial_custom_switches_present() {
            flags |= CUSTOM_PRESENT;
        }
        if r.unicode_identity_review_required() {
            flags |= UNICODE_REVIEW_DECLARED;
        }
        rows.push(PortableWinGetReviewRow {
            source_sha: r.source().binding_sha256().to_owned(),
            id: r.package_identifier().to_owned(),
            version: r.declared_version().clone(),
            channel: r.declared_channel().clone(),
            scope: r.declared_scope(),
            flags,
            across_sources_ambiguity: false,
        });
    }
    rows.sort_by(|a, b| key(a).cmp(&key(b)));
    let mut projection = PortableWinGetReview {
        input_len,
        input_sha: sha256_hex(input),
        schema: plan.schema(),
        declared_client_version: plan.declared_winget_version().map(str::to_owned),
        creation_date_declared: plan.creation_date_declared(),
        source_count,
        warnings: plan.warning_declaration(),
        rows,
    };
    validate_and_derive(&mut projection)?;
    Ok(projection)
}

// Bounded canonical body writer, private. Its two production callers supply
// an already validated projection. It never serializes raw input JSON.
struct Writer {
    body: Vec<u8>,
}
impl Writer {
    fn new() -> Self {
        Self { body: Vec::new() }
    }
    fn raw(&mut self, b: &[u8]) -> CodecResult<()> {
        if self
            .body
            .len()
            .checked_add(b.len())
            .ok_or(Error::TooLarge)?
            > MAX_BODY
        {
            return Err(Error::TooLarge);
        }
        self.body.extend_from_slice(b);
        Ok(())
    }
    fn byte(&mut self, v: u8) -> CodecResult<()> {
        self.raw(&[v])
    }
    fn u16(&mut self, v: u16) -> CodecResult<()> {
        self.raw(&v.to_le_bytes())
    }
    fn u32(&mut self, v: u32) -> CodecResult<()> {
        self.raw(&v.to_le_bytes())
    }
    fn u64(&mut self, v: u64) -> CodecResult<()> {
        self.raw(&v.to_le_bytes())
    }
    fn option_u64(&mut self, v: Option<u64>) -> CodecResult<()> {
        match v {
            None => self.byte(0),
            Some(n) => {
                self.byte(1)?;
                self.u64(n)
            }
        }
    }
    fn digest(&mut self, s: &str) -> CodecResult<()> {
        if !canonical_digest(s) {
            return Err(Error::InvalidDigest);
        }
        self.raw(s.as_bytes())
    }
    fn text(&mut self, s: &str, max: usize) -> CodecResult<()> {
        if s.len() > max {
            return Err(Error::InvalidField);
        }
        self.u16(u16::try_from(s.len()).map_err(|_| Error::InvalidField)?)?;
        self.raw(s.as_bytes())
    }
    fn warnings(&mut self, w: WinGetWarningDeclaration) -> CodecResult<()> {
        match w {
            WinGetWarningDeclaration::NotProvided => self.byte(0),
            WinGetWarningDeclaration::CallerDeclared {
                warning_count,
                unmatched_application_count,
            } => {
                self.byte(1)?;
                self.option_u64(warning_count)?;
                self.option_u64(unmatched_application_count)
            }
        }
    }
    fn version(&mut self, v: &WinGetDeclaredVersion) -> CodecResult<()> {
        match v {
            WinGetDeclaredVersion::Missing => self.byte(0),
            WinGetDeclaredVersion::EmptyDeclared => self.byte(1),
            WinGetDeclaredVersion::UnknownOrUnpinnedDeclared(s) => {
                self.byte(2)?;
                self.text(s, VERSION_BYTES)
            }
            WinGetDeclaredVersion::ExactDeclaredString(s) => {
                self.byte(3)?;
                self.text(s, VERSION_BYTES)
            }
        }
    }
    fn channel(&mut self, c: &WinGetDeclaredChannel) -> CodecResult<()> {
        match c {
            WinGetDeclaredChannel::Missing => self.byte(0),
            WinGetDeclaredChannel::EmptyDeclared => self.byte(1),
            WinGetDeclaredChannel::Named(s) => {
                self.byte(2)?;
                self.text(s, CHANNEL_BYTES)
            }
        }
    }
}
fn seal(body: &[u8]) -> CodecResult<Vec<u8>> {
    if body.len() > MAX_BODY {
        return Err(Error::TooLarge);
    }
    let n = u32::try_from(body.len()).map_err(|_| Error::TooLarge)?;
    let cap = HEADER
        .checked_add(body.len())
        .and_then(|n| n.checked_add(DIGEST))
        .ok_or(Error::TooLarge)?;
    if cap > MAX_PORTABLE_WINGET_REVIEW_BYTES {
        return Err(Error::TooLarge);
    }
    let mut out = Vec::with_capacity(cap);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&PORTABLE_WINGET_REVIEW_VERSION.to_le_bytes());
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(body);
    let checksum = sha256_hex(&out);
    out.extend_from_slice(checksum.as_bytes());
    Ok(out)
}
fn serialize(value: &PortableWinGetReview) -> CodecResult<Vec<u8>> {
    let mut w = Writer::new();
    w.u32(value.input_len)?;
    w.digest(&value.input_sha)?;
    w.byte(match value.schema {
        WinGetExportSchema::V1 => 1,
        WinGetExportSchema::V2 => 2,
    })?;
    match value.declared_client_version.as_deref() {
        None => w.byte(0)?,
        Some(s) => {
            w.byte(1)?;
            w.text(s, CLIENT_VERSION_BYTES)?;
        }
    }
    w.byte(u8::from(value.creation_date_declared))?;
    w.byte(value.source_count)?;
    w.warnings(value.warnings)?;
    w.u16(u16::try_from(value.rows.len()).map_err(|_| Error::InvalidField)?)?;
    for r in &value.rows {
        w.digest(&r.source_sha)?;
        w.byte(r.flags)?;
        w.text(&r.id, ID_BYTES)?;
        w.version(&r.version)?;
        w.channel(&r.channel)?;
        w.byte(match r.scope {
            WinGetDeclaredScope::NotDeclared => 0,
            WinGetDeclaredScope::User => 1,
            WinGetDeclaredScope::Machine => 2,
        })?;
    }
    seal(&w.body)
}

struct Reader<'a> {
    body: &'a [u8],
    at: usize,
}
impl<'a> Reader<'a> {
    fn new(body: &'a [u8]) -> Self {
        Self { body, at: 0 }
    }
    fn take(&mut self, n: usize) -> CodecResult<&'a [u8]> {
        let end = self.at.checked_add(n).ok_or(Error::LengthMismatch)?;
        let b = self.body.get(self.at..end).ok_or(Error::LengthMismatch)?;
        self.at = end;
        Ok(b)
    }
    fn fixed<const N: usize>(&mut self) -> CodecResult<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| Error::LengthMismatch)
    }
    fn byte(&mut self) -> CodecResult<u8> {
        Ok(self.fixed::<1>()?[0])
    }
    fn u16(&mut self) -> CodecResult<u16> {
        Ok(u16::from_le_bytes(self.fixed()?))
    }
    fn u32(&mut self) -> CodecResult<u32> {
        Ok(u32::from_le_bytes(self.fixed()?))
    }
    fn u64(&mut self) -> CodecResult<u64> {
        Ok(u64::from_le_bytes(self.fixed()?))
    }
    fn boolean(&mut self) -> CodecResult<bool> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::InvalidTag),
        }
    }
    fn option_u64(&mut self) -> CodecResult<Option<u64>> {
        if self.boolean()? {
            Ok(Some(self.u64()?))
        } else {
            Ok(None)
        }
    }
    fn digest(&mut self) -> CodecResult<String> {
        let raw = self.take(DIGEST)?;
        let s = std::str::from_utf8(raw).map_err(|_| Error::InvalidDigest)?;
        if !canonical_digest(s) {
            return Err(Error::InvalidDigest);
        }
        Ok(s.to_owned())
    }
    fn text(&mut self, max: usize) -> CodecResult<&'a str> {
        let n = usize::from(self.u16()?);
        if n > max {
            return Err(Error::InvalidField);
        }
        std::str::from_utf8(self.take(n)?).map_err(|_| Error::InvalidUtf8)
    }
    fn warnings(&mut self) -> CodecResult<WinGetWarningDeclaration> {
        match self.byte()? {
            0 => Ok(WinGetWarningDeclaration::NotProvided),
            1 => Ok(WinGetWarningDeclaration::CallerDeclared {
                warning_count: self.option_u64()?,
                unmatched_application_count: self.option_u64()?,
            }),
            _ => Err(Error::InvalidTag),
        }
    }
    fn version(&mut self) -> CodecResult<WinGetDeclaredVersion> {
        let v = match self.byte()? {
            0 => WinGetDeclaredVersion::Missing,
            1 => WinGetDeclaredVersion::EmptyDeclared,
            2 => WinGetDeclaredVersion::UnknownOrUnpinnedDeclared(
                self.text(VERSION_BYTES)?.to_owned(),
            ),
            3 => WinGetDeclaredVersion::ExactDeclaredString(self.text(VERSION_BYTES)?.to_owned()),
            _ => return Err(Error::InvalidTag),
        };
        validate_version(&v)?;
        Ok(v)
    }
    fn channel(&mut self) -> CodecResult<WinGetDeclaredChannel> {
        let c = match self.byte()? {
            0 => WinGetDeclaredChannel::Missing,
            1 => WinGetDeclaredChannel::EmptyDeclared,
            2 => WinGetDeclaredChannel::Named(self.text(CHANNEL_BYTES)?.to_owned()),
            _ => return Err(Error::InvalidTag),
        };
        validate_channel(&c)?;
        Ok(c)
    }
    fn scope(&mut self) -> CodecResult<WinGetDeclaredScope> {
        match self.byte()? {
            0 => Ok(WinGetDeclaredScope::NotDeclared),
            1 => Ok(WinGetDeclaredScope::User),
            2 => Ok(WinGetDeclaredScope::Machine),
            _ => Err(Error::InvalidTag),
        }
    }
    fn finished(&self) -> bool {
        self.at == self.body.len()
    }
}
fn verified_body(portable: &[u8]) -> CodecResult<&[u8]> {
    if portable.len() > MAX_PORTABLE_WINGET_REVIEW_BYTES {
        return Err(Error::TooLarge);
    }
    if portable.len() < HEADER + DIGEST {
        return Err(Error::LengthMismatch);
    }
    let mut r = Reader::new(portable);
    if r.take(MAGIC.len())? != MAGIC {
        return Err(Error::BadMagic);
    }
    if r.u16()? != PORTABLE_WINGET_REVIEW_VERSION {
        return Err(Error::UnsupportedVersion);
    }
    let len = usize::try_from(r.u32()?).map_err(|_| Error::TooLarge)?;
    if len > MAX_BODY {
        return Err(Error::TooLarge);
    }
    let total = HEADER
        .checked_add(len)
        .and_then(|n| n.checked_add(DIGEST))
        .ok_or(Error::TooLarge)?;
    if total != portable.len() {
        return Err(Error::LengthMismatch);
    }
    let body = r.take(len)?;
    let expected = r.take(DIGEST)?;
    let expected = std::str::from_utf8(expected).map_err(|_| Error::InvalidDigest)?;
    if !canonical_digest(expected) {
        return Err(Error::InvalidDigest);
    }
    let prefix = portable.get(..HEADER + len).ok_or(Error::LengthMismatch)?;
    if sha256_hex(prefix) != expected {
        return Err(Error::IntegrityMismatch);
    }
    Ok(body)
}

/// Convert exact caller-supplied source export bytes into canonical redacted
/// portable declarations. The existing strict source parser runs first.
/// No raw source argument/switch values, file paths, JSON, commands or actual
/// installer bytes are carried. This is not a general privacy filter for
/// arbitrary caller-declared identifiers/versions/channels.
pub fn encode_portable_winget_review(
    source_export: &[u8],
    warnings: WinGetWarningDeclaration,
) -> Result<Vec<u8>, PortableWinGetReviewError> {
    let value = from_source(source_export, warnings)?;
    serialize(&value)
}

/// Decode a strictly bounded canonical independent projection and verify its
/// self-checksum. Even a matching checksum cannot authenticate the origin,
/// prove the original source bytes, or provide install/transport authority.
/// No reconstruction into WinGetReviewPlan or network/IO action.
pub fn decode_portable_winget_review(
    portable: &[u8],
) -> Result<PortableWinGetReview, PortableWinGetReviewError> {
    let mut r = Reader::new(verified_body(portable)?);
    let input_len = r.u32()?;
    if input_len == 0 || input_len as usize > MAX_WINGET_EXPORT_REVIEW_BYTES {
        return Err(Error::InvalidField);
    }
    let input_sha = r.digest()?;
    let schema = match r.byte()? {
        1 => WinGetExportSchema::V1,
        2 => WinGetExportSchema::V2,
        _ => return Err(Error::InvalidTag),
    };
    let declared_client_version = if r.boolean()? {
        Some(r.text(CLIENT_VERSION_BYTES)?.to_owned())
    } else {
        None
    };
    let creation_date_declared = r.boolean()?;
    let source_count = r.byte()?;
    if usize::from(source_count) > MAX_SOURCES {
        return Err(Error::InvalidField);
    }
    let warnings = r.warnings()?;
    let count = usize::from(r.u16()?);
    if count > MAX_PACKAGES {
        return Err(Error::InvalidField);
    }
    let mut rows = Vec::with_capacity(count);
    for _ in 0..count {
        let source_sha = r.digest()?;
        let flags = r.byte()?;
        if flags & !KNOWN_FLAGS != 0 {
            return Err(Error::InvalidFlags);
        }
        let id = r.text(ID_BYTES)?;
        if !safe_identifier(id, 128) {
            return Err(Error::InvalidField);
        }
        rows.push(PortableWinGetReviewRow {
            source_sha,
            id: id.to_owned(),
            flags,
            version: r.version()?,
            channel: r.channel()?,
            scope: r.scope()?,
            across_sources_ambiguity: false,
        });
    }
    if !r.finished() {
        return Err(Error::LengthMismatch);
    }
    let mut value = PortableWinGetReview {
        input_len,
        input_sha,
        schema,
        declared_client_version,
        creation_date_declared,
        source_count,
        warnings,
        rows,
    };
    validate_and_derive(&mut value)?;
    if serialize(&value)?.as_slice() != portable {
        return Err(Error::NonCanonicalEncoding);
    }
    Ok(value)
}

/// Optional exact consistency check against independently supplied original
/// source bytes and warning declarations. Does not authenticate either input,
/// establish that the export is complete, or grant any operation authority.
pub fn verify_portable_winget_review_source(
    portable: &[u8],
    source_export: &[u8],
    warnings: WinGetWarningDeclaration,
) -> Result<(), PortableWinGetReviewError> {
    decode_portable_winget_review(portable)?;
    if encode_portable_winget_review(source_export, warnings)?.as_slice() != portable {
        return Err(Error::SourceBindingMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const NONE: WinGetWarningDeclaration = WinGetWarningDeclaration::NotProvided;
    // Entirely owned inert synthetic declarations. URLs are literal data only.
    const SOURCE_A: &str = r#"{"Name":"OwnedSyntheticSourceName","Identifier":"Owned.Synthetic.Source","Argument":"https://example.invalid/OWNED_SOURCE_ARGUMENT_MARKER","Type":"Owned.Synthetic.Type"}"#;
    const SOURCE_B: &str = r#"{"Name":"SecondSyntheticSource","Identifier":"Second.Synthetic.Source","Argument":"","Type":"Synthetic.Review"}"#;
    const SOURCE_U: &str = r#"{"Name":"UnicodeSyntheticSource","Identifier":"مصدر.تجريبي","Argument":"","Type":"Synthetic.Review"}"#;
    fn group(source: &str, rows: &str) -> String {
        format!(r#"{{"SourceDetails":{source},"Packages":[{rows}]}}"#)
    }
    fn v2(groups: &[String]) -> Vec<u8> {
        format!(r#"{{"$schema":"https://aka.ms/winget-packages.schema.2.0.json","WinGetVersion":"1.2.3-preview","CreationDate":"2026-01-01T12:00:00Z","Sources":[{}]}}"#,groups.join(",")).into_bytes()
    }
    fn v1(groups: &[String]) -> Vec<u8> {
        format!(r#"{{"$schema":"https://aka.ms/winget-packages.schema.1.0.json","WinGetVersion":"1.2.3","Sources":[{}]}}"#,groups.join(",")).into_bytes()
    }
    fn pack(rows: &str) -> Vec<u8> {
        v2(&[group(SOURCE_A, rows)])
    }
    fn sample() -> Vec<u8> {
        pack(
            r#"{"PackageIdentifier":"Example.App","Version":"1.2.3","Channel":"Stable","Scope":"machine"}"#,
        )
    }
    fn encode(input: &[u8]) -> Vec<u8> {
        encode_portable_winget_review(input, NONE).unwrap()
    }
    fn fixture() -> Vec<u8> {
        encode(&sample())
    }
    fn broken(value: &PortableWinGetReview) -> Vec<u8> {
        serialize(value).unwrap()
    }
    fn model() -> PortableWinGetReview {
        decode_portable_winget_review(&fixture()).unwrap()
    }
    fn body(bytes: &[u8]) -> Vec<u8> {
        verified_body(bytes).unwrap().to_vec()
    }
    fn body_changed(bytes: &[u8], at: usize, v: u8) -> Vec<u8> {
        let mut b = body(bytes);
        b[at] = v;
        seal(&b).unwrap()
    }
    fn locate(haystack: &[u8], needle: &[u8]) -> usize {
        haystack
            .windows(needle.len())
            .position(|part| part == needle)
            .unwrap()
    }
    fn contains(haystack: &[u8], needle: &str) -> bool {
        haystack
            .windows(needle.len())
            .any(|part| part == needle.as_bytes())
    }
    // Read exact positions for the owned one-row fixture, not arbitrary data.
    // These helpers deliberately forge bounded malformed declarations/checksums
    // for decoder rejection; no IO or WinGet command.
    struct Offsets {
        client_presence: usize,
        creation: usize,
        source_count: usize,
        warnings: usize,
        rows_count: usize,
        flags: usize,
        version: usize,
        channel: usize,
        scope: usize,
    }
    fn offsets(b: &[u8]) -> Offsets {
        let mut r = Reader::new(b);
        r.u32().unwrap();
        r.digest().unwrap();
        r.byte().unwrap();
        let client_presence = r.at;
        if r.boolean().unwrap() {
            r.text(CLIENT_VERSION_BYTES).unwrap();
        }
        let creation = r.at;
        r.boolean().unwrap();
        let source_count = r.at;
        r.byte().unwrap();
        let warnings = r.at;
        r.warnings().unwrap();
        let rows_count = r.at;
        assert_eq!(r.u16().unwrap(), 1);
        r.digest().unwrap();
        let flags = r.at;
        r.byte().unwrap();
        r.text(ID_BYTES).unwrap();
        let version = r.at;
        r.version().unwrap();
        let channel = r.at;
        r.channel().unwrap();
        let scope = r.at;
        r.scope().unwrap();
        assert!(r.finished());
        Offsets {
            client_presence,
            creation,
            source_count,
            warnings,
            rows_count,
            flags,
            version,
            channel,
            scope,
        }
    }
    fn row<'a>(value: &'a PortableWinGetReview, id: &str) -> &'a PortableWinGetReviewRow {
        value
            .rows()
            .iter()
            .find(|r| r.package_identifier() == id)
            .unwrap()
    }

    #[test]
    fn roundtrip_v1_v2_and_zero_rows() {
        let v1_bytes = v1(&[group(SOURCE_A, r#"{"Id":"Example.Legacy"}"#)]);
        let v2_bytes = sample();
        for (input, schema) in [
            (v1_bytes, WinGetExportSchema::V1),
            (v2_bytes, WinGetExportSchema::V2),
        ] {
            let bytes = encode(&input);
            let decoded = decode_portable_winget_review(&bytes).unwrap();
            assert_eq!(decoded.schema(), schema);
            assert_eq!(decoded.rows().len(), 1);
            assert_eq!(decoded.source_count(), 1);
            assert_eq!(serialize(&decoded).unwrap(), bytes);
            assert_eq!(
                decoded.export_coverage(),
                WinGetReviewEvidence::ExportOnlyNotComplete
            );
            verify_portable_winget_review_source(&bytes, &input, NONE).unwrap();
        }
        let zero = v2(&[]);
        let d = decode_portable_winget_review(&encode(&zero)).unwrap();
        assert_eq!(d.source_count(), 0);
        assert!(d.rows().is_empty());
        assert_eq!(
            d.export_coverage(),
            WinGetReviewEvidence::ExportOnlyNotComplete
        );
        let optional =
            br#"{"$schema":"https://aka.ms/winget-packages.schema.2.0.json","Sources":[]}"#;
        let d = decode_portable_winget_review(&encode(optional)).unwrap();
        assert_eq!(d.declared_client_version(), None);
        assert!(!d.creation_date_declared());
    }
    #[test]
    fn source_exact_byte_binding_not_authentication() {
        let input = sample();
        let mut equivalent = input.clone();
        equivalent.push(b' ');
        let one = encode(&input);
        let two = encode(&equivalent);
        assert_ne!(one, two);
        let a = decode_portable_winget_review(&one).unwrap();
        let b = decode_portable_winget_review(&two).unwrap();
        assert_eq!(a.source_export_byte_length(), input.len() as u32);
        assert_eq!(a.source_export_sha256(), sha256_hex(&input));
        assert_ne!(a.source_export_sha256(), b.source_export_sha256());
        assert_eq!(a.rows(), b.rows());
        assert_eq!(
            a.manifest_authentication(),
            WinGetReviewEvidence::NotVerified
        );
        assert_eq!(
            a.scope(),
            PortableWinGetReviewScope::DeclarationsOnlyNoActionAuthority
        );
        assert!(a.creation_date_declared());
    }
    #[test]
    fn malformed_export_source_rejected() {
        for input in [
            b"not JSON".as_slice(),
            b"{}".as_slice(),
            br#"{"$schema":"https://example.invalid/unknown","Sources":[]}"#.as_slice(),
        ] {
            assert!(matches!(
                encode_portable_winget_review(input, NONE),
                Err(Error::SourceRejected(_))
            ));
        }
        let mut bytes = sample();
        bytes.push(b'!');
        assert!(matches!(
            encode_portable_winget_review(&bytes, NONE),
            Err(Error::SourceRejected(_))
        ));
    }
    #[test]
    fn source_redaction_removes_name_id_type_and_argument() {
        let input = sample();
        let bytes = encode(&input);
        let decoded = decode_portable_winget_review(&bytes).unwrap();
        let existing = review_winget_export_bytes(&input, NONE).unwrap();
        assert_eq!(
            decoded.rows()[0].source_binding_sha256(),
            existing.rows()[0].source().binding_sha256()
        );
        for omitted in [
            "OwnedSyntheticSourceName",
            "Owned.Synthetic.Source",
            "Owned.Synthetic.Type",
            "OWNED_SOURCE_ARGUMENT_MARKER",
            "https://example.invalid/",
            "2026-01-01T12:00:00Z",
        ] {
            assert!(!contains(&bytes, omitted));
        }
        assert!(decoded.rows()[0].source_argument_nonempty_declared());
        assert_eq!(
            decoded.rows()[0].source_trust(),
            WinGetReviewEvidence::NotVerified
        );
    }
    #[test]
    fn switches_presence_only() {
        let input = pack(
            r#"{"PackageIdentifier":"Example.App","InitialOverrideArguments":"OWNED_OVERRIDE_MARKER","InitialCustomSwitches":"OWNED_CUSTOM_MARKER"},{"PackageIdentifier":"Example.Empty","InitialOverrideArguments":""}"#,
        );
        let bytes = encode(&input);
        let d = decode_portable_winget_review(&bytes).unwrap();
        assert!(row(&d, "Example.App").initial_override_arguments_present());
        assert!(row(&d, "Example.App").initial_custom_switches_present());
        assert!(row(&d, "Example.Empty").initial_override_arguments_present());
        assert!(!row(&d, "Example.Empty").initial_custom_switches_present());
        assert!(!contains(&bytes, "OWNED_OVERRIDE_MARKER"));
        assert!(!contains(&bytes, "OWNED_CUSTOM_MARKER"));
        assert!(!contains(&bytes, "InitialOverrideArguments"));
        assert!(!contains(&bytes, "InitialCustomSwitches"));
    }
    #[test]
    fn optional_warning_counts_not_complete() {
        let source = sample();
        let options = [
            NONE,
            WinGetWarningDeclaration::CallerDeclared {
                warning_count: None,
                unmatched_application_count: None,
            },
            WinGetWarningDeclaration::CallerDeclared {
                warning_count: Some(0),
                unmatched_application_count: Some(0),
            },
            WinGetWarningDeclaration::CallerDeclared {
                warning_count: Some(u64::MAX),
                unmatched_application_count: Some(7),
            },
        ];
        let mut unique = BTreeSet::new();
        for opt in options {
            let bytes = encode_portable_winget_review(&source, opt).unwrap();
            let d = decode_portable_winget_review(&bytes).unwrap();
            assert_eq!(d.warning_declaration(), opt);
            assert_eq!(
                d.export_coverage(),
                WinGetReviewEvidence::ExportOnlyNotComplete
            );
            assert!(unique.insert(bytes));
        }
    }
    #[test]
    fn version_missing_empty_unknown_exact() {
        let source = pack(
            r#"{"PackageIdentifier":"A.Missing"},{"PackageIdentifier":"B.Empty","Version":""},{"PackageIdentifier":"C.Unknown","Version":"unknown"},{"PackageIdentifier":"D.Latest","Version":"LATEST"},{"PackageIdentifier":"E.Exact","Version":"1.2.3-preview"},{"PackageIdentifier":"F.Star","Version":"*"}"#,
        );
        let d = decode_portable_winget_review(&encode(&source)).unwrap();
        assert_eq!(
            row(&d, "A.Missing").declared_version(),
            &WinGetDeclaredVersion::Missing
        );
        assert_eq!(
            row(&d, "B.Empty").declared_version(),
            &WinGetDeclaredVersion::EmptyDeclared
        );
        for (id, v) in [
            ("C.Unknown", "unknown"),
            ("D.Latest", "LATEST"),
            ("F.Star", "*"),
        ] {
            assert_eq!(
                row(&d, id).declared_version(),
                &WinGetDeclaredVersion::UnknownOrUnpinnedDeclared(v.into())
            );
        }
        assert_eq!(
            row(&d, "E.Exact").declared_version(),
            &WinGetDeclaredVersion::ExactDeclaredString("1.2.3-preview".into())
        );
        assert_eq!(
            row(&d, "E.Exact").version_availability(),
            WinGetReviewEvidence::NotAssessed
        );
    }
    #[test]
    fn channel_and_scope_distinct() {
        let source = pack(
            r#"{"PackageIdentifier":"A.Missing"},{"PackageIdentifier":"B.Empty","Channel":"","Scope":"user"},{"PackageIdentifier":"C.Named","Channel":"تجريبي","Scope":"machine"}"#,
        );
        let d = decode_portable_winget_review(&encode(&source)).unwrap();
        assert_eq!(
            row(&d, "A.Missing").declared_channel(),
            &WinGetDeclaredChannel::Missing
        );
        assert_eq!(
            row(&d, "A.Missing").declared_scope(),
            WinGetDeclaredScope::NotDeclared
        );
        assert_eq!(
            row(&d, "B.Empty").declared_channel(),
            &WinGetDeclaredChannel::EmptyDeclared
        );
        assert_eq!(
            row(&d, "B.Empty").declared_scope(),
            WinGetDeclaredScope::User
        );
        assert_eq!(
            row(&d, "C.Named").declared_channel(),
            &WinGetDeclaredChannel::Named("تجريبي".into())
        );
        assert_eq!(
            row(&d, "C.Named").declared_scope(),
            WinGetDeclaredScope::Machine
        );
    }
    #[test]
    fn stable_sorted_groups_preserve_unicode() {
        let g1 = group(
            SOURCE_A,
            r#"{"PackageIdentifier":"Z.Last"},{"PackageIdentifier":"برنامج.تجريبي","Version":"نسخة-1"},{"PackageIdentifier":"A.First"}"#,
        );
        let g2 = group(SOURCE_B, r#"{"PackageIdentifier":"Second.App"}"#);
        let source = v2(&[g1.clone(), g2.clone()]);
        let reordered = v2(&[g2, g1]);
        let a = decode_portable_winget_review(&encode(&source)).unwrap();
        let b = decode_portable_winget_review(&encode(&reordered)).unwrap();
        assert_eq!(a.rows(), b.rows());
        assert_ne!(a.source_export_sha256(), b.source_export_sha256());
        assert!(a.rows().windows(2).all(|w| key(&w[0]) < key(&w[1])));
        let r = row(&a, "برنامج.تجريبي");
        assert!(r.unicode_identity_review_declared());
        assert!(r.source_identity_review_required());
        assert_eq!(
            r.declared_version(),
            &WinGetDeclaredVersion::ExactDeclaredString("نسخة-1".into())
        );
    }
    #[test]
    fn duplicate_normalized_id_same_source_refused() {
        let source =
            pack(r#"{"PackageIdentifier":"Example.App"},{"PackageIdentifier":"example.app"}"#);
        assert_eq!(
            encode_portable_winget_review(&source, NONE),
            Err(Error::SourceRejected(WinGetReviewError::DuplicatePackage))
        );
        let mut d = model();
        let mut duplicate = d.rows[0].clone();
        duplicate.id = "example.app".into();
        d.rows.push(duplicate);
        assert_eq!(
            decode_portable_winget_review(&broken(&d)),
            Err(Error::DuplicateRow)
        );
    }
    #[test]
    fn across_source_ambiguity_derived() {
        let input = v2(&[
            group(SOURCE_A, r#"{"PackageIdentifier":"Example.App"}"#),
            group(
                SOURCE_B,
                r#"{"PackageIdentifier":"example.app"},{"PackageIdentifier":"Another.App"}"#,
            ),
        ]);
        let d = decode_portable_winget_review(&encode(&input)).unwrap();
        assert_eq!(d.source_count(), 2);
        assert_eq!(d.rows().len(), 3);
        assert!(row(&d, "Example.App").same_id_across_sources_ambiguous());
        assert!(row(&d, "example.app").same_id_across_sources_ambiguous());
        assert!(!row(&d, "Another.App").same_id_across_sources_ambiguous());
        assert_ne!(
            row(&d, "Example.App").source_binding_sha256(),
            row(&d, "example.app").source_binding_sha256()
        );
    }
    #[test]
    fn mandatory_source_identity_review_even_ascii() {
        let ordinary = model();
        assert!(!ordinary.rows()[0].unicode_identity_review_declared());
        assert!(ordinary.rows()[0].source_identity_review_required());
        assert_eq!(
            ordinary.rows()[0].source_trust(),
            WinGetReviewEvidence::NotVerified
        );
        let source = v2(&[group(SOURCE_U, r#"{"PackageIdentifier":"Example.App"}"#)]);
        let u = decode_portable_winget_review(&encode(&source)).unwrap();
        assert!(u.rows()[0].unicode_identity_review_declared());
        assert!(u.rows()[0].source_identity_review_required());
        assert!(!contains(&encode(&source), "مصدر.تجريبي"));
    }
    #[test]
    fn oversized_and_truncated_input_refused() {
        let bytes = vec![0; MAX_PORTABLE_WINGET_REVIEW_BYTES + 1];
        assert_eq!(decode_portable_winget_review(&bytes), Err(Error::TooLarge));
        let max = seal(&vec![0; MAX_BODY]).unwrap();
        assert_eq!(max.len(), MAX_PORTABLE_WINGET_REVIEW_BYTES);
        assert!(decode_portable_winget_review(&max).is_err());
        assert_eq!(seal(&vec![0; MAX_BODY + 1]), Err(Error::TooLarge));
        assert!(matches!(
            encode_portable_winget_review(&vec![b' '; MAX_WINGET_EXPORT_REVIEW_BYTES + 1], NONE),
            Err(Error::SourceRejected(WinGetReviewError::InputTooLarge))
        ));
        let bytes = fixture();
        for n in [
            0,
            1,
            HEADER - 1,
            HEADER,
            HEADER + DIGEST - 1,
            bytes.len() - 1,
        ] {
            assert!(decode_portable_winget_review(&bytes[..n]).is_err());
        }
        let mut b = body(&bytes);
        b.pop();
        assert!(decode_portable_winget_review(&seal(&b).unwrap()).is_err());
        let o = offsets(&body(&bytes));
        let mut b = body(&bytes);
        b[o.rows_count..o.rows_count + 2].copy_from_slice(&(1025u16).to_le_bytes());
        assert_eq!(
            decode_portable_winget_review(&seal(&b).unwrap()),
            Err(Error::InvalidField)
        );
        let mut b = body(&bytes);
        b[o.flags + 1..o.flags + 3].copy_from_slice(&u16::MAX.to_le_bytes());
        assert_eq!(
            decode_portable_winget_review(&seal(&b).unwrap()),
            Err(Error::InvalidField)
        );
    }
    #[test]
    fn header_version_body_length_checksum_and_trailing_refused() {
        let bytes = fixture();
        let mut bad = bytes.clone();
        bad[0] ^= 1;
        assert_eq!(decode_portable_winget_review(&bad), Err(Error::BadMagic));
        let mut bad = bytes.clone();
        bad[8] = 2;
        assert_eq!(
            decode_portable_winget_review(&bad),
            Err(Error::UnsupportedVersion)
        );
        let mut bad = bytes.clone();
        bad[10] ^= 1;
        assert_eq!(
            decode_portable_winget_review(&bad),
            Err(Error::LengthMismatch)
        );
        let mut bad = bytes.clone();
        let last = bad.len() - 1;
        bad[last] = if bad[last] == b'a' { b'b' } else { b'a' };
        assert_eq!(
            decode_portable_winget_review(&bad),
            Err(Error::IntegrityMismatch)
        );
        let mut bad = bytes.clone();
        bad.push(b' ');
        assert_eq!(
            decode_portable_winget_review(&bad),
            Err(Error::LengthMismatch)
        );
        let mut b = body(&bytes);
        b.push(0);
        assert_eq!(
            decode_portable_winget_review(&seal(&b).unwrap()),
            Err(Error::LengthMismatch)
        );
    }
    #[test]
    fn invalid_digest_and_source_input_len_refused() {
        let bytes = fixture();
        assert_eq!(
            decode_portable_winget_review(&body_changed(&bytes, 4, b'G')),
            Err(Error::InvalidDigest)
        );
        let o = offsets(&body(&bytes));
        assert_eq!(
            decode_portable_winget_review(&body_changed(&bytes, o.flags - DIGEST, b'A')),
            Err(Error::InvalidDigest)
        );
        let mut b = body(&bytes);
        b[0..4].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            decode_portable_winget_review(&seal(&b).unwrap()),
            Err(Error::InvalidField)
        );
        let mut b = body(&bytes);
        b[0..4].copy_from_slice(&((MAX_WINGET_EXPORT_REVIEW_BYTES + 1) as u32).to_le_bytes());
        assert_eq!(
            decode_portable_winget_review(&seal(&b).unwrap()),
            Err(Error::InvalidField)
        );
        let mut bad = bytes.clone();
        let end = bad.len() - 1;
        bad[end] = b'G';
        assert_eq!(
            decode_portable_winget_review(&bad),
            Err(Error::InvalidDigest)
        );
    }
    #[test]
    fn invalid_utf8_or_unsafe_id_refused() {
        let bytes = fixture();
        let b = body(&bytes);
        let id = locate(&b, b"Example.App");
        assert_eq!(
            decode_portable_winget_review(&body_changed(&bytes, id, 0xff)),
            Err(Error::InvalidUtf8)
        );
        for bad in [
            "-switch",
            "folder/path",
            "bad\u{202e}visible",
            " leading",
            "bad name",
        ] {
            let mut d = model();
            d.rows[0].id = bad.into();
            assert_eq!(
                decode_portable_winget_review(&broken(&d)),
                Err(Error::InvalidField)
            );
        }
    }
    #[test]
    fn invalid_version_channel_scope_tags_refused() {
        let bytes = fixture();
        let o = offsets(&body(&bytes));
        for at in [o.version, o.channel, o.scope] {
            assert_eq!(
                decode_portable_winget_review(&body_changed(&bytes, at, 99)),
                Err(Error::InvalidTag)
            );
        }
        let mut d = model();
        d.rows[0].version = WinGetDeclaredVersion::ExactDeclaredString("unknown".into());
        assert_eq!(
            decode_portable_winget_review(&broken(&d)),
            Err(Error::InvalidField)
        );
        let mut d = model();
        d.rows[0].version = WinGetDeclaredVersion::UnknownOrUnpinnedDeclared("1.2.3".into());
        assert_eq!(
            decode_portable_winget_review(&broken(&d)),
            Err(Error::InvalidField)
        );
        let mut d = model();
        d.rows[0].channel = WinGetDeclaredChannel::Named("".into());
        assert_eq!(
            decode_portable_winget_review(&broken(&d)),
            Err(Error::InvalidField)
        );
    }
    #[test]
    fn invalid_flags_v1_switches_and_unicode_priority_refused() {
        let bytes = fixture();
        let o = offsets(&body(&bytes));
        assert_eq!(
            decode_portable_winget_review(&body_changed(&bytes, o.flags, 0x80)),
            Err(Error::InvalidFlags)
        );
        let bytes = encode(&v1(&[group(SOURCE_A, r#"{"Id":"Example.Legacy"}"#)]));
        let o = offsets(&body(&bytes));
        assert_eq!(
            decode_portable_winget_review(&body_changed(&bytes, o.flags, OVERRIDE_PRESENT)),
            Err(Error::InvalidFlags)
        );
        assert_eq!(
            decode_portable_winget_review(&body_changed(&bytes, o.flags, CUSTOM_PRESENT)),
            Err(Error::InvalidFlags)
        );
        let bytes = encode(&pack(r#"{"PackageIdentifier":"برنامج.تجريبي"}"#));
        let o = offsets(&body(&bytes));
        assert_eq!(
            decode_portable_winget_review(&body_changed(&bytes, o.flags, 0)),
            Err(Error::InvalidFlags)
        );
    }
    #[test]
    fn inconsistent_source_group_count_or_flags_refused() {
        let bytes = fixture();
        let o = offsets(&body(&bytes));
        assert_eq!(
            decode_portable_winget_review(&body_changed(&bytes, o.source_count, 2)),
            Err(Error::InconsistentGroups)
        );
        assert_eq!(
            decode_portable_winget_review(&body_changed(&bytes, o.source_count, 33)),
            Err(Error::InvalidField)
        );
        let source = pack(r#"{"PackageIdentifier":"A.App"},{"PackageIdentifier":"B.App"}"#);
        let bytes = encode(&source);
        let mut d = decode_portable_winget_review(&bytes).unwrap();
        d.rows[0].flags ^= ARGUMENT_PRESENT;
        assert_eq!(
            decode_portable_winget_review(&broken(&d)),
            Err(Error::InconsistentGroups)
        );
        let mut d = decode_portable_winget_review(&bytes).unwrap();
        d.rows[0].flags |= UNICODE_REVIEW_DECLARED;
        assert_eq!(
            decode_portable_winget_review(&broken(&d)),
            Err(Error::InconsistentGroups)
        );
        let mut d = decode_portable_winget_review(&bytes).unwrap();
        d.rows[0].flags |= UNICODE_REVIEW_DECLARED;
        d.rows[1].flags |= UNICODE_REVIEW_DECLARED;
        let d = decode_portable_winget_review(&broken(&d)).unwrap();
        assert!(d.rows().iter().all(|r| r.source_identity_review_required()));
        assert_eq!(
            d.manifest_authentication(),
            WinGetReviewEvidence::NotVerified
        );
    }
    #[test]
    fn noncanonical_order_or_duplicate_row_refused() {
        let source = pack(r#"{"PackageIdentifier":"B.App"},{"PackageIdentifier":"A.App"}"#);
        let bytes = encode(&source);
        let mut d = decode_portable_winget_review(&bytes).unwrap();
        assert_eq!(d.rows()[0].package_identifier(), "A.App");
        d.rows.swap(0, 1);
        assert_eq!(
            decode_portable_winget_review(&broken(&d)),
            Err(Error::NonCanonicalOrder)
        );
        let mut d = decode_portable_winget_review(&bytes).unwrap();
        d.rows[1] = d.rows[0].clone();
        assert_eq!(
            decode_portable_winget_review(&broken(&d)),
            Err(Error::DuplicateRow)
        );
    }
    #[test]
    fn warning_tags_and_booleans_strict() {
        let bytes = fixture();
        let o = offsets(&body(&bytes));
        for at in [o.client_presence, o.creation, o.warnings] {
            assert_eq!(
                decode_portable_winget_review(&body_changed(&bytes, at, 2)),
                Err(Error::InvalidTag)
            );
        }
        let bytes = encode_portable_winget_review(
            &sample(),
            WinGetWarningDeclaration::CallerDeclared {
                warning_count: None,
                unmatched_application_count: None,
            },
        )
        .unwrap();
        let o = offsets(&body(&bytes));
        assert_eq!(
            decode_portable_winget_review(&body_changed(&bytes, o.warnings + 1, 2)),
            Err(Error::InvalidTag)
        );
        let mut d = model();
        d.schema = WinGetExportSchema::V1;
        d.declared_client_version = None;
        assert_eq!(
            decode_portable_winget_review(&broken(&d)),
            Err(Error::InvalidField)
        );
    }
    #[test]
    fn same_length_change_or_recomputed_declaration_not_authentication() {
        let bytes = fixture();
        let mut b = body(&bytes);
        let at = locate(&b, b"Example.App");
        b[at + 8] = b'X';
        let mut corrupt = bytes.clone();
        corrupt[HEADER + at + 8] = b'X';
        assert_eq!(
            decode_portable_winget_review(&corrupt),
            Err(Error::IntegrityMismatch)
        );
        let rechecked = seal(&b).unwrap();
        let d = decode_portable_winget_review(&rechecked).unwrap();
        assert_ne!(d.rows()[0].package_identifier(), "Example.App");
        assert_eq!(
            d.manifest_authentication(),
            WinGetReviewEvidence::NotVerified
        );
        assert!(d.rows()[0].source_identity_review_required());
        assert_eq!(
            verify_portable_winget_review_source(&rechecked, &sample(), NONE),
            Err(Error::SourceBindingMismatch)
        );
    }
    #[test]
    fn source_check_requires_exact_warning_and_bytes() {
        let source = sample();
        let bytes = encode(&source);
        verify_portable_winget_review_source(&bytes, &source, NONE).unwrap();
        let mut equivalent = source.clone();
        equivalent.push(b' ');
        assert_eq!(
            verify_portable_winget_review_source(&bytes, &equivalent, NONE),
            Err(Error::SourceBindingMismatch)
        );
        let warnings = WinGetWarningDeclaration::CallerDeclared {
            warning_count: Some(0),
            unmatched_application_count: None,
        };
        assert_eq!(
            verify_portable_winget_review_source(&bytes, &source, warnings),
            Err(Error::SourceBindingMismatch)
        );
        assert_eq!(
            verify_portable_winget_review_source(b"", &source, NONE),
            Err(Error::LengthMismatch)
        );
    }
    #[test]
    fn no_plan_rehydration_or_operation_evidence_debug_redacted() {
        let d = model();
        let r = &d.rows()[0];
        use WinGetReviewEvidence::{NotAssessed, NotPerformed, NotVerified};
        for e in [
            r.source_trust(),
            r.installer_digest(),
            r.license_or_activation(),
            d.manifest_authentication(),
        ] {
            assert_eq!(e, NotVerified);
        }
        for e in [
            r.version_availability(),
            r.target_installation(),
            r.offline_package(),
        ] {
            assert_eq!(e, NotAssessed);
        }
        for e in [
            r.credential_store_access(),
            r.actual_installation(),
            r.binary_transfer(),
            r.settings_transfer(),
            r.command_generated(),
        ] {
            assert_eq!(e, NotPerformed);
        }
        assert_eq!(
            d.scope(),
            PortableWinGetReviewScope::DeclarationsOnlyNoActionAuthority
        );
        let debug = format!("{d:?} {r:?}");
        for omitted in [
            r.package_identifier(),
            r.source_binding_sha256(),
            d.source_export_sha256(),
            "OwnedSyntheticSourceName",
            "1.2.3-preview",
            "Stable",
            "OWNED_SOURCE_ARGUMENT_MARKER",
        ] {
            assert!(!debug.contains(omitted));
        }
        // Public reexports are byte-only and return a different declaration type.
        let decoded: crate::PortableWinGetReview =
            crate::decode_portable_winget_review(&fixture()).unwrap();
        assert_eq!(decoded, d);
    }
}
