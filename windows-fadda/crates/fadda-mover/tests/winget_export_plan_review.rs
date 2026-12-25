//! Test-only strict, bounded review subset of Microsoft's WinGet package-list
//! v1/v2 export schema. It never invokes WinGet, looks up a source, generates
//! commands, obtains packages, writes files, imports or installs anything.
//! Only owned synthetic JSON text is used. No general JSON parser API.
//! Microsoft winget-cli pinned 3cd30920bb9b603bf350f92ec8578a9be9d68543,
//! packages.schema.1.0.json 45046371b56d63f83407a034e16b0fd36cbbd9dc,
//! packages.schema.2.0.json babc41d27e3f360c2930dddde2b213ac92ce14e8.
//! Additional properties allowed by WinGet are intentionally refused here
//! until reviewed; this is not the WinGet importer or complete schema validator.
use fadda_core::crypto::sha256_hex;
use std::collections::{BTreeMap, BTreeSet};

const SCHEMA_V1: &str = "https://aka.ms/winget-packages.schema.1.0.json";
const SCHEMA_V2: &str = "https://aka.ms/winget-packages.schema.2.0.json";
const MAX_INPUT: usize = 256 * 1024;
const MAX_DEPTH: usize = 10;
const MAX_NODES: usize = 8192;
const MAX_STRING: usize = 4096;
const MAX_OBJECT: usize = 32;
const MAX_SOURCES: usize = 32;
const MAX_PACKAGES: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReviewError {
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
    fn consume(&mut self, b: u8) -> Result<(), ReviewError> {
        if self.peek() == Some(b) {
            self.offset += 1;
            Ok(())
        } else {
            Err(ReviewError::JsonSyntax)
        }
    }
    fn unicode_unit(&mut self) -> Result<u16, ReviewError> {
        let mut value = 0u16;
        for _ in 0..4 {
            let byte = self.peek().ok_or(ReviewError::JsonSyntax)?;
            let nibble = match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                b'A'..=b'F' => byte - b'A' + 10,
                _ => return Err(ReviewError::JsonSyntax),
            };
            self.offset += 1;
            value = (value << 4) | u16::from(nibble);
        }
        Ok(value)
    }
    fn escaped_unicode(&mut self) -> Result<char, ReviewError> {
        let high = self.unicode_unit()?;
        let scalar = if (0xd800..=0xdbff).contains(&high) {
            self.consume(b'\\')?;
            self.consume(b'u')?;
            let low = self.unicode_unit()?;
            if !(0xdc00..=0xdfff).contains(&low) {
                return Err(ReviewError::JsonSyntax);
            }
            0x10000 + ((u32::from(high) - 0xd800) << 10) + (u32::from(low) - 0xdc00)
        } else if (0xdc00..=0xdfff).contains(&high) {
            return Err(ReviewError::JsonSyntax);
        } else {
            u32::from(high)
        };
        char::from_u32(scalar).ok_or(ReviewError::JsonSyntax)
    }
    fn string(&mut self) -> Result<String, ReviewError> {
        self.consume(b'"')?;
        let mut output = String::new();
        loop {
            match self.peek().ok_or(ReviewError::JsonSyntax)? {
                b'"' => {
                    self.offset += 1;
                    return Ok(output);
                }
                b'\\' => {
                    self.offset += 1;
                    let escaped = self.peek().ok_or(ReviewError::JsonSyntax)?;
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
                        _ => return Err(ReviewError::JsonSyntax),
                    });
                }
                0..=0x1f => return Err(ReviewError::JsonSyntax),
                _ => {
                    // Input was validated UTF-8 before parsing; cursor moves
                    // by complete scalars for raw string content.
                    let ch = self
                        .text
                        .get(self.offset..)
                        .and_then(|s| s.chars().next())
                        .ok_or(ReviewError::JsonSyntax)?;
                    self.offset += ch.len_utf8();
                    output.push(ch);
                }
            }
            if output.len() > MAX_STRING {
                return Err(ReviewError::StringLimit);
            }
        }
    }
    fn value(&mut self, depth: usize) -> Result<Node, ReviewError> {
        if depth > MAX_DEPTH {
            return Err(ReviewError::DepthLimit);
        }
        if self.nodes >= MAX_NODES {
            return Err(ReviewError::NodeLimit);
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
                        return Err(ReviewError::DuplicateField);
                    }
                    if map.len() >= MAX_OBJECT {
                        return Err(ReviewError::ObjectLimit);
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
                        _ => return Err(ReviewError::JsonSyntax),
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
                        _ => return Err(ReviewError::JsonSyntax),
                    }
                }
                Ok(Node::Array(array))
            }
            Some(b'"') => Ok(Node::Text(self.string()?)),
            Some(b'n' | b't' | b'f' | b'-' | b'0'..=b'9') => Err(ReviewError::UnsupportedJsonValue),
            _ => Err(ReviewError::JsonSyntax),
        }
    }
}
fn parse_text(input: &[u8]) -> Result<Node, ReviewError> {
    if input.len() > MAX_INPUT {
        return Err(ReviewError::InputTooLarge);
    }
    let text = std::str::from_utf8(input).map_err(|_| ReviewError::InvalidUtf8)?;
    let mut parser = Parser {
        text,
        offset: 0,
        nodes: 0,
    };
    let root = parser.value(0)?;
    parser.space();
    if parser.offset != text.len() {
        return Err(ReviewError::JsonSyntax);
    }
    Ok(root)
}
type Object = BTreeMap<String, Node>;
fn object(node: &Node) -> Result<&Object, ReviewError> {
    match node {
        Node::Object(map) => Ok(map),
        _ => Err(ReviewError::WrongType),
    }
}
fn array(node: &Node) -> Result<&[Node], ReviewError> {
    match node {
        Node::Array(values) => Ok(values),
        _ => Err(ReviewError::WrongType),
    }
}
fn text(node: &Node) -> Result<&str, ReviewError> {
    match node {
        Node::Text(value) => Ok(value),
        _ => Err(ReviewError::WrongType),
    }
}
fn required<'a>(o: &'a Object, key: &str) -> Result<&'a Node, ReviewError> {
    o.get(key).ok_or(ReviewError::MissingField)
}
fn optional_text<'a>(o: &'a Object, key: &str) -> Result<Option<&'a str>, ReviewError> {
    o.get(key).map(text).transpose()
}
fn allowed(o: &Object, keys: &[&str]) -> Result<(), ReviewError> {
    if o.keys().any(|k| !keys.contains(&k.as_str())) {
        Err(ReviewError::UnknownField)
    } else {
        Ok(())
    }
}
fn safe_visible(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value.len() <= max
        && value.trim() == value
        && value.bytes().all(|b| (b' '..=b'~').contains(&b))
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Schema {
    V1,
    V2,
}
#[derive(Debug, Clone, PartialEq, Eq)]
enum DeclaredVersion {
    Missing,
    EmptyDeclared,
    UnknownOrUnpinnedDeclared,
    ExactDeclaredString(String),
}
#[derive(Debug, Clone, PartialEq, Eq)]
enum DeclaredChannel {
    Missing,
    EmptyDeclared,
    Named(String),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeclaredScope {
    NotDeclared,
    User,
    Machine,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Evidence {
    NotVerified,
    NotAssessed,
    NotPerformed,
    ExportOnlyNotComplete,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NextReview {
    ResolveSameIdAcrossSources,
    ReviewRedactedInstallArguments,
    PinVersionAndReviewSource,
    VerifySourceVersionAndLocalOfflinePackageBeforeUserReinstall,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct SourceDeclaration {
    name: String,
    identifier: String,
    source_type: String,
    // Exact decoded argument/name/identifier/type length-framed digest;
    // no raw endpoint/argument or trust assertion.
    binding_sha: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct PackageRow {
    source: SourceDeclaration,
    id: String,
    version: DeclaredVersion,
    channel: DeclaredChannel,
    scope: DeclaredScope,
    initial_override_present: bool,
    initial_custom_present: bool,
    across_sources_ambiguity: bool,
    next: NextReview,
    source_trust: Evidence,
    version_availability: Evidence,
    target_installation: Evidence,
    offline_package: Evidence,
    installer_digest: Evidence,
    license_or_activation: Evidence,
    credential_store_access: Evidence,
    actual_installation: Evidence,
    binary_transfer: Evidence,
    settings_transfer: Evidence,
    command_generated: Evidence,
}
#[derive(Debug, PartialEq, Eq)]
struct ReviewPlan {
    schema: Schema,
    winget_version: Option<String>,
    creation_date_declared: bool,
    source_count: usize,
    rows: Vec<PackageRow>,
    export_coverage: Evidence,
    unmatched_warning_count: Option<u64>,
    manifest_authentication: Evidence,
}

fn valid_client_version(value: &str, schema: Schema) -> bool {
    if value.len() > 64 {
        return false;
    }
    let value = if schema == Schema::V2 {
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
        || bytes[10] != b'T'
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
        Some(b'Z') => offset + 1 == bytes.len(),
        Some(b'+' | b'-') if bytes.len() == offset + 6 && bytes[offset + 3] == b':' => {
            number(&bytes[offset + 1..offset + 3]).is_some_and(|h| h <= 23)
                && number(&bytes[offset + 4..offset + 6]).is_some_and(|m| m <= 59)
        }
        _ => false,
    }
}
fn declared_version(value: Option<&str>) -> Result<DeclaredVersion, ReviewError> {
    Ok(match value {
        None => DeclaredVersion::Missing,
        Some("") => DeclaredVersion::EmptyDeclared,
        Some(v) if !safe_visible(v, 128) => return Err(ReviewError::InvalidVersion),
        Some(v)
            if ["unknown", "latest", "any", "*"]
                .iter()
                .any(|k| v.eq_ignore_ascii_case(k)) =>
        {
            DeclaredVersion::UnknownOrUnpinnedDeclared
        }
        Some(v) => DeclaredVersion::ExactDeclaredString(v.to_owned()),
    })
}
fn declared_channel(value: Option<&str>) -> Result<DeclaredChannel, ReviewError> {
    Ok(match value {
        None => DeclaredChannel::Missing,
        Some("") => DeclaredChannel::EmptyDeclared,
        Some(v) if !safe_visible(v, 64) => return Err(ReviewError::InvalidChannel),
        Some(v) => DeclaredChannel::Named(v.to_owned()),
    })
}
fn declared_scope(value: Option<&str>) -> Result<DeclaredScope, ReviewError> {
    Ok(match value {
        None => DeclaredScope::NotDeclared,
        Some("user") => DeclaredScope::User,
        Some("machine") => DeclaredScope::Machine,
        _ => return Err(ReviewError::InvalidScope),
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
fn parse_source(o: &Object) -> Result<SourceDeclaration, ReviewError> {
    allowed(o, &["Name", "Identifier", "Argument", "Type"])?;
    let name = text(required(o, "Name")?)?;
    let identifier = text(required(o, "Identifier")?)?;
    let argument = text(required(o, "Argument")?)?;
    let source_type = text(required(o, "Type")?)?;
    if !safe_visible(name, 128)
        || !safe_token(identifier, 256)
        || !safe_token(source_type, 128)
        || argument.is_empty()
        || argument.chars().any(char::is_control)
    {
        return Err(ReviewError::InvalidSourceDeclaration);
    }
    // Argument may identify custom sources or contain private material. Only
    // exact binding digest enters receipt; no URL resolution or source contact.
    Ok(SourceDeclaration {
        name: name.to_owned(),
        identifier: identifier.to_owned(),
        source_type: source_type.to_owned(),
        binding_sha: source_binding(name, identifier, source_type, argument),
    })
}
fn next_review(row: &PackageRow) -> NextReview {
    if row.across_sources_ambiguity {
        NextReview::ResolveSameIdAcrossSources
    } else if row.initial_override_present || row.initial_custom_present {
        NextReview::ReviewRedactedInstallArguments
    } else if !matches!(row.version, DeclaredVersion::ExactDeclaredString(_)) {
        NextReview::PinVersionAndReviewSource
    } else {
        NextReview::VerifySourceVersionAndLocalOfflinePackageBeforeUserReinstall
    }
}
fn parse_review(input: &[u8]) -> Result<ReviewPlan, ReviewError> {
    let root = parse_text(input)?;
    let o = object(&root)?;
    // Deliberately stricter than Winget's additionalProperties:true.
    // Unknown future metadata must be reviewed, not silently ignored.
    allowed(o, &["$schema", "WinGetVersion", "CreationDate", "Sources"])?;
    let schema = match text(required(o, "$schema")?)? {
        SCHEMA_V1 => Schema::V1,
        SCHEMA_V2 => Schema::V2,
        _ => return Err(ReviewError::UnknownSchema),
    };
    let version = optional_text(o, "WinGetVersion")?;
    if schema == Schema::V1 && version.is_none() {
        return Err(ReviewError::MissingField);
    }
    if version.is_some_and(|v| !valid_client_version(v, schema)) {
        return Err(ReviewError::InvalidClientVersion);
    }
    let created = optional_text(o, "CreationDate")?;
    // Strict emitted timestamp shape, but not proof of freshness or source
    // trust; never used as an observation epoch.
    if created.is_some_and(|v| !valid_creation_date(v)) {
        return Err(ReviewError::InvalidCreationMetadata);
    }
    let sources = array(required(o, "Sources")?)?;
    if sources.len() > MAX_SOURCES {
        return Err(ReviewError::TooManySources);
    }
    let mut source_ids = BTreeSet::new();
    let mut rows = Vec::new();
    let mut package_counts = BTreeMap::<String, usize>::new();
    for source_node in sources {
        let group = object(source_node)?;
        allowed(group, &["SourceDetails", "Packages"])?;
        let source = parse_source(object(required(group, "SourceDetails")?)?)?;
        if !source_ids.insert(source.identifier.to_ascii_lowercase()) {
            return Err(ReviewError::DuplicateSource);
        }
        let packs = array(required(group, "Packages")?)?;
        if packs.is_empty() {
            return Err(ReviewError::EmptyPackageList);
        }
        if packs.len() > MAX_PACKAGES - rows.len() {
            return Err(ReviewError::TooManyPackages);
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
                Schema::V1 => {
                    allowed(p, &keys_v1)?;
                    "Id"
                }
                Schema::V2 => {
                    allowed(p, &keys_v2)?;
                    "PackageIdentifier"
                }
            };
            let id = text(required(p, id_key)?)?;
            if !safe_token(id, 128) {
                return Err(ReviewError::InvalidPackageId);
            }
            let normalized = id.to_ascii_lowercase();
            if !per_source.insert(normalized.clone()) {
                return Err(ReviewError::DuplicatePackage);
            }
            *package_counts.entry(normalized).or_default() += 1;
            // Even presence of a string triggers manual review; exact
            // contents are deliberately omitted and never replayed.
            let override_present = optional_text(p, "InitialOverrideArguments")?.is_some();
            let custom_present = optional_text(p, "InitialCustomSwitches")?.is_some();
            let row = PackageRow {
                source: source.clone(),
                id: id.to_owned(),
                version: declared_version(optional_text(p, "Version")?)?,
                channel: declared_channel(optional_text(p, "Channel")?)?,
                scope: declared_scope(optional_text(p, "Scope")?)?,
                initial_override_present: override_present,
                initial_custom_present: custom_present,
                across_sources_ambiguity: false,
                next: NextReview::PinVersionAndReviewSource,
                source_trust: Evidence::NotVerified,
                version_availability: Evidence::NotAssessed,
                target_installation: Evidence::NotAssessed,
                offline_package: Evidence::NotAssessed,
                installer_digest: Evidence::NotVerified,
                license_or_activation: Evidence::NotVerified,
                credential_store_access: Evidence::NotPerformed,
                actual_installation: Evidence::NotPerformed,
                binary_transfer: Evidence::NotPerformed,
                settings_transfer: Evidence::NotPerformed,
                command_generated: Evidence::NotPerformed,
            };
            rows.push(row);
        }
    }
    for row in &mut rows {
        row.across_sources_ambiguity = package_counts[&row.id.to_ascii_lowercase()] > 1;
        row.next = next_review(row);
    }
    // Export data can be incomplete and manually edited. Unknown warning
    // count is not zero; empty rows are not proof no installed apps.
    Ok(ReviewPlan {
        schema,
        winget_version: version.map(str::to_owned),
        creation_date_declared: created.is_some(),
        source_count: sources.len(),
        rows,
        export_coverage: Evidence::ExportOnlyNotComplete,
        unmatched_warning_count: None,
        manifest_authentication: Evidence::NotVerified,
    })
}

// Independent offline review declaration, no files/digests actually inspected.
// Bind source fingerprint, exact package ID/version/channel/scope and fresh
// target key/review epoch; cannot infer availability from a WinGet export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalAvailability {
    DeclaredUnavailable,
    DeclaredUnverified,
    ReviewedLocalAvailabilityDeclared,
}
struct OfflineObservation {
    source_sha: String,
    package_id: String,
    version: String,
    channel: DeclaredChannel,
    scope: DeclaredScope,
    target_key: String,
    review_epoch: String,
    availability: LocalAvailability,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OfflineNext {
    SourceOrVersionReviewFirst,
    ReviewInstallArgumentsFirst,
    Unknown,
    StaleOrUnbound,
    BlockedOfflinePackageUnavailable,
    ReviewLocalPackage,
    UserReinstallAfterSeparateReviewNotPerformed,
}
fn offline_next(
    row: &PackageRow,
    context: Option<(&str, &str)>,
    observed: Option<&OfflineObservation>,
) -> OfflineNext {
    let version = match &row.version {
        DeclaredVersion::ExactDeclaredString(v) if !row.across_sources_ambiguity => v,
        _ => return OfflineNext::SourceOrVersionReviewFirst,
    };
    if row.initial_override_present || row.initial_custom_present {
        return OfflineNext::ReviewInstallArgumentsFirst;
    }
    let Some(observed) = observed else {
        return OfflineNext::Unknown;
    };
    let Some((target_key, epoch)) = context else {
        return OfflineNext::Unknown;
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
        return OfflineNext::StaleOrUnbound;
    }
    match observed.availability {
        LocalAvailability::DeclaredUnavailable => OfflineNext::BlockedOfflinePackageUnavailable,
        LocalAvailability::DeclaredUnverified => OfflineNext::ReviewLocalPackage,
        LocalAvailability::ReviewedLocalAvailabilityDeclared => {
            OfflineNext::UserReinstallAfterSeparateReviewNotPerformed
        }
    }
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
fn inspect_plan(input: &str) -> ReviewPlan {
    let p = parse_review(input.as_bytes()).unwrap();
    assert_eq!(p.export_coverage, Evidence::ExportOnlyNotComplete);
    assert_eq!(p.unmatched_warning_count, None);
    assert_eq!(p.manifest_authentication, Evidence::NotVerified);
    for row in &p.rows {
        assert_eq!(row.source_trust, Evidence::NotVerified);
        assert_eq!(row.version_availability, Evidence::NotAssessed);
        assert_eq!(row.target_installation, Evidence::NotAssessed);
        assert_eq!(row.offline_package, Evidence::NotAssessed);
        assert_eq!(row.installer_digest, Evidence::NotVerified);
        assert_eq!(row.license_or_activation, Evidence::NotVerified);
        assert_eq!(row.credential_store_access, Evidence::NotPerformed);
        assert_eq!(row.actual_installation, Evidence::NotPerformed);
        assert_eq!(row.binary_transfer, Evidence::NotPerformed);
        assert_eq!(row.settings_transfer, Evidence::NotPerformed);
        assert_eq!(row.command_generated, Evidence::NotPerformed);
        assert!(!row.source.binding_sha.is_empty());
    }
    let debug = format!("{p:?}");
    assert!(!debug.contains("OWNED_SYNTHETIC_SOURCE_MARKER"));
    assert!(!debug.contains("SYNTHETIC_OVERRIDE_DO_NOT_REPLAY"));
    assert!(!debug.contains("SYNTHETIC_CUSTOM_DO_NOT_REPLAY"));
    p
}
fn error(input: &str, code: ReviewError) {
    assert_eq!(parse_review(input.as_bytes()), Err(code));
}
fn observed(row: &PackageRow) -> OfflineObservation {
    OfflineObservation {
        source_sha: row.source.binding_sha.clone(),
        package_id: row.id.clone(),
        version: "1.2.3".into(),
        channel: row.channel.clone(),
        scope: row.scope,
        target_key: "receiver-a".into(),
        review_epoch: "review-001".into(),
        availability: LocalAvailability::ReviewedLocalAvailabilityDeclared,
    }
}

#[test]
fn v2_declared_package_receipt_not_installation() {
    let input = current();
    let p = inspect_plan(&input);
    let row = &p.rows[0];
    assert_eq!(p.schema, Schema::V2);
    assert_eq!(p.winget_version.as_deref(), Some("1.2.3-preview"));
    assert_eq!(p.source_count, 1);
    assert!(p.creation_date_declared);
    assert_eq!(row.id, "Example.App");
    assert_eq!(row.source.identifier, "Synthetic.Source");
    assert_eq!(
        row.version,
        DeclaredVersion::ExactDeclaredString("1.2.3".into())
    );
    assert_eq!(row.channel, DeclaredChannel::Named("Stable".into()));
    assert_eq!(row.scope, DeclaredScope::Machine);
    assert_eq!(
        row.next,
        NextReview::VerifySourceVersionAndLocalOfflinePackageBeforeUserReinstall
    );
}

#[test]
fn v1_id_legacy_no_inferred_scope() {
    let input = v1(&[group(SOURCE_A, r#"{"Id":"Example.App","Version":"1.2.3"}"#)]);
    let p = inspect_plan(&input);
    assert_eq!(p.schema, Schema::V1);
    let row = &p.rows[0];
    assert_eq!(row.id, "Example.App");
    assert_eq!(row.scope, DeclaredScope::NotDeclared);
    assert_eq!(row.channel, DeclaredChannel::Missing);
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
    error(&input, ReviewError::MissingField);
}

#[test]
fn v1_preview_version_not_in_v1_schema() {
    let input = v1(&[group(SOURCE_A, r#"{"Id":"Example.App"}"#)]).replace("1.2.3", "1.2.3-preview");
    error(&input, ReviewError::InvalidClientVersion);
}

#[test]
fn invalid_client_version() {
    let input = current().replace("1.2.3-preview", "unknown");
    error(&input, ReviewError::InvalidClientVersion);
}

#[test]
fn unversioned_no_latest_fallback() {
    let input = pack(r#"{"PackageIdentifier":"Example.App"}"#);
    let p = inspect_plan(&input);
    assert_eq!(p.rows[0].version, DeclaredVersion::Missing);
    assert_eq!(p.rows[0].next, NextReview::PinVersionAndReviewSource);
}

#[test]
fn empty_version_distinguished() {
    let input = pack(r#"{"PackageIdentifier":"Example.App","Version":""}"#);
    let p = inspect_plan(&input);
    assert_eq!(p.rows[0].version, DeclaredVersion::EmptyDeclared);
    assert_eq!(p.rows[0].next, NextReview::PinVersionAndReviewSource);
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
            DeclaredVersion::UnknownOrUnpinnedDeclared
        );
        assert_eq!(p.rows[0].next, NextReview::PinVersionAndReviewSource);
    }
}

#[test]
fn exact_declared_version_not_semver_or_availability_claim() {
    let input = pack(r#"{"PackageIdentifier":"Example.App","Version":"v2026-12 (preview)"}"#);
    let p = inspect_plan(&input);
    assert_eq!(
        p.rows[0].version,
        DeclaredVersion::ExactDeclaredString("v2026-12 (preview)".into())
    );
    assert_eq!(p.rows[0].version_availability, Evidence::NotAssessed);
}

#[test]
fn redact_source_argument_and_installer_switches() {
    let input = pack(
        r#"{"PackageIdentifier":"Example.App","Version":"1.2.3","InitialOverrideArguments":"SYNTHETIC_OVERRIDE_DO_NOT_REPLAY","InitialCustomSwitches":"SYNTHETIC_CUSTOM_DO_NOT_REPLAY"}"#,
    );
    let p = inspect_plan(&input);
    let row = &p.rows[0];
    assert!(row.initial_override_present && row.initial_custom_present);
    assert_eq!(row.next, NextReview::ReviewRedactedInstallArguments);
}

#[test]
fn empty_switch_field_still_presence_not_replayed() {
    let input = pack(
        r#"{"PackageIdentifier":"Example.App","Version":"1.2.3","InitialOverrideArguments":""}"#,
    );
    let p = inspect_plan(&input);
    assert!(p.rows[0].initial_override_present);
    assert!(!p.rows[0].initial_custom_present);
    assert_eq!(p.rows[0].next, NextReview::ReviewRedactedInstallArguments);
}

#[test]
fn v1_unknown_switch_field_held() {
    let input = v1(&[group(
        SOURCE_A,
        r#"{"Id":"Example.App","InitialCustomSwitches":"synthetic"}"#,
    )]);
    error(&input, ReviewError::UnknownField);
}

#[test]
fn missing_schema_no_guess() {
    let input = current().replace(&format!(r#""$schema":"{SCHEMA_V2}","#), "");
    error(&input, ReviewError::MissingField);
}

#[test]
fn unknown_schema_no_guess() {
    let input = current().replace(SCHEMA_V2, "https://example.invalid/unknown-schema");
    error(&input, ReviewError::UnknownSchema);
}

#[test]
fn v1_wrong_identifier_key() {
    let input = v1(&[group(SOURCE_A, r#"{"PackageIdentifier":"Example.App"}"#)]);
    error(&input, ReviewError::UnknownField);
}

#[test]
fn v2_wrong_identifier_key() {
    let input = pack(r#"{"Id":"Example.App"}"#);
    error(&input, ReviewError::UnknownField);
}

#[test]
fn duplicate_decoded_unicode_key() {
    let input =
        pack(r#"{"PackageIdentifier":"Example.App","\u0050ackageIdentifier":"Example.Other"}"#);
    error(&input, ReviewError::DuplicateField);
}

#[test]
fn duplicate_source_details_key() {
    let details = r#"{"Name":"s","Name":"dup","Identifier":"Synthetic.Source","Argument":"arg","Type":"Synthetic.Review"}"#;
    let input = v2(&[group(details, r#"{"PackageIdentifier":"Example.App"}"#)]);
    error(&input, ReviewError::DuplicateField);
}

#[test]
fn duplicate_version_field() {
    let input = pack(r#"{"PackageIdentifier":"Example.App","Version":"1","Version":"2"}"#);
    error(&input, ReviewError::DuplicateField);
}

#[test]
fn duplicate_source_identifier_casefold() {
    let a = group(SOURCE_A, r#"{"PackageIdentifier":"Example.One"}"#);
    let b = group(
        &SOURCE_A.replace("Synthetic.Source", "synthetic.source"),
        r#"{"PackageIdentifier":"Example.Two"}"#,
    );
    let input = v2(&[a, b]);
    error(&input, ReviewError::DuplicateSource);
}

#[test]
fn duplicate_package_id_same_source_casefold() {
    let input = pack(r#"{"PackageIdentifier":"Example.App"},{"PackageIdentifier":"example.app"}"#);
    error(&input, ReviewError::DuplicatePackage);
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
        assert_eq!(row.next, NextReview::ResolveSameIdAcrossSources);
    }
}

#[test]
fn missing_package_id() {
    let input = pack(r#"{"Version":"1.2.3"}"#);
    error(&input, ReviewError::MissingField);
}

#[test]
fn invalid_package_id_path_or_switch() {
    let input = pack(r#"{"PackageIdentifier":"--bad"}"#);
    error(&input, ReviewError::InvalidPackageId);
}

#[test]
fn source_detail_missing_argument() {
    let details = r#"{"Name":"s","Identifier":"Synthetic.Source","Type":"Synthetic.Review"}"#;
    let input = v2(&[group(details, r#"{"PackageIdentifier":"Example.App"}"#)]);
    error(&input, ReviewError::MissingField);
}

#[test]
fn source_detail_empty_identifier() {
    let details = SOURCE_A.replace("Synthetic.Source", "");
    let input = v2(&[group(&details, r#"{"PackageIdentifier":"Example.App"}"#)]);
    error(&input, ReviewError::InvalidSourceDeclaration);
}

#[test]
fn invalid_scope_not_defaulted() {
    let input = pack(r#"{"PackageIdentifier":"Example.App","Scope":"system"}"#);
    error(&input, ReviewError::InvalidScope);
}

#[test]
fn empty_channel_and_explicit_user_scope() {
    let input = pack(r#"{"PackageIdentifier":"Example.App","Channel":"","Scope":"user"}"#);
    let p = inspect_plan(&input);
    assert_eq!(p.rows[0].channel, DeclaredChannel::EmptyDeclared);
    assert_eq!(p.rows[0].scope, DeclaredScope::User);
}

#[test]
fn version_whitespace_not_normalized() {
    let input = pack(r#"{"PackageIdentifier":"Example.App","Version":" 1.2.3"}"#);
    error(&input, ReviewError::InvalidVersion);
}

#[test]
fn channel_control_not_displayed() {
    let input = pack(r#"{"PackageIdentifier":"Example.App","Channel":"x\nz"}"#);
    error(&input, ReviewError::InvalidChannel);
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
    assert_eq!(a.rows[0].source_trust, Evidence::NotVerified);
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
            ReviewError::JsonSyntax,
        );
    }
}

#[test]
fn invalid_utf8_and_bom_refused() {
    assert_eq!(parse_review(&[0xff]), Err(ReviewError::InvalidUtf8));
    let mut bytes = vec![0xef, 0xbb, 0xbf];
    bytes.extend_from_slice(current().as_bytes());
    assert_eq!(parse_review(&bytes), Err(ReviewError::JsonSyntax));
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
        error(input, ReviewError::JsonSyntax);
    }
}

#[test]
fn unsupported_scalar_values_and_nested_wrong_type() {
    for value in ["null", "false", "true", "42", "-1"] {
        let pkg = format!(r#"{{"PackageIdentifier":"Example.App","Version":{value}}}"#);
        error(&pack(&pkg), ReviewError::UnsupportedJsonValue);
    }
    error(
        &pack(r#"{"PackageIdentifier":"Example.App","Version":[]}"#),
        ReviewError::WrongType,
    );
    error(
        &pack(r#"{"PackageIdentifier":"Example.App","InitialCustomSwitches":{}}"#),
        ReviewError::WrongType,
    );
}

#[test]
fn strict_unknown_field_refused_all_levels() {
    let root = current().replace(r#""Sources"#, r#""Future":"x","Sources"#);
    error(&root, ReviewError::UnknownField);
    let details = SOURCE_A.replace(r#""Name"#, r#""Unknown":"x","Name"#);
    error(
        &v2(&[group(&details, r#"{"PackageIdentifier":"Example.App"}"#)]),
        ReviewError::UnknownField,
    );
    error(
        &pack(r#"{"PackageIdentifier":"Example.App","Future":"x"}"#),
        ReviewError::UnknownField,
    );
}

#[test]
fn empty_export_not_complete_inventory() {
    let input = v2(&[]);
    let p = inspect_plan(&input);
    assert_eq!((p.source_count, p.rows.len()), (0, 0));
    assert_eq!(p.export_coverage, Evidence::ExportOnlyNotComplete);
    assert_eq!(p.unmatched_warning_count, None);
}

#[test]
fn empty_packages_group_refused() {
    let input = v2(&[group(SOURCE_A, "")]);
    error(&input, ReviewError::EmptyPackageList);
}

#[test]
fn creation_metadata_wrong_type() {
    let input = current().replace(
        r#""CreationDate":"2026-01-01T12:00:00Z""#,
        r#""CreationDate":[]"#,
    );
    error(&input, ReviewError::WrongType);
}

#[test]
fn creation_metadata_never_freshness_evidence() {
    let input = current().replace("2026-01-01T12:00:00Z", "2000-01-01T00:00:00Z");
    let p = inspect_plan(&input);
    assert!(p.creation_date_declared);
    assert_eq!(p.manifest_authentication, Evidence::NotVerified);
}

#[test]
fn input_string_and_nesting_bounds() {
    assert_eq!(
        parse_review(&vec![b'x'; MAX_INPUT + 1]),
        Err(ReviewError::InputTooLarge)
    );
    let wide = format!("\"{}\"", "x".repeat(MAX_STRING + 1));
    error(&wide, ReviewError::StringLimit);
    let deep = "[".repeat(MAX_DEPTH + 2) + &"]".repeat(MAX_DEPTH + 2);
    error(&deep, ReviewError::DepthLimit);
}

#[test]
fn node_and_object_bounds() {
    let nodes = format!(
        "[{}]",
        (0..MAX_NODES).map(|_| "\"\"").collect::<Vec<_>>().join(",")
    );
    error(&nodes, ReviewError::NodeLimit);
    let fields = (0..=MAX_OBJECT)
        .map(|i| format!("\"k{i}\":\"v\""))
        .collect::<Vec<_>>()
        .join(",");
    error(&format!("{{{fields}}}"), ReviewError::ObjectLimit);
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
    error(&input, ReviewError::TooManySources);
}

#[test]
fn package_count_bound() {
    let entries = (0..=MAX_PACKAGES)
        .map(|i| format!(r#"{{"PackageIdentifier":"Example.App{i}"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let input = pack(&entries);
    error(&input, ReviewError::TooManyPackages);
}

#[test]
fn offline_evidence_absent_not_inferred_from_export() {
    let p = inspect_plan(&current());
    assert_eq!(
        offline_next(&p.rows[0], Some(("receiver-a", "review-001")), None),
        OfflineNext::Unknown
    );
}

#[test]
fn offline_unavailable_bound_blocks() {
    let p = inspect_plan(&current());
    let row = &p.rows[0];
    let mut o = observed(row);
    o.availability = LocalAvailability::DeclaredUnavailable;
    assert_eq!(
        offline_next(row, Some(("receiver-a", "review-001")), Some(&o)),
        OfflineNext::BlockedOfflinePackageUnavailable
    );
}

#[test]
fn offline_unverified_local_requires_review() {
    let p = inspect_plan(&current());
    let row = &p.rows[0];
    let mut o = observed(row);
    o.availability = LocalAvailability::DeclaredUnverified;
    assert_eq!(
        offline_next(row, Some(("receiver-a", "review-001")), Some(&o)),
        OfflineNext::ReviewLocalPackage
    );
}

#[test]
fn offline_reviewed_availability_only_manual_reinstall() {
    let p = inspect_plan(&current());
    let row = &p.rows[0];
    let o = observed(row);
    assert_eq!(
        offline_next(row, Some(("receiver-a", "review-001")), Some(&o)),
        OfflineNext::UserReinstallAfterSeparateReviewNotPerformed
    );
    assert_eq!(row.actual_installation, Evidence::NotPerformed);
    assert_eq!(row.license_or_activation, Evidence::NotVerified);
}

#[test]
fn offline_stale_context_wrong_source_version_id_rejected() {
    let p = inspect_plan(&current());
    let row = &p.rows[0];
    let mut o = observed(row);
    assert_eq!(
        offline_next(row, Some(("receiver-a", "review-old")), Some(&o)),
        OfflineNext::StaleOrUnbound
    );
    assert_eq!(offline_next(row, None, Some(&o)), OfflineNext::Unknown);
    o.source_sha = "0".repeat(64);
    assert_eq!(
        offline_next(row, Some(("receiver-a", "review-001")), Some(&o)),
        OfflineNext::StaleOrUnbound
    );
    o = observed(row);
    o.version = "2".into();
    assert_eq!(
        offline_next(row, Some(("receiver-a", "review-001")), Some(&o)),
        OfflineNext::StaleOrUnbound
    );
    o = observed(row);
    o.package_id = "example.app".into();
    assert_eq!(
        offline_next(row, Some(("receiver-a", "review-001")), Some(&o)),
        OfflineNext::StaleOrUnbound
    );

    o = observed(row);
    assert_eq!(
        offline_next(row, Some(("receiver-b", "review-001")), Some(&o)),
        OfflineNext::StaleOrUnbound
    );
    o.channel = DeclaredChannel::Named("Other".into());
    assert_eq!(
        offline_next(row, Some(("receiver-a", "review-001")), Some(&o)),
        OfflineNext::StaleOrUnbound
    );
    o = observed(row);
    o.scope = DeclaredScope::User;
    assert_eq!(
        offline_next(row, Some(("receiver-a", "review-001")), Some(&o)),
        OfflineNext::StaleOrUnbound
    );
}

#[test]
fn offline_unpinned_or_cross_source_no_reinstall() {
    let p = inspect_plan(&pack(r#"{"PackageIdentifier":"Example.App"}"#));
    let row = &p.rows[0];
    let o = observed(row);
    assert_eq!(
        offline_next(row, Some(("receiver-a", "review-001")), Some(&o)),
        OfflineNext::SourceOrVersionReviewFirst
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
            offline_next(
                row,
                Some(("receiver-a", "review-001")),
                Some(&observed(row))
            ),
            OfflineNext::SourceOrVersionReviewFirst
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
        offline_next(
            row,
            Some(("receiver-a", "review-001")),
            Some(&observed(row))
        ),
        OfflineNext::ReviewInstallArgumentsFirst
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
        error(&input, ReviewError::InvalidCreationMetadata);
    }
    assert!(valid_creation_date("2024-02-29T22:24:39.287-00:00"));
}
#[test]
fn missing_sources_not_treated_as_complete_empty_inventory() {
    let input = format!(r#"{{"$schema":"{SCHEMA_V2}","WinGetVersion":"1.2.3"}}"#);
    error(&input, ReviewError::MissingField);
}
