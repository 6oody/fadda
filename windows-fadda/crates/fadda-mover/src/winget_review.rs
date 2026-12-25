//! Pure, bounded, fail-closed review subset of Microsoft's WinGet package-list
//! v1/v2 export JSON. It never invokes WinGet, contacts a source, generates a
//! command, obtains packages, selects files, writes data, imports or installs.
//! The caller supplies bytes; package/source declarations are not verified.
//! This is not the WinGet importer, a complete JSON-schema validator, or action authority.
//! Microsoft winget-cli pinned 3cd30920bb9b603bf350f92ec8578a9be9d68543,
//! packages.schema.1.0.json 45046371b56d63f83407a034e16b0fd36cbbd9dc,
//! packages.schema.2.0.json babc41d27e3f360c2930dddde2b213ac92ce14e8.
//! Additional properties allowed by WinGet are intentionally refused here
//! until reviewed; this is not the WinGet importer or complete schema validator.
use fadda_core::crypto::sha256_hex;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

mod portable_projection;
pub use self::portable_projection::{
    decode_portable_winget_review, encode_portable_winget_review,
    verify_portable_winget_review_source, PortableWinGetReview, PortableWinGetReviewError,
    PortableWinGetReviewRow, PortableWinGetReviewScope, MAX_PORTABLE_WINGET_REVIEW_BYTES,
    PORTABLE_WINGET_REVIEW_VERSION,
};

const SCHEMA_V1: &str = "https://aka.ms/winget-packages.schema.1.0.json";
const SCHEMA_V2: &str = "https://aka.ms/winget-packages.schema.2.0.json";
/// Maximum review input bytes before UTF-8 or JSON interpretation.
pub const MAX_WINGET_EXPORT_REVIEW_BYTES: usize = 256 * 1024;
const MAX_DEPTH: usize = 10;
const MAX_NODES: usize = 8192;
const MAX_STRING: usize = 4096;
const MAX_OBJECT: usize = 32;
const MAX_SOURCES: usize = 32;
const MAX_PACKAGES: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinGetReviewError {
    InputTooLarge,
    InvalidUtf8,
    JsonSyntax,
    UnsupportedJsonValue,
    DepthLimit,
    NodeLimit,
    StringLimit,
    ObjectLimit,
    DuplicateField,
    UnknownField,
    MissingField,
    WrongType,
    UnknownSchema,
    InvalidClientVersion,
    InvalidCreationMetadata,
    TooManySources,
    TooManyPackages,
    EmptyPackageList,
    InvalidSourceDeclaration,
    DuplicateSource,
    InvalidPackageId,
    DuplicatePackage,
    InvalidVersion,
    InvalidChannel,
    InvalidScope,
}
impl fmt::Display for WinGetReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WinGet export review rejected: {self:?}")
    }
}
impl std::error::Error for WinGetReviewError {}

enum Node {
    Object(BTreeMap<String, Node>),
    Array(Vec<Node>),
    Text(String),
}
// Deliberately no Debug on parsed tree: source Argument and installer arguments
// are caller-supplied potentially private strings, never formatted in errors.
struct Parser<'a> {
    text: &'a str,
    offset: usize,
    nodes: usize,
}
impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.offset).copied()
    }
    fn space(&mut self) {
        while self
            .peek()
            .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        {
            self.offset += 1;
        }
    }
    fn consume(&mut self, b: u8) -> Result<(), WinGetReviewError> {
        if self.peek() == Some(b) {
            self.offset += 1;
            Ok(())
        } else {
            Err(WinGetReviewError::JsonSyntax)
        }
    }
    fn unicode_unit(&mut self) -> Result<u16, WinGetReviewError> {
        let mut value = 0u16;
        for _ in 0..4 {
            let byte = self.peek().ok_or(WinGetReviewError::JsonSyntax)?;
            let nibble = match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                b'A'..=b'F' => byte - b'A' + 10,
                _ => return Err(WinGetReviewError::JsonSyntax),
            };
            self.offset += 1;
            value = (value << 4) | u16::from(nibble);
        }
        Ok(value)
    }
    fn escaped_unicode(&mut self) -> Result<char, WinGetReviewError> {
        let high = self.unicode_unit()?;
        let scalar = if (0xd800..=0xdbff).contains(&high) {
            self.consume(b'\\')?;
            self.consume(b'u')?;
            let low = self.unicode_unit()?;
            if !(0xdc00..=0xdfff).contains(&low) {
                return Err(WinGetReviewError::JsonSyntax);
            }
            0x10000 + ((u32::from(high) - 0xd800) << 10) + (u32::from(low) - 0xdc00)
        } else if (0xdc00..=0xdfff).contains(&high) {
            return Err(WinGetReviewError::JsonSyntax);
        } else {
            u32::from(high)
        };
        char::from_u32(scalar).ok_or(WinGetReviewError::JsonSyntax)
    }
    fn string(&mut self) -> Result<String, WinGetReviewError> {
        self.consume(b'"')?;
        let mut output = String::new();
        loop {
            match self.peek().ok_or(WinGetReviewError::JsonSyntax)? {
                b'"' => {
                    self.offset += 1;
                    return Ok(output);
                }
                b'\\' => {
                    self.offset += 1;
                    let escaped = self.peek().ok_or(WinGetReviewError::JsonSyntax)?;
                    self.offset += 1;
                    output.push(match escaped {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => self.escaped_unicode()?,
                        _ => return Err(WinGetReviewError::JsonSyntax),
                    });
                }
                0..=0x1f => return Err(WinGetReviewError::JsonSyntax),
                _ => {
                    // Input was validated UTF-8 before parsing; cursor moves
                    // by complete scalars for raw string content.
                    let ch = self
                        .text
                        .get(self.offset..)
                        .and_then(|s| s.chars().next())
                        .ok_or(WinGetReviewError::JsonSyntax)?;
                    self.offset += ch.len_utf8();
                    output.push(ch);
                }
            }
            if output.len() > MAX_STRING {
                return Err(WinGetReviewError::StringLimit);
            }
        }
    }
    fn value(&mut self, depth: usize) -> Result<Node, WinGetReviewError> {
        if depth > MAX_DEPTH {
            return Err(WinGetReviewError::DepthLimit);
        }
        if self.nodes >= MAX_NODES {
            return Err(WinGetReviewError::NodeLimit);
        }
        self.nodes += 1;
        self.space();
        match self.peek() {
            Some(b'{') => {
                self.offset += 1;
                self.space();
                let mut map = BTreeMap::new();
                if self.peek() == Some(b'}') {
                    self.offset += 1;
                    return Ok(Node::Object(map));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    if map.contains_key(&key) {
                        return Err(WinGetReviewError::DuplicateField);
                    }
                    if map.len() >= MAX_OBJECT {
                        return Err(WinGetReviewError::ObjectLimit);
                    }
                    self.space();
                    self.consume(b':')?;
                    let value = self.value(depth + 1)?;
                    map.insert(key, value);
                    self.space();
                    match self.peek() {
                        Some(b',') => {
                            self.offset += 1;
                        }
                        Some(b'}') => {
                            self.offset += 1;
                            break;
                        }
                        _ => return Err(WinGetReviewError::JsonSyntax),
                    }
                }
                Ok(Node::Object(map))
            }
            Some(b'[') => {
                self.offset += 1;
                self.space();
                let mut array = Vec::new();
                if self.peek() == Some(b']') {
                    self.offset += 1;
                    return Ok(Node::Array(array));
                }
                loop {
                    array.push(self.value(depth + 1)?);
                    self.space();
                    match self.peek() {
                        Some(b',') => {
                            self.offset += 1;
                        }
                        Some(b']') => {
                            self.offset += 1;
                            break;
                        }
                        _ => return Err(WinGetReviewError::JsonSyntax),
                    }
                }
                Ok(Node::Array(array))
            }
            Some(b'"') => Ok(Node::Text(self.string()?)),
            Some(b'n' | b't' | b'f' | b'-' | b'0'..=b'9') => {
                Err(WinGetReviewError::UnsupportedJsonValue)
            }
            _ => Err(WinGetReviewError::JsonSyntax),
        }
    }
}
fn parse_text(input: &[u8]) -> Result<Node, WinGetReviewError> {
    if input.len() > MAX_WINGET_EXPORT_REVIEW_BYTES {
        return Err(WinGetReviewError::InputTooLarge);
    }
    let text = std::str::from_utf8(input).map_err(|_| WinGetReviewError::InvalidUtf8)?;
    let mut parser = Parser {
        text,
        offset: 0,
        nodes: 0,
    };
    let root = parser.value(0)?;
    parser.space();
    if parser.offset != text.len() {
        return Err(WinGetReviewError::JsonSyntax);
    }
    Ok(root)
}
type Object = BTreeMap<String, Node>;
fn object(node: &Node) -> Result<&Object, WinGetReviewError> {
    match node {
        Node::Object(map) => Ok(map),
        _ => Err(WinGetReviewError::WrongType),
    }
}
fn array(node: &Node) -> Result<&[Node], WinGetReviewError> {
    match node {
        Node::Array(values) => Ok(values),
        _ => Err(WinGetReviewError::WrongType),
    }
}
fn text(node: &Node) -> Result<&str, WinGetReviewError> {
    match node {
        Node::Text(value) => Ok(value),
        _ => Err(WinGetReviewError::WrongType),
    }
}
fn required<'a>(o: &'a Object, key: &str) -> Result<&'a Node, WinGetReviewError> {
    o.get(key).ok_or(WinGetReviewError::MissingField)
}
fn optional_text<'a>(o: &'a Object, key: &str) -> Result<Option<&'a str>, WinGetReviewError> {
    o.get(key).map(text).transpose()
}
fn allowed(o: &Object, keys: &[&str]) -> Result<(), WinGetReviewError> {
    if o.keys().any(|k| !keys.contains(&k.as_str())) {
        Err(WinGetReviewError::UnknownField)
    } else {
        Ok(())
    }
}
// Accept exact visible Unicode, without normalization or silently trimming;
// reject directional/invisible controls that can misrepresent metadata.
// Raw source/installer arguments are not displayed or replayed.
fn hidden_or_control(ch: char) -> bool {
    ch.is_control()
        || matches!(ch,
            '\u{00ad}' | '\u{034f}' | '\u{061c}' | '\u{180e}' |
            '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' |
            '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}')
}
fn safe_visible(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value.chars().count() <= max
        && value.trim() == value
        && !value.chars().any(hidden_or_control)
}
fn safe_identifier(value: &str, max: usize) -> bool {
    // Accept the ordinary punctuation used by WinGet identifiers (e.g. +)
    // and exact Unicode declarations, while rejecting path-like/control/space
    // or option-like inputs in this strict review subset. Never build commands.
    safe_visible(value, max)
        && !value.starts_with('-')
        && !value.starts_with('.')
        && !value.ends_with('.')
        && !value.chars().any(|ch| {
            ch.is_whitespace() || matches!(ch, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
}
fn safe_token(value: &str, max: usize) -> bool {
    let a = value.as_bytes();
    !a.is_empty()
        && a.len() <= max
        && a[0].is_ascii_alphanumeric()
        && a[a.len() - 1].is_ascii_alphanumeric()
        && a.iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(*b, b'.' | b'_' | b'-'))
}
/// Recognized package-list schema, not a verification of source authenticity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinGetExportSchema {
    V1,
    V2,
}

/// Exact declared text or explicit absence; never a resolved installer version.
#[derive(Clone, PartialEq, Eq)]
pub enum WinGetDeclaredVersion {
    Missing,
    EmptyDeclared,
    UnknownOrUnpinnedDeclared(String),
    ExactDeclaredString(String),
}
impl fmt::Debug for WinGetDeclaredVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Missing => "Missing",
            Self::EmptyDeclared => "EmptyDeclared",
            Self::UnknownOrUnpinnedDeclared(_) => "UnknownOrUnpinnedDeclared(..)",
            Self::ExactDeclaredString(_) => "ExactDeclaredString(..)",
        })
    }
}
/// Exact optional channel text, not an assumed source default.
#[derive(Clone, PartialEq, Eq)]
pub enum WinGetDeclaredChannel {
    Missing,
    EmptyDeclared,
    Named(String),
}
impl fmt::Debug for WinGetDeclaredChannel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Missing => "Missing",
            Self::EmptyDeclared => "EmptyDeclared",
            Self::Named(_) => "Named(..)",
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinGetDeclaredScope {
    NotDeclared,
    User,
    Machine,
}

/// Caller-supplied counts from separate export output, not fields in the JSON.
/// Unknown and explicitly declared zero are different. Even zero does not
/// establish complete app inventory, and counts are not authenticated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinGetWarningDeclaration {
    NotProvided,
    CallerDeclared {
        warning_count: Option<u64>,
        unmatched_application_count: Option<u64>,
    },
}
/// Absence of verified evidence or operations, never an action permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinGetReviewEvidence {
    NotVerified,
    NotAssessed,
    NotPerformed,
    ExportOnlyNotComplete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinGetNextReview {
    ResolveSameIdAcrossSources,
    ReviewUnicodeIdentityBeforeReinstall,
    ReviewRedactedInstallArguments,
    PinVersionAndReviewSource,
    VerifySourceVersionAndLocalOfflinePackageBeforeUserReinstall,
}
/// Declared source metadata. The raw Argument is never retained by this
/// description. Fingerprint binds exact decoded strings, not source trust.
#[derive(Clone, PartialEq, Eq)]
pub struct WinGetDeclaredSource {
    name: String,
    identifier: String,
    source_type: String,
    binding_sha: String,
    argument_nonempty: bool,
}
impl WinGetDeclaredSource {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn identifier(&self) -> &str {
        &self.identifier
    }
    pub fn source_type(&self) -> &str {
        &self.source_type
    }
    /// Exact length-framed metadata hash. Not authentication or anonymization.
    pub fn binding_sha256(&self) -> &str {
        &self.binding_sha
    }
    pub fn argument_nonempty(&self) -> bool {
        self.argument_nonempty
    }
}
impl fmt::Debug for WinGetDeclaredSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WinGetDeclaredSource")
            .field("argument_nonempty", &self.argument_nonempty)
            .finish_non_exhaustive()
    }
}
/// One declared package candidate, not an installed application or installer.
#[derive(Clone, PartialEq, Eq)]
pub struct WinGetPackageReview {
    source: WinGetDeclaredSource,
    id: String,
    version: WinGetDeclaredVersion,
    channel: WinGetDeclaredChannel,
    scope: WinGetDeclaredScope,
    initial_override_present: bool,
    initial_custom_present: bool,
    across_sources_ambiguity: bool,
    unicode_identity_review_required: bool,
    next: WinGetNextReview,
    source_trust: WinGetReviewEvidence,
    version_availability: WinGetReviewEvidence,
    target_installation: WinGetReviewEvidence,
    offline_package: WinGetReviewEvidence,
    installer_digest: WinGetReviewEvidence,
    license_or_activation: WinGetReviewEvidence,
    credential_store_access: WinGetReviewEvidence,
    actual_installation: WinGetReviewEvidence,
    binary_transfer: WinGetReviewEvidence,
    settings_transfer: WinGetReviewEvidence,
    command_generated: WinGetReviewEvidence,
}
impl WinGetPackageReview {
    pub fn source(&self) -> &WinGetDeclaredSource {
        &self.source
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
    /// Only field presence, never retained or replayed installer arguments.
    pub fn initial_override_arguments_present(&self) -> bool {
        self.initial_override_present
    }
    pub fn initial_custom_switches_present(&self) -> bool {
        self.initial_custom_present
    }
    pub fn same_id_across_sources_ambiguous(&self) -> bool {
        self.across_sources_ambiguity
    }
    /// Exact valid Unicode identifiers are preserved. Full Windows/source
    /// identity equivalence (Unicode normalization/casefold) is not established.
    pub fn unicode_identity_review_required(&self) -> bool {
        self.unicode_identity_review_required
    }
    pub fn next_review(&self) -> WinGetNextReview {
        self.next
    }
    pub fn source_trust(&self) -> WinGetReviewEvidence {
        self.source_trust
    }
    pub fn version_availability(&self) -> WinGetReviewEvidence {
        self.version_availability
    }
    pub fn target_installation(&self) -> WinGetReviewEvidence {
        self.target_installation
    }
    pub fn offline_package(&self) -> WinGetReviewEvidence {
        self.offline_package
    }
    pub fn installer_digest(&self) -> WinGetReviewEvidence {
        self.installer_digest
    }
    pub fn license_or_activation(&self) -> WinGetReviewEvidence {
        self.license_or_activation
    }
    pub fn credential_store_access(&self) -> WinGetReviewEvidence {
        self.credential_store_access
    }
    pub fn actual_installation(&self) -> WinGetReviewEvidence {
        self.actual_installation
    }
    pub fn binary_transfer(&self) -> WinGetReviewEvidence {
        self.binary_transfer
    }
    pub fn settings_transfer(&self) -> WinGetReviewEvidence {
        self.settings_transfer
    }
    pub fn command_generated(&self) -> WinGetReviewEvidence {
        self.command_generated
    }
}
impl fmt::Debug for WinGetPackageReview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WinGetPackageReview")
            .field("initial_override_present", &self.initial_override_present)
            .field("initial_custom_present", &self.initial_custom_present)
            .field("across_sources_ambiguity", &self.across_sources_ambiguity)
            .field(
                "unicode_identity_review_required",
                &self.unicode_identity_review_required,
            )
            .field("next", &self.next)
            .finish_non_exhaustive()
    }
}
/// Read-only package-list review; no runtime action authority or complete
/// inventory claim. Caller-facing getters expose declared metadata only;
/// Debug omits identifiers, versions, source arguments and installer switches.
#[derive(PartialEq, Eq)]
pub struct WinGetReviewPlan {
    schema: WinGetExportSchema,
    winget_version: Option<String>,
    creation_date_declared: bool,
    source_count: usize,
    rows: Vec<WinGetPackageReview>,
    export_coverage: WinGetReviewEvidence,
    warnings: WinGetWarningDeclaration,
    manifest_authentication: WinGetReviewEvidence,
}
impl WinGetReviewPlan {
    pub fn schema(&self) -> WinGetExportSchema {
        self.schema
    }
    pub fn declared_winget_version(&self) -> Option<&str> {
        self.winget_version.as_deref()
    }
    pub fn creation_date_declared(&self) -> bool {
        self.creation_date_declared
    }
    pub fn source_count(&self) -> usize {
        self.source_count
    }
    pub fn rows(&self) -> &[WinGetPackageReview] {
        &self.rows
    }
    pub fn export_coverage(&self) -> WinGetReviewEvidence {
        self.export_coverage
    }
    pub fn warning_declaration(&self) -> WinGetWarningDeclaration {
        self.warnings
    }
    pub fn manifest_authentication(&self) -> WinGetReviewEvidence {
        self.manifest_authentication
    }
}
impl fmt::Debug for WinGetReviewPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WinGetReviewPlan")
            .field("schema", &self.schema)
            .field("source_count", &self.source_count)
            .field("candidate_count", &self.rows.len())
            .field("warnings", &self.warnings)
            .field("export_coverage", &self.export_coverage)
            .finish_non_exhaustive()
    }
}

fn valid_client_version(value: &str, schema: WinGetExportSchema) -> bool {
    if value.len() > 64 {
        return false;
    }
    let value = if schema == WinGetExportSchema::V2 {
        value.strip_suffix("-preview").unwrap_or(value)
    } else {
        value
    };
    let parts: Vec<_> = value.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()))
}
// Narrow timestamp shape accepted by this review contract; no freshness,
// timezone conversion or trust claim. Reject malformed calendar dates rather
// than treating an arbitrary string as an official export's creation date.
fn valid_creation_date(value: &str) -> bool {
    if value.len() < 20 || value.len() > 64 || !value.is_ascii() {
        return false;
    }
    let bytes = value.as_bytes();
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return false;
    }
    fn number(b: &[u8]) -> Option<u32> {
        if b.is_empty() || !b.iter().all(u8::is_ascii_digit) {
            return None;
        }
        Some(b.iter().fold(0, |n, d| n * 10 + u32::from(*d - b'0')))
    }
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        number(&bytes[..4]),
        number(&bytes[5..7]),
        number(&bytes[8..10]),
        number(&bytes[11..13]),
        number(&bytes[14..16]),
        number(&bytes[17..19]),
    ) else {
        return false;
    };
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    if day == 0 || day > days || hour > 23 || minute > 59 || second > 59 {
        return false;
    }
    let mut offset = 19;
    if bytes.get(offset) == Some(&b'.') {
        offset += 1;
        let start = offset;
        while bytes.get(offset).is_some_and(u8::is_ascii_digit) {
            offset += 1;
        }
        if offset == start {
            return false;
        }
    }
    match bytes.get(offset) {
        Some(b'Z' | b'z') => offset + 1 == bytes.len(),
        Some(b'+' | b'-') if bytes.len() == offset + 6 && bytes[offset + 3] == b':' => {
            number(&bytes[offset + 1..offset + 3]).is_some_and(|h| h <= 23)
                && number(&bytes[offset + 4..offset + 6]).is_some_and(|m| m <= 59)
        }
        _ => false,
    }
}
fn declared_version(value: Option<&str>) -> Result<WinGetDeclaredVersion, WinGetReviewError> {
    Ok(match value {
        None => WinGetDeclaredVersion::Missing,
        Some("") => WinGetDeclaredVersion::EmptyDeclared,
        Some(v) if !safe_visible(v, 128) => return Err(WinGetReviewError::InvalidVersion),
        Some(v)
            if ["unknown", "latest", "any", "*"]
                .iter()
                .any(|k| v.eq_ignore_ascii_case(k)) =>
        {
            WinGetDeclaredVersion::UnknownOrUnpinnedDeclared(v.to_owned())
        }
        Some(v) => WinGetDeclaredVersion::ExactDeclaredString(v.to_owned()),
    })
}
fn declared_channel(value: Option<&str>) -> Result<WinGetDeclaredChannel, WinGetReviewError> {
    Ok(match value {
        None => WinGetDeclaredChannel::Missing,
        Some("") => WinGetDeclaredChannel::EmptyDeclared,
        Some(v) if !safe_visible(v, 64) => return Err(WinGetReviewError::InvalidChannel),
        Some(v) => WinGetDeclaredChannel::Named(v.to_owned()),
    })
}
fn declared_scope(value: Option<&str>) -> Result<WinGetDeclaredScope, WinGetReviewError> {
    Ok(match value {
        None => WinGetDeclaredScope::NotDeclared,
        Some("user") => WinGetDeclaredScope::User,
        Some("machine") => WinGetDeclaredScope::Machine,
        _ => return Err(WinGetReviewError::InvalidScope),
    })
}
fn source_binding(name: &str, identifier: &str, source_type: &str, argument: &str) -> String {
    let mut material = b"fadda-winget-declared-source-binding-v1\0".to_vec();
    for field in [name, identifier, source_type, argument] {
        material.extend_from_slice(&(field.len() as u32).to_le_bytes());
        material.extend_from_slice(field.as_bytes());
    }
    sha256_hex(&material)
}
fn parse_source(o: &Object) -> Result<WinGetDeclaredSource, WinGetReviewError> {
    allowed(o, &["Name", "Identifier", "Argument", "Type"])?;
    let name = text(required(o, "Name")?)?;
    let identifier = text(required(o, "Identifier")?)?;
    let argument = text(required(o, "Argument")?)?;
    let source_type = text(required(o, "Type")?)?;
    if !safe_visible(name, 128)
        || !safe_identifier(identifier, 256)
        || !safe_identifier(source_type, 128)
    {
        return Err(WinGetReviewError::InvalidSourceDeclaration);
    }
    // Argument may identify custom sources or contain private material. Only
    // exact binding digest enters receipt; no URL resolution or source contact.
    Ok(WinGetDeclaredSource {
        name: name.to_owned(),
        identifier: identifier.to_owned(),
        source_type: source_type.to_owned(),
        binding_sha: source_binding(name, identifier, source_type, argument),
        argument_nonempty: !argument.is_empty(),
    })
}
fn next_review(row: &WinGetPackageReview) -> WinGetNextReview {
    if row.across_sources_ambiguity {
        WinGetNextReview::ResolveSameIdAcrossSources
    } else if row.unicode_identity_review_required {
        WinGetNextReview::ReviewUnicodeIdentityBeforeReinstall
    } else if row.initial_override_present || row.initial_custom_present {
        WinGetNextReview::ReviewRedactedInstallArguments
    } else if !matches!(row.version, WinGetDeclaredVersion::ExactDeclaredString(_)) {
        WinGetNextReview::PinVersionAndReviewSource
    } else {
        WinGetNextReview::VerifySourceVersionAndLocalOfflinePackageBeforeUserReinstall
    }
}
/// Parse caller-provided bounded export bytes as review metadata only.
/// Recognizes the known v1 and v2 fields, accepts exact safe Unicode text,
/// rejects unknown/duplicate/malformed fields rather than guessing. This
/// intentionally stricter subset is not a full JSON-schema validator and may
/// refuse otherwise legal custom/future exports. No source lookup, command,
/// download or installation. Warning counts are external declarations;
/// the export never establishes a complete installed-program inventory.
pub fn review_winget_export_bytes(
    input: &[u8],
    warnings: WinGetWarningDeclaration,
) -> Result<WinGetReviewPlan, WinGetReviewError> {
    let root = parse_text(input)?;
    let o = object(&root)?;
    // Deliberately stricter than Winget's additionalProperties:true.
    // Unknown future metadata must be reviewed, not silently ignored.
    allowed(o, &["$schema", "WinGetVersion", "CreationDate", "Sources"])?;
    let schema = match text(required(o, "$schema")?)? {
        SCHEMA_V1 => WinGetExportSchema::V1,
        SCHEMA_V2 => WinGetExportSchema::V2,
        _ => return Err(WinGetReviewError::UnknownSchema),
    };
    let version = optional_text(o, "WinGetVersion")?;
    if schema == WinGetExportSchema::V1 && version.is_none() {
        return Err(WinGetReviewError::MissingField);
    }
    if version.is_some_and(|v| !valid_client_version(v, schema)) {
        return Err(WinGetReviewError::InvalidClientVersion);
    }
    let created = optional_text(o, "CreationDate")?;
    // Strict emitted timestamp shape, but not proof of freshness or source
    // trust; never used as an observation epoch.
    if created.is_some_and(|v| !valid_creation_date(v)) {
        return Err(WinGetReviewError::InvalidCreationMetadata);
    }
    let sources = array(required(o, "Sources")?)?;
    if sources.len() > MAX_SOURCES {
        return Err(WinGetReviewError::TooManySources);
    }
    let mut source_ids = BTreeSet::new();
    let mut rows = Vec::new();
    let mut package_counts = BTreeMap::<String, usize>::new();
    for source_node in sources {
        let group = object(source_node)?;
        allowed(group, &["SourceDetails", "Packages"])?;
        let source = parse_source(object(required(group, "SourceDetails")?)?)?;
        if !source_ids.insert(source.identifier.to_lowercase()) {
            return Err(WinGetReviewError::DuplicateSource);
        }
        let packs = array(required(group, "Packages")?)?;
        if packs.is_empty() {
            return Err(WinGetReviewError::EmptyPackageList);
        }
        if packs.len() > MAX_PACKAGES - rows.len() {
            return Err(WinGetReviewError::TooManyPackages);
        }
        let mut per_source = BTreeSet::new();
        for pkg in packs {
            let p = object(pkg)?;
            let keys_v1 = ["Id", "Version", "Channel", "Scope"];
            let keys_v2 = [
                "PackageIdentifier",
                "Version",
                "Channel",
                "Scope",
                "InitialOverrideArguments",
                "InitialCustomSwitches",
            ];
            let id_key = match schema {
                WinGetExportSchema::V1 => {
                    allowed(p, &keys_v1)?;
                    "Id"
                }
                WinGetExportSchema::V2 => {
                    allowed(p, &keys_v2)?;
                    "PackageIdentifier"
                }
            };
            let id = text(required(p, id_key)?)?;
            if !safe_identifier(id, 128) {
                return Err(WinGetReviewError::InvalidPackageId);
            }
            let normalized = id.to_lowercase();
            if !per_source.insert(normalized.clone()) {
                return Err(WinGetReviewError::DuplicatePackage);
            }
            *package_counts.entry(normalized).or_default() += 1;
            // Even presence of a string triggers manual review; exact
            // contents are deliberately omitted and never replayed.
            let override_present = optional_text(p, "InitialOverrideArguments")?.is_some();
            let custom_present = optional_text(p, "InitialCustomSwitches")?.is_some();
            let row = WinGetPackageReview {
                source: source.clone(),
                id: id.to_owned(),
                version: declared_version(optional_text(p, "Version")?)?,
                channel: declared_channel(optional_text(p, "Channel")?)?,
                scope: declared_scope(optional_text(p, "Scope")?)?,
                initial_override_present: override_present,
                initial_custom_present: custom_present,
                across_sources_ambiguity: false,
                unicode_identity_review_required: !source.identifier.is_ascii()
                    || !source.source_type.is_ascii()
                    || !id.is_ascii(),
                next: WinGetNextReview::PinVersionAndReviewSource,
                source_trust: WinGetReviewEvidence::NotVerified,
                version_availability: WinGetReviewEvidence::NotAssessed,
                target_installation: WinGetReviewEvidence::NotAssessed,
                offline_package: WinGetReviewEvidence::NotAssessed,
                installer_digest: WinGetReviewEvidence::NotVerified,
                license_or_activation: WinGetReviewEvidence::NotVerified,
                credential_store_access: WinGetReviewEvidence::NotPerformed,
                actual_installation: WinGetReviewEvidence::NotPerformed,
                binary_transfer: WinGetReviewEvidence::NotPerformed,
                settings_transfer: WinGetReviewEvidence::NotPerformed,
                command_generated: WinGetReviewEvidence::NotPerformed,
            };
            rows.push(row);
        }
    }
    for row in &mut rows {
        row.across_sources_ambiguity = package_counts[&row.id.to_lowercase()] > 1;
        row.next = next_review(row);
    }
    // Export data can be incomplete and manually edited. Unknown warning
    // count is not zero; empty rows are not proof no installed apps.
    Ok(WinGetReviewPlan {
        schema,
        winget_version: version.map(str::to_owned),
        creation_date_declared: created.is_some(),
        source_count: sources.len(),
        rows,
        export_coverage: WinGetReviewEvidence::ExportOnlyNotComplete,
        warnings,
        manifest_authentication: WinGetReviewEvidence::NotVerified,
    })
}

// Independent offline review declaration, no files/digests actually inspected.
// Bind source fingerprint, exact package ID/version/channel/scope and fresh
// target key/review epoch; cannot infer availability from a WinGet export.
/// Separate caller-reviewed local package availability only; not verified
/// installer digest, rights, license, compatibility or actual availability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinGetLocalAvailabilityDeclaration {
    DeclaredUnavailable,
    DeclaredUnverified,
    ReviewedLocalAvailabilityDeclared,
}
/// Caller declaration; no file path, installer bytes, credential or action
/// token. The review helper binds these exact fields to the current candidate.
pub struct WinGetOfflineObservation {
    pub source_sha: String,
    pub package_id: String,
    pub version: String,
    pub channel: WinGetDeclaredChannel,
    pub scope: WinGetDeclaredScope,
    pub target_key: String,
    pub review_epoch: String,
    pub availability: WinGetLocalAvailabilityDeclaration,
}
impl fmt::Debug for WinGetOfflineObservation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WinGetOfflineObservation")
            .field("availability", &self.availability)
            .finish_non_exhaustive()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinGetOfflineNextReview {
    SourceOrVersionReviewFirst,
    ReviewUnicodeIdentityFirst,
    ReviewInstallArgumentsFirst,
    Unknown,
    StaleOrUnbound,
    BlockedOfflinePackageUnavailable,
    ReviewLocalPackage,
    UserReinstallAfterSeparateReviewNotPerformed,
}
/// Caller-declared review context, not physical device or host attestation.
#[derive(Clone, Copy)]
pub struct WinGetTargetReviewContext<'a> {
    pub target_key: &'a str,
    pub review_epoch: &'a str,
}

/// Bind a separate caller declaration to the exact source fingerprint, package,
/// version/channel/scope and current target key/review epoch. This is a manual
/// review status only: even declared local availability is not verified package
/// bytes, license entitlement, compatibility, source trust or an install action.
pub fn review_winget_offline_availability(
    row: &WinGetPackageReview,
    context: Option<WinGetTargetReviewContext<'_>>,
    observed: Option<&WinGetOfflineObservation>,
) -> WinGetOfflineNextReview {
    let version = match &row.version {
        WinGetDeclaredVersion::ExactDeclaredString(v) if !row.across_sources_ambiguity => v,
        _ => return WinGetOfflineNextReview::SourceOrVersionReviewFirst,
    };
    if row.unicode_identity_review_required {
        return WinGetOfflineNextReview::ReviewUnicodeIdentityFirst;
    }
    if row.initial_override_present || row.initial_custom_present {
        return WinGetOfflineNextReview::ReviewInstallArgumentsFirst;
    }
    let Some(observed) = observed else {
        return WinGetOfflineNextReview::Unknown;
    };
    let Some(WinGetTargetReviewContext {
        target_key,
        review_epoch: epoch,
    }) = context
    else {
        return WinGetOfflineNextReview::Unknown;
    };
    if !safe_token(target_key, 64)
        || !safe_token(epoch, 64)
        || observed.target_key != target_key
        || observed.review_epoch != epoch
        || observed.source_sha != row.source.binding_sha
        || observed.package_id != row.id
        || &observed.version != version
        || observed.channel != row.channel
        || observed.scope != row.scope
    {
        return WinGetOfflineNextReview::StaleOrUnbound;
    }
    match observed.availability {
        WinGetLocalAvailabilityDeclaration::DeclaredUnavailable => {
            WinGetOfflineNextReview::BlockedOfflinePackageUnavailable
        }
        WinGetLocalAvailabilityDeclaration::DeclaredUnverified => {
            WinGetOfflineNextReview::ReviewLocalPackage
        }
        WinGetLocalAvailabilityDeclaration::ReviewedLocalAvailabilityDeclared => {
            WinGetOfflineNextReview::UserReinstallAfterSeparateReviewNotPerformed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_review(input: &[u8]) -> Result<WinGetReviewPlan, WinGetReviewError> {
        review_winget_export_bytes(input, WinGetWarningDeclaration::NotProvided)
    }
    const SOURCE_A: &str = r#"{"Name":"synthetic","Identifier":"Synthetic.Source","Argument":"https://example.invalid/OWNED_SYNTHETIC_SOURCE_MARKER","Type":"Synthetic.Review"}"#;
    const SOURCE_B: &str = r#"{"Name":"synthetic-two","Identifier":"Synthetic.Other","Argument":"https://example.invalid/other","Type":"Synthetic.Review"}"#;
    fn group(details: &str, packages: &str) -> String {
        format!(r#"{{"SourceDetails":{details},"Packages":[{packages}]}}"#)
    }
    fn v2(groups: &[String]) -> String {
        format!(
            r#"{{"$schema":"{SCHEMA_V2}","WinGetVersion":"1.2.3-preview","CreationDate":"2026-01-01T12:00:00Z","Sources":[{}]}}"#,
            groups.join(",")
        )
    }
    fn v1(groups: &[String]) -> String {
        format!(
            r#"{{"$schema":"{SCHEMA_V1}","WinGetVersion":"1.2.3","Sources":[{}]}}"#,
            groups.join(",")
        )
    }
    fn pack(code: &str) -> String {
        v2(&[group(SOURCE_A, code)])
    }
    fn current() -> String {
        pack(
            r#"{"PackageIdentifier":"Example.App","Version":"1.2.3","Channel":"Stable","Scope":"machine"}"#,
        )
    }
    fn inspect_plan(input: &str) -> WinGetReviewPlan {
        let p = parse_review(input.as_bytes()).unwrap();
        assert_eq!(
            p.export_coverage,
            WinGetReviewEvidence::ExportOnlyNotComplete
        );
        assert_eq!(
            p.warning_declaration(),
            WinGetWarningDeclaration::NotProvided
        );
        assert_eq!(p.manifest_authentication, WinGetReviewEvidence::NotVerified);
        for row in &p.rows {
            assert_eq!(row.source_trust, WinGetReviewEvidence::NotVerified);
            assert_eq!(row.version_availability, WinGetReviewEvidence::NotAssessed);
            assert_eq!(row.target_installation, WinGetReviewEvidence::NotAssessed);
            assert_eq!(row.offline_package, WinGetReviewEvidence::NotAssessed);
            assert_eq!(row.installer_digest, WinGetReviewEvidence::NotVerified);
            assert_eq!(row.license_or_activation, WinGetReviewEvidence::NotVerified);
            assert_eq!(
                row.credential_store_access,
                WinGetReviewEvidence::NotPerformed
            );
            assert_eq!(row.actual_installation, WinGetReviewEvidence::NotPerformed);
            assert_eq!(row.binary_transfer, WinGetReviewEvidence::NotPerformed);
            assert_eq!(row.settings_transfer, WinGetReviewEvidence::NotPerformed);
            assert_eq!(row.command_generated, WinGetReviewEvidence::NotPerformed);
            assert!(!row.source.binding_sha.is_empty());
        }
        let debug = format!("{p:?}");
        assert!(!debug.contains("OWNED_SYNTHETIC_SOURCE_MARKER"));
        assert!(!debug.contains("SYNTHETIC_OVERRIDE_DO_NOT_REPLAY"));
        assert!(!debug.contains("SYNTHETIC_CUSTOM_DO_NOT_REPLAY"));
        p
    }
    fn error(input: &str, code: WinGetReviewError) {
        assert_eq!(parse_review(input.as_bytes()), Err(code));
    }
    fn target_context<'a>(
        target_key: &'a str,
        review_epoch: &'a str,
    ) -> WinGetTargetReviewContext<'a> {
        WinGetTargetReviewContext {
            target_key,
            review_epoch,
        }
    }
    fn observed(row: &WinGetPackageReview) -> WinGetOfflineObservation {
        WinGetOfflineObservation {
            source_sha: row.source.binding_sha.clone(),
            package_id: row.id.clone(),
            version: "1.2.3".into(),
            channel: row.channel.clone(),
            scope: row.scope,
            target_key: "receiver-a".into(),
            review_epoch: "review-001".into(),
            availability: WinGetLocalAvailabilityDeclaration::ReviewedLocalAvailabilityDeclared,
        }
    }

    #[test]
    fn v2_declared_package_receipt_not_installation() {
        let input = current();
        let p = inspect_plan(&input);
        let row = &p.rows[0];
        assert_eq!(p.schema, WinGetExportSchema::V2);
        assert_eq!(p.winget_version.as_deref(), Some("1.2.3-preview"));
        assert_eq!(p.source_count, 1);
        assert!(p.creation_date_declared);
        assert_eq!(row.id, "Example.App");
        assert_eq!(row.source.identifier, "Synthetic.Source");
        assert_eq!(
            row.version,
            WinGetDeclaredVersion::ExactDeclaredString("1.2.3".into())
        );
        assert_eq!(row.channel, WinGetDeclaredChannel::Named("Stable".into()));
        assert_eq!(row.scope, WinGetDeclaredScope::Machine);
        assert_eq!(
            row.next,
            WinGetNextReview::VerifySourceVersionAndLocalOfflinePackageBeforeUserReinstall
        );
    }

    #[test]
    fn v1_id_legacy_no_inferred_scope() {
        let input = v1(&[group(SOURCE_A, r#"{"Id":"Example.App","Version":"1.2.3"}"#)]);
        let p = inspect_plan(&input);
        assert_eq!(p.schema, WinGetExportSchema::V1);
        let row = &p.rows[0];
        assert_eq!(row.id, "Example.App");
        assert_eq!(row.scope, WinGetDeclaredScope::NotDeclared);
        assert_eq!(row.channel, WinGetDeclaredChannel::Missing);
    }

    #[test]
    fn v2_optional_client_version_missing() {
        let input = current().replace(r#""WinGetVersion":"1.2.3-preview","#, "");
        let p = inspect_plan(&input);
        assert_eq!(p.winget_version, None);
    }

    #[test]
    fn v1_required_client_version_missing() {
        let input = v1(&[group(SOURCE_A, r#"{"Id":"Example.App"}"#)])
            .replace(r#""WinGetVersion":"1.2.3","#, "");
        error(&input, WinGetReviewError::MissingField);
    }

    #[test]
    fn v1_preview_version_not_in_v1_schema() {
        let input =
            v1(&[group(SOURCE_A, r#"{"Id":"Example.App"}"#)]).replace("1.2.3", "1.2.3-preview");
        error(&input, WinGetReviewError::InvalidClientVersion);
    }

    #[test]
    fn invalid_client_version() {
        let input = current().replace("1.2.3-preview", "unknown");
        error(&input, WinGetReviewError::InvalidClientVersion);
    }

    #[test]
    fn unversioned_no_latest_fallback() {
        let input = pack(r#"{"PackageIdentifier":"Example.App"}"#);
        let p = inspect_plan(&input);
        assert_eq!(p.rows[0].version, WinGetDeclaredVersion::Missing);
        assert_eq!(p.rows[0].next, WinGetNextReview::PinVersionAndReviewSource);
    }

    #[test]
    fn empty_version_distinguished() {
        let input = pack(r#"{"PackageIdentifier":"Example.App","Version":""}"#);
        let p = inspect_plan(&input);
        assert_eq!(p.rows[0].version, WinGetDeclaredVersion::EmptyDeclared);
        assert_eq!(p.rows[0].next, WinGetNextReview::PinVersionAndReviewSource);
    }

    #[test]
    fn unknown_latest_and_star_never_pinned() {
        for value in ["Unknown", "latest", "ANY", "*"] {
            let input = pack(&format!(
                r#"{{"PackageIdentifier":"Example.App","Version":"{value}"}}"#
            ));
            let p = inspect_plan(&input);
            assert_eq!(
                p.rows[0].version,
                WinGetDeclaredVersion::UnknownOrUnpinnedDeclared(value.to_owned())
            );
            assert_eq!(p.rows[0].next, WinGetNextReview::PinVersionAndReviewSource);
        }
    }

    #[test]
    fn exact_declared_version_not_semver_or_availability_claim() {
        let input = pack(r#"{"PackageIdentifier":"Example.App","Version":"v2026-12 (preview)"}"#);
        let p = inspect_plan(&input);
        assert_eq!(
            p.rows[0].version,
            WinGetDeclaredVersion::ExactDeclaredString("v2026-12 (preview)".into())
        );
        assert_eq!(
            p.rows[0].version_availability,
            WinGetReviewEvidence::NotAssessed
        );
    }

    #[test]
    fn redact_source_argument_and_installer_switches() {
        let input = pack(
            r#"{"PackageIdentifier":"Example.App","Version":"1.2.3","InitialOverrideArguments":"SYNTHETIC_OVERRIDE_DO_NOT_REPLAY","InitialCustomSwitches":"SYNTHETIC_CUSTOM_DO_NOT_REPLAY"}"#,
        );
        let p = inspect_plan(&input);
        let row = &p.rows[0];
        assert!(row.initial_override_present && row.initial_custom_present);
        assert_eq!(row.next, WinGetNextReview::ReviewRedactedInstallArguments);
    }

    #[test]
    fn empty_switch_field_still_presence_not_replayed() {
        let input = pack(
            r#"{"PackageIdentifier":"Example.App","Version":"1.2.3","InitialOverrideArguments":""}"#,
        );
        let p = inspect_plan(&input);
        assert!(p.rows[0].initial_override_present);
        assert!(!p.rows[0].initial_custom_present);
        assert_eq!(
            p.rows[0].next,
            WinGetNextReview::ReviewRedactedInstallArguments
        );
    }

    #[test]
    fn v1_unknown_switch_field_held() {
        let input = v1(&[group(
            SOURCE_A,
            r#"{"Id":"Example.App","InitialCustomSwitches":"synthetic"}"#,
        )]);
        error(&input, WinGetReviewError::UnknownField);
    }

    #[test]
    fn missing_schema_no_guess() {
        let input = current().replace(&format!(r#""$schema":"{SCHEMA_V2}","#), "");
        error(&input, WinGetReviewError::MissingField);
    }

    #[test]
    fn unknown_schema_no_guess() {
        let input = current().replace(SCHEMA_V2, "https://example.invalid/unknown-schema");
        error(&input, WinGetReviewError::UnknownSchema);
    }

    #[test]
    fn v1_wrong_identifier_key() {
        let input = v1(&[group(SOURCE_A, r#"{"PackageIdentifier":"Example.App"}"#)]);
        error(&input, WinGetReviewError::UnknownField);
    }

    #[test]
    fn v2_wrong_identifier_key() {
        let input = pack(r#"{"Id":"Example.App"}"#);
        error(&input, WinGetReviewError::UnknownField);
    }

    #[test]
    fn duplicate_decoded_unicode_key() {
        let input =
            pack(r#"{"PackageIdentifier":"Example.App","\u0050ackageIdentifier":"Example.Other"}"#);
        error(&input, WinGetReviewError::DuplicateField);
    }

    #[test]
    fn duplicate_source_details_key() {
        let details = r#"{"Name":"s","Name":"dup","Identifier":"Synthetic.Source","Argument":"arg","Type":"Synthetic.Review"}"#;
        let input = v2(&[group(details, r#"{"PackageIdentifier":"Example.App"}"#)]);
        error(&input, WinGetReviewError::DuplicateField);
    }

    #[test]
    fn duplicate_version_field() {
        let input = pack(r#"{"PackageIdentifier":"Example.App","Version":"1","Version":"2"}"#);
        error(&input, WinGetReviewError::DuplicateField);
    }

    #[test]
    fn duplicate_source_identifier_casefold() {
        let a = group(SOURCE_A, r#"{"PackageIdentifier":"Example.One"}"#);
        let b = group(
            &SOURCE_A.replace("Synthetic.Source", "synthetic.source"),
            r#"{"PackageIdentifier":"Example.Two"}"#,
        );
        let input = v2(&[a, b]);
        error(&input, WinGetReviewError::DuplicateSource);
    }

    #[test]
    fn duplicate_package_id_same_source_casefold() {
        let input =
            pack(r#"{"PackageIdentifier":"Example.App"},{"PackageIdentifier":"example.app"}"#);
        error(&input, WinGetReviewError::DuplicatePackage);
    }

    #[test]
    fn same_id_across_distinct_sources_ambiguous_not_merged() {
        let a = group(
            SOURCE_A,
            r#"{"PackageIdentifier":"Example.App","Version":"1"}"#,
        );
        let b = group(
            SOURCE_B,
            r#"{"PackageIdentifier":"example.app","Version":"2"}"#,
        );
        let input = v2(&[a, b]);
        let p = inspect_plan(&input);
        assert_eq!((p.source_count, p.rows.len()), (2, 2));
        assert_ne!(p.rows[0].source.binding_sha, p.rows[1].source.binding_sha);
        for row in p.rows {
            assert!(row.across_sources_ambiguity);
            assert_eq!(row.next, WinGetNextReview::ResolveSameIdAcrossSources);
        }
    }

    #[test]
    fn missing_package_id() {
        let input = pack(r#"{"Version":"1.2.3"}"#);
        error(&input, WinGetReviewError::MissingField);
    }

    #[test]
    fn invalid_package_id_path_or_switch() {
        let input = pack(r#"{"PackageIdentifier":"--bad"}"#);
        error(&input, WinGetReviewError::InvalidPackageId);
    }

    #[test]
    fn source_detail_missing_argument() {
        let details = r#"{"Name":"s","Identifier":"Synthetic.Source","Type":"Synthetic.Review"}"#;
        let input = v2(&[group(details, r#"{"PackageIdentifier":"Example.App"}"#)]);
        error(&input, WinGetReviewError::MissingField);
    }

    #[test]
    fn source_detail_empty_identifier() {
        let details = SOURCE_A.replace("Synthetic.Source", "");
        let input = v2(&[group(&details, r#"{"PackageIdentifier":"Example.App"}"#)]);
        error(&input, WinGetReviewError::InvalidSourceDeclaration);
    }

    #[test]
    fn invalid_scope_not_defaulted() {
        let input = pack(r#"{"PackageIdentifier":"Example.App","Scope":"system"}"#);
        error(&input, WinGetReviewError::InvalidScope);
    }

    #[test]
    fn empty_channel_and_explicit_user_scope() {
        let input = pack(r#"{"PackageIdentifier":"Example.App","Channel":"","Scope":"user"}"#);
        let p = inspect_plan(&input);
        assert_eq!(p.rows[0].channel, WinGetDeclaredChannel::EmptyDeclared);
        assert_eq!(p.rows[0].scope, WinGetDeclaredScope::User);
    }

    #[test]
    fn version_whitespace_not_normalized() {
        let input = pack(r#"{"PackageIdentifier":"Example.App","Version":" 1.2.3"}"#);
        error(&input, WinGetReviewError::InvalidVersion);
    }

    #[test]
    fn channel_control_not_displayed() {
        let input = pack(r#"{"PackageIdentifier":"Example.App","Channel":"x\nz"}"#);
        error(&input, WinGetReviewError::InvalidChannel);
    }

    #[test]
    fn source_binding_exact_framing_not_trust() {
        let a = inspect_plan(&current());
        let changed = current().replace("OWNED_SYNTHETIC_SOURCE_MARKER", "OTHER");
        let b = inspect_plan(&changed);
        assert_ne!(a.rows[0].source.binding_sha, b.rows[0].source.binding_sha);
        assert_ne!(
            source_binding("ab", "c", "d", "e"),
            source_binding("a", "bc", "d", "e")
        );
        assert_eq!(a.rows[0].source_trust, WinGetReviewEvidence::NotVerified);
    }

    #[test]
    fn strict_json_escape_equivalence_and_unicode_valid() {
        let source_a = SOURCE_A.replace("OWNED_SYNTHETIC_SOURCE_MARKER", "owned-😀");
        let source_b = SOURCE_A.replace("OWNED_SYNTHETIC_SOURCE_MARKER", r#"owned-\uD83D\uDE00"#);
        let p = inspect_plan(&v2(&[group(
            &source_a,
            r#"{"PackageIdentifier":"Example.App"}"#,
        )]));
        let q = inspect_plan(&v2(&[group(
            &source_b,
            r#"{"PackageIdentifier":"\u0045xample.App"}"#,
        )]));
        assert_eq!(p.rows[0].source.binding_sha, q.rows[0].source.binding_sha);
        assert_eq!(p.rows[0].id, q.rows[0].id);
    }

    #[test]
    fn invalid_surrogate_and_invalid_escape_refused() {
        for value in [
            r#"\uD800"#,
            r#"\uDC00"#,
            r#"\uD800\u0041"#,
            r#"\q"#,
            r#"\u00xz"#,
        ] {
            let details = SOURCE_A.replace("OWNED_SYNTHETIC_SOURCE_MARKER", value);
            error(
                &v2(&[group(&details, r#"{"PackageIdentifier":"Example.App"}"#)]),
                WinGetReviewError::JsonSyntax,
            );
        }
    }

    #[test]
    fn invalid_utf8_and_bom_refused() {
        assert_eq!(parse_review(&[0xff]), Err(WinGetReviewError::InvalidUtf8));
        let mut bytes = vec![0xef, 0xbb, 0xbf];
        bytes.extend_from_slice(current().as_bytes());
        assert_eq!(parse_review(&bytes), Err(WinGetReviewError::JsonSyntax));
    }

    #[test]
    fn trailing_comma_comments_and_trailing_text_refused() {
        for input in [
            "{\"a\":\"b\",}",
            "[\"a\",]",
            "//comment\n{}",
            "{} {}",
            "\"unfinished",
        ] {
            error(input, WinGetReviewError::JsonSyntax);
        }
    }

    #[test]
    fn unsupported_scalar_values_and_nested_wrong_type() {
        for value in ["null", "false", "true", "42", "-1"] {
            let pkg = format!(r#"{{"PackageIdentifier":"Example.App","Version":{value}}}"#);
            error(&pack(&pkg), WinGetReviewError::UnsupportedJsonValue);
        }
        error(
            &pack(r#"{"PackageIdentifier":"Example.App","Version":[]}"#),
            WinGetReviewError::WrongType,
        );
        error(
            &pack(r#"{"PackageIdentifier":"Example.App","InitialCustomSwitches":{}}"#),
            WinGetReviewError::WrongType,
        );
    }

    #[test]
    fn strict_unknown_field_refused_all_levels() {
        let root = current().replace(r#""Sources"#, r#""Future":"x","Sources"#);
        error(&root, WinGetReviewError::UnknownField);
        let details = SOURCE_A.replace(r#""Name"#, r#""Unknown":"x","Name"#);
        error(
            &v2(&[group(&details, r#"{"PackageIdentifier":"Example.App"}"#)]),
            WinGetReviewError::UnknownField,
        );
        error(
            &pack(r#"{"PackageIdentifier":"Example.App","Future":"x"}"#),
            WinGetReviewError::UnknownField,
        );
    }

    #[test]
    fn empty_export_not_complete_inventory() {
        let input = v2(&[]);
        let p = inspect_plan(&input);
        assert_eq!((p.source_count, p.rows.len()), (0, 0));
        assert_eq!(
            p.export_coverage,
            WinGetReviewEvidence::ExportOnlyNotComplete
        );
        assert_eq!(
            p.warning_declaration(),
            WinGetWarningDeclaration::NotProvided
        );
    }

    #[test]
    fn empty_packages_group_refused() {
        let input = v2(&[group(SOURCE_A, "")]);
        error(&input, WinGetReviewError::EmptyPackageList);
    }

    #[test]
    fn creation_metadata_wrong_type() {
        let input = current().replace(
            r#""CreationDate":"2026-01-01T12:00:00Z""#,
            r#""CreationDate":[]"#,
        );
        error(&input, WinGetReviewError::WrongType);
    }

    #[test]
    fn creation_metadata_never_freshness_evidence() {
        let input = current().replace("2026-01-01T12:00:00Z", "2000-01-01T00:00:00Z");
        let p = inspect_plan(&input);
        assert!(p.creation_date_declared);
        assert_eq!(p.manifest_authentication, WinGetReviewEvidence::NotVerified);
    }

    #[test]
    fn input_string_and_nesting_bounds() {
        assert_eq!(
            parse_review(&vec![b'x'; MAX_WINGET_EXPORT_REVIEW_BYTES + 1]),
            Err(WinGetReviewError::InputTooLarge)
        );
        let wide = format!("\"{}\"", "x".repeat(MAX_STRING + 1));
        error(&wide, WinGetReviewError::StringLimit);
        let deep = "[".repeat(MAX_DEPTH + 2) + &"]".repeat(MAX_DEPTH + 2);
        error(&deep, WinGetReviewError::DepthLimit);
    }

    #[test]
    fn node_and_object_bounds() {
        let nodes = format!(
            "[{}]",
            (0..MAX_NODES).map(|_| "\"\"").collect::<Vec<_>>().join(",")
        );
        error(&nodes, WinGetReviewError::NodeLimit);
        let fields = (0..=MAX_OBJECT)
            .map(|i| format!("\"k{i}\":\"v\""))
            .collect::<Vec<_>>()
            .join(",");
        error(&format!("{{{fields}}}"), WinGetReviewError::ObjectLimit);
    }

    #[test]
    fn source_count_bound() {
        let groups = (0..=MAX_SOURCES)
            .map(|i| {
                group(
                    &SOURCE_A.replace("Synthetic.Source", &format!("Synthetic.S{i}")),
                    r#"{"PackageIdentifier":"Example.App"}"#,
                )
            })
            .collect::<Vec<_>>();
        let input = v2(&groups);
        error(&input, WinGetReviewError::TooManySources);
    }

    #[test]
    fn package_count_bound() {
        let entries = (0..=MAX_PACKAGES)
            .map(|i| format!(r#"{{"PackageIdentifier":"Example.App{i}"}}"#))
            .collect::<Vec<_>>()
            .join(",");
        let input = pack(&entries);
        error(&input, WinGetReviewError::TooManyPackages);
    }

    #[test]
    fn offline_evidence_absent_not_inferred_from_export() {
        let p = inspect_plan(&current());
        assert_eq!(
            review_winget_offline_availability(
                &p.rows[0],
                Some(target_context("receiver-a", "review-001")),
                None
            ),
            WinGetOfflineNextReview::Unknown
        );
    }

    #[test]
    fn offline_unavailable_bound_blocks() {
        let p = inspect_plan(&current());
        let row = &p.rows[0];
        let mut o = observed(row);
        o.availability = WinGetLocalAvailabilityDeclaration::DeclaredUnavailable;
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-001")),
                Some(&o)
            ),
            WinGetOfflineNextReview::BlockedOfflinePackageUnavailable
        );
    }

    #[test]
    fn offline_unverified_local_requires_review() {
        let p = inspect_plan(&current());
        let row = &p.rows[0];
        let mut o = observed(row);
        o.availability = WinGetLocalAvailabilityDeclaration::DeclaredUnverified;
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-001")),
                Some(&o)
            ),
            WinGetOfflineNextReview::ReviewLocalPackage
        );
    }

    #[test]
    fn offline_reviewed_availability_only_manual_reinstall() {
        let p = inspect_plan(&current());
        let row = &p.rows[0];
        let o = observed(row);
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-001")),
                Some(&o)
            ),
            WinGetOfflineNextReview::UserReinstallAfterSeparateReviewNotPerformed
        );
        assert_eq!(row.actual_installation, WinGetReviewEvidence::NotPerformed);
        assert_eq!(row.license_or_activation, WinGetReviewEvidence::NotVerified);
    }

    #[test]
    fn offline_stale_context_wrong_source_version_id_rejected() {
        let p = inspect_plan(&current());
        let row = &p.rows[0];
        let mut o = observed(row);
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-old")),
                Some(&o)
            ),
            WinGetOfflineNextReview::StaleOrUnbound
        );
        assert_eq!(
            review_winget_offline_availability(row, None, Some(&o)),
            WinGetOfflineNextReview::Unknown
        );
        o.source_sha = "0".repeat(64);
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-001")),
                Some(&o)
            ),
            WinGetOfflineNextReview::StaleOrUnbound
        );
        o = observed(row);
        o.version = "2".into();
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-001")),
                Some(&o)
            ),
            WinGetOfflineNextReview::StaleOrUnbound
        );
        o = observed(row);
        o.package_id = "example.app".into();
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-001")),
                Some(&o)
            ),
            WinGetOfflineNextReview::StaleOrUnbound
        );

        o = observed(row);
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-b", "review-001")),
                Some(&o)
            ),
            WinGetOfflineNextReview::StaleOrUnbound
        );
        o.channel = WinGetDeclaredChannel::Named("Other".into());
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-001")),
                Some(&o)
            ),
            WinGetOfflineNextReview::StaleOrUnbound
        );
        o = observed(row);
        o.scope = WinGetDeclaredScope::User;
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-001")),
                Some(&o)
            ),
            WinGetOfflineNextReview::StaleOrUnbound
        );
    }

    #[test]
    fn offline_unpinned_or_cross_source_no_reinstall() {
        let p = inspect_plan(&pack(r#"{"PackageIdentifier":"Example.App"}"#));
        let row = &p.rows[0];
        let o = observed(row);
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-001")),
                Some(&o)
            ),
            WinGetOfflineNextReview::SourceOrVersionReviewFirst
        );
        let groups = [
            group(
                SOURCE_A,
                r#"{"PackageIdentifier":"Example.App","Version":"1.2.3"}"#,
            ),
            group(
                SOURCE_B,
                r#"{"PackageIdentifier":"Example.App","Version":"1.2.3"}"#,
            ),
        ];
        let p = inspect_plan(&v2(&groups));
        for row in &p.rows {
            assert_eq!(
                review_winget_offline_availability(
                    row,
                    Some(target_context("receiver-a", "review-001")),
                    Some(&observed(row))
                ),
                WinGetOfflineNextReview::SourceOrVersionReviewFirst
            );
        }
    }

    #[test]
    fn offline_switches_need_separate_review_no_replay() {
        let p = inspect_plan(&pack(
            r#"{"PackageIdentifier":"Example.App","Version":"1.2.3","InitialOverrideArguments":"SYNTHETIC_OVERRIDE_DO_NOT_REPLAY"}"#,
        ));
        let row = &p.rows[0];
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-001")),
                Some(&observed(row))
            ),
            WinGetOfflineNextReview::ReviewInstallArgumentsFirst
        );
    }

    #[test]
    fn malformed_creation_calendar_and_zone_rejected() {
        for date in [
            "not-a-date",
            "2026-02-30T12:00:00Z",
            "2026-01-01T25:00:00Z",
            "2026-01-01T12:00:00+24:00",
            "2026-01-01T12:00:00.Z",
            "2026-01-01T12:00:00",
        ] {
            let input = current().replace("2026-01-01T12:00:00Z", date);
            error(&input, WinGetReviewError::InvalidCreationMetadata);
        }
        assert!(valid_creation_date("2024-02-29T22:24:39.287-00:00"));
    }
    #[test]
    fn missing_sources_not_treated_as_complete_empty_inventory() {
        let input = format!(r#"{{"$schema":"{SCHEMA_V2}","WinGetVersion":"1.2.3"}}"#);
        error(&input, WinGetReviewError::MissingField);
    }

    #[test]
    fn authentic_punctuation_package_identifier_preserved() {
        let input = pack(r#"{"PackageIdentifier":"Synthetic.Editor++","Version":"1.0+rev"}"#);
        let p = inspect_plan(&input);
        assert_eq!(p.rows()[0].package_identifier(), "Synthetic.Editor++");
        assert_eq!(
            p.rows()[0].declared_version(),
            &WinGetDeclaredVersion::ExactDeclaredString("1.0+rev".into())
        );
        assert_eq!(
            p.rows()[0].next_review(),
            WinGetNextReview::VerifySourceVersionAndLocalOfflinePackageBeforeUserReinstall
        );
    }

    #[test]
    fn valid_unicode_package_name_version_channel_exact_review_only() {
        let detail = SOURCE_A.replace(r#""Name":"synthetic""#, r#""Name":"مصدر تجريبي""#);
        let input = v2(&[group(
            &detail,
            r#"{"PackageIdentifier":"مثال.تطبيق","Version":"إصدار ١٫٢","Channel":"تجريبي","Scope":"user"}"#,
        )]);
        let p = inspect_plan(&input);
        let row = &p.rows()[0];
        assert_eq!(row.package_identifier(), "مثال.تطبيق");
        assert_eq!(row.source().name(), "مصدر تجريبي");
        assert_eq!(
            row.declared_version(),
            &WinGetDeclaredVersion::ExactDeclaredString("إصدار ١٫٢".into())
        );
        assert_eq!(
            row.declared_channel(),
            &WinGetDeclaredChannel::Named("تجريبي".into())
        );
        assert_eq!(row.declared_scope(), WinGetDeclaredScope::User);
        assert!(row.unicode_identity_review_required());
        assert_eq!(
            row.next_review(),
            WinGetNextReview::ReviewUnicodeIdentityBeforeReinstall
        );
        let mut o = observed(row);
        o.version = "إصدار ١٫٢".into();
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-001")),
                Some(&o)
            ),
            WinGetOfflineNextReview::ReviewUnicodeIdentityFirst
        );
    }

    #[test]
    fn unicode_case_variant_package_rejected_without_normalization() {
        let input =
            pack(r#"{"PackageIdentifier":"Éxample.应用"},{"PackageIdentifier":"éxample.应用"}"#);
        error(&input, WinGetReviewError::DuplicatePackage);
    }

    #[test]
    fn unicode_canonical_equivalence_not_assumed_or_promoted() {
        let input = pack(
            r#"{"PackageIdentifier":"Café.App","Version":"1"},{"PackageIdentifier":"Cafe\u0301.App","Version":"1"}"#,
        );
        let p = inspect_plan(&input);
        assert_eq!(p.rows().len(), 2);
        assert_ne!(
            p.rows()[0].package_identifier(),
            p.rows()[1].package_identifier()
        );
        for row in p.rows() {
            assert!(row.unicode_identity_review_required());
            assert_eq!(
                row.next_review(),
                WinGetNextReview::ReviewUnicodeIdentityBeforeReinstall
            );
        }
    }

    #[test]
    fn hidden_directional_metadata_refused_without_sanitizing() {
        let p = pack(r#"{"PackageIdentifier":"Example.\u202eApp"}"#);
        error(&p, WinGetReviewError::InvalidPackageId);
        let p = pack(r#"{"PackageIdentifier":"Example.App","Version":"1\u200b.2"}"#);
        error(&p, WinGetReviewError::InvalidVersion);
        let detail = SOURCE_A.replace(r#""Name":"synthetic""#, r#""Name":"مصدر\u2067مخفي""#);
        let p = v2(&[group(&detail, r#"{"PackageIdentifier":"Example.App"}"#)]);
        error(&p, WinGetReviewError::InvalidSourceDeclaration);
    }

    #[test]
    fn empty_source_argument_is_declared_not_a_trusted_source() {
        let detail = SOURCE_A.replace("https://example.invalid/OWNED_SYNTHETIC_SOURCE_MARKER", "");
        let p = inspect_plan(&v2(&[group(
            &detail,
            r#"{"PackageIdentifier":"Example.App","Version":"1"}"#,
        )]));
        assert!(!p.rows()[0].source().argument_nonempty());
        assert_eq!(
            p.rows()[0].source_trust(),
            WinGetReviewEvidence::NotVerified
        );
        let q = inspect_plan(&current());
        assert!(q.rows()[0].source().argument_nonempty());
        assert_ne!(
            p.rows()[0].source().binding_sha256(),
            q.rows()[0].source().binding_sha256()
        );
    }

    #[test]
    fn unicode_source_identity_preserved_and_offline_review_held() {
        let detail = SOURCE_A.replace("Synthetic.Source", "مصدر.تجريبي");
        let p = inspect_plan(&v2(&[group(
            &detail,
            r#"{"PackageIdentifier":"Example.App","Version":"1.2.3"}"#,
        )]));
        let row = &p.rows()[0];
        assert_eq!(row.source().identifier(), "مصدر.تجريبي");
        assert!(row.unicode_identity_review_required());
        assert_eq!(
            review_winget_offline_availability(
                row,
                Some(target_context("receiver-a", "review-001")),
                Some(&observed(row))
            ),
            WinGetOfflineNextReview::ReviewUnicodeIdentityFirst
        );
    }

    #[test]
    fn source_argument_opaque_unicode_and_escape_never_debugged() {
        let detail = SOURCE_A.replace(
            "OWNED_SYNTHETIC_SOURCE_MARKER",
            r#"SYNTHETIC-ARG-\u0633\nhidden"#,
        );
        let p = inspect_plan(&v2(&[group(
            &detail,
            r#"{"PackageIdentifier":"Example.App"}"#,
        )]));
        for rendered in [
            format!("{p:?}"),
            format!("{:?}", p.rows()[0]),
            format!("{:?}", p.rows()[0].source()),
        ] {
            assert!(!rendered.contains("SYNTHETIC-ARG"));
            assert!(!rendered.contains("hidden"));
        }
    }

    #[test]
    fn warning_declarations_unknown_zero_and_nonzero_never_complete() {
        let input = current();
        let zero = WinGetWarningDeclaration::CallerDeclared {
            warning_count: Some(0),
            unmatched_application_count: Some(0),
        };
        let several = WinGetWarningDeclaration::CallerDeclared {
            warning_count: Some(3),
            unmatched_application_count: Some(2),
        };
        let unknown = WinGetWarningDeclaration::CallerDeclared {
            warning_count: None,
            unmatched_application_count: None,
        };
        for declaration in [
            WinGetWarningDeclaration::NotProvided,
            zero,
            several,
            unknown,
        ] {
            let p = review_winget_export_bytes(input.as_bytes(), declaration).unwrap();
            assert_eq!(p.warning_declaration(), declaration);
            assert_eq!(
                p.export_coverage(),
                WinGetReviewEvidence::ExportOnlyNotComplete
            );
            assert_eq!(
                p.manifest_authentication(),
                WinGetReviewEvidence::NotVerified
            );
        }
    }

    #[test]
    fn public_review_reexport_preserves_input_and_redacts_debug() {
        use crate::{
            review_winget_export_bytes as public_review, WinGetReviewPlan as PublicPlan,
            WinGetWarningDeclaration as PublicWarnings, MAX_WINGET_EXPORT_REVIEW_BYTES,
        };
        let input=pack(r#"{"PackageIdentifier":"PrivateSyntheticApp","Version":"PrivateVersion","Channel":"PrivateChannel","InitialOverrideArguments":"SYNTHETIC_OVERRIDE_DO_NOT_REPLAY"}"#).into_bytes();
        let before = input.clone();
        let p: PublicPlan = public_review(&input, PublicWarnings::NotProvided).unwrap();
        assert_eq!(input, before);
        assert_eq!(MAX_WINGET_EXPORT_REVIEW_BYTES, 256 * 1024);
        let row = &p.rows()[0];
        assert_eq!(row.package_identifier(), "PrivateSyntheticApp");
        assert_eq!(
            row.declared_version(),
            &WinGetDeclaredVersion::ExactDeclaredString("PrivateVersion".into())
        );
        assert_eq!(
            row.declared_channel(),
            &WinGetDeclaredChannel::Named("PrivateChannel".into())
        );
        assert!(row.initial_override_arguments_present());
        for debug in [
            format!("{p:?}"),
            format!("{row:?}"),
            format!("{:?}", row.declared_version()),
            format!("{:?}", row.declared_channel()),
        ] {
            for private in [
                "PrivateSyntheticApp",
                "PrivateVersion",
                "PrivateChannel",
                "SYNTHETIC_OVERRIDE_DO_NOT_REPLAY",
                "OWNED_SYNTHETIC_SOURCE_MARKER",
            ] {
                assert!(!debug.contains(private));
            }
        }
        assert_eq!(row.command_generated(), WinGetReviewEvidence::NotPerformed);
    }

    #[test]
    fn rfc3339_lowercase_t_z_allowed_but_no_freshness_claim() {
        let input = current().replace("2026-01-01T12:00:00Z", "2026-01-01t12:00:00z");
        let p = inspect_plan(&input);
        assert!(p.creation_date_declared());
        assert_eq!(
            p.manifest_authentication(),
            WinGetReviewEvidence::NotVerified
        );
    }
}
