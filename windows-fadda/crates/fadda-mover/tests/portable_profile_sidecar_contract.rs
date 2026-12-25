//! Test-only private proposed manifest sidecar, independent of Archive v1.
//! All input/output is in memory. No runtime exporter, serialization API,
//! path authority, file write/read, app import/install, network or transfer.

use fadda_mover::profile_handoff::{
    PortableProfileManifest, PortableProfilePackage, ProfileContentEvidence,
    ProfileImportDisposition, ProfilePackageError, ProfileProvenance, ProgramActivationEvidence,
    ProgramInstallationEvidence, MAX_PORTABLE_PROFILE_BYTES,
};
use std::collections::BTreeMap;
use std::fmt;

const MAX_SIDECAR_BYTES: usize = 4096;
const MAX_NAME_UTF8_BYTES: usize = 1020;
const SCHEMA: &str = "fadda-portable-profile-sidecar";
const VERSION: &str = "1";
const APP: &str = "vscode";
const PROFILE_TYPE: &str = "code-profile";
const KEYS: [&str; 23] = [
    "schema",
    "version",
    "app",
    "profile_type",
    "provenance",
    "filename_utf8_hex",
    "logical_bytes",
    "sha256",
    "content",
    "manual_import",
    "manual_reinstall",
    "target_app",
    "target_compatibility",
    "offline_package",
    "program_installation",
    "program_binary_transfer",
    "activation",
    "license",
    "import_performed",
    "manifest_authentication",
    "archive_publication",
    "transport",
    "destination_write",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidecarError {
    TooLarge,
    InvalidUtf8,
    InvalidAscii,
    InvalidSyntax,
    DuplicateField,
    UnknownField,
    MissingField,
    NoncanonicalOrder,
    UnsupportedSchema,
    UnsupportedVersion,
    UnsupportedAppOrType,
    InvalidProvenance,
    InvalidFileNameEncoding,
    InvalidProfileLeaf,
    InvalidLength,
    InvalidDigest,
    SemanticsMismatch,
    PayloadLengthMismatch,
    PayloadDigestMismatch,
    ExistingProfileContractMismatch,
    NoncanonicalEncoding,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppDeclaration {
    CallerDeclaredVsCode,
    SyntheticVsCodeFormatOnly,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ManualReinstall {
    IfAppAbsentReviewOfflinePackageThenUserReinstallAndRecheck,
    SyntheticNotApplicable,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotAssessed {
    TargetAndOfflinePackage,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotPerformed {
    BinaryTransferOrImport,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotVerified {
    License,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotEstablished {
    ManifestAuthenticationOrArchivePublication,
}

// Private receipt, no payload, file path or runtime action. Neither an
// encoded nor decoded sidecar is authority to write, install, import, move
// or assert authentic profile provenance. Never print declared filename.
struct ReviewedSidecar {
    manifest: PortableProfileManifest,
    declared_app: AppDeclaration,
    content: ProfileContentEvidence,
    manual_import: ProfileImportDisposition,
    manual_reinstall: ManualReinstall,
    target_and_offline: NotAssessed,
    program_installation: ProgramInstallationEvidence,
    binary_transfer: NotPerformed,
    activation: ProgramActivationEvidence,
    license: NotVerified,
    profile_import: NotPerformed,
    authentication_or_publication: NotEstablished,
}
impl fmt::Debug for ReviewedSidecar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReviewedSidecar")
            .field("logical_bytes", &self.manifest.logical_bytes())
            .field("declared_app", &self.declared_app)
            .field("manual_import", &self.manual_import)
            .field("manual_reinstall", &self.manual_reinstall)
            .finish_non_exhaustive()
    }
}
fn digest_is_canonical(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let byte = *byte;
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 15) as usize] as char);
    }
    output
}
fn decode_filename_hex(value: &str) -> Result<String, SidecarError> {
    if value.is_empty() || value.len() > MAX_NAME_UTF8_BYTES * 2 || !value.len().is_multiple_of(2) {
        return Err(SidecarError::InvalidFileNameEncoding);
    }
    fn nibble(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            _ => None,
        }
    }
    let mut decoded = Vec::with_capacity(value.len() / 2);
    for pair in value.as_bytes().as_chunks::<2>().0 {
        let a = nibble(pair[0]).ok_or(SidecarError::InvalidFileNameEncoding)?;
        let b = nibble(pair[1]).ok_or(SidecarError::InvalidFileNameEncoding)?;
        decoded.push((a << 4) | b);
    }
    String::from_utf8(decoded).map_err(|_| SidecarError::InvalidFileNameEncoding)
}
fn canonical_length(value: &str) -> Result<usize, SidecarError> {
    if value.is_empty()
        || value.len() > MAX_PORTABLE_PROFILE_BYTES.to_string().len()
        || value.starts_with('0')
        || !value.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(SidecarError::InvalidLength);
    }
    let n = value
        .parse::<usize>()
        .map_err(|_| SidecarError::InvalidLength)?;
    if n == 0 || n > MAX_PORTABLE_PROFILE_BYTES {
        return Err(SidecarError::InvalidLength);
    }
    Ok(n)
}
fn source_error(value: ProfilePackageError) -> SidecarError {
    match value {
        ProfilePackageError::InvalidDeclaredFileName => SidecarError::InvalidProfileLeaf,
        ProfilePackageError::EmptyPayload | ProfilePackageError::PayloadTooLarge => {
            SidecarError::InvalidLength
        }
        ProfilePackageError::PayloadLengthMismatch => SidecarError::PayloadLengthMismatch,
        ProfilePackageError::PayloadDigestMismatch => SidecarError::PayloadDigestMismatch,
    }
}
fn provenance_labels(
    provenance: ProfileProvenance,
) -> (
    &'static str,
    &'static str,
    &'static str,
    AppDeclaration,
    ManualReinstall,
) {
    match provenance {
        ProfileProvenance::CallerDeclaredVsCodeLocalExport => (
            "caller-declared-local-export",
            "requires-user-import-after-review",
            "if-app-absent-review-offline-package-user-reinstall-and-recheck",
            AppDeclaration::CallerDeclaredVsCode,
            ManualReinstall::IfAppAbsentReviewOfflinePackageThenUserReinstallAndRecheck,
        ),
        ProfileProvenance::SyntheticFixture => (
            "synthetic-fixture",
            "synthetic-only-no-import",
            "synthetic-not-applicable",
            AppDeclaration::SyntheticVsCodeFormatOnly,
            ManualReinstall::SyntheticNotApplicable,
        ),
    }
}
fn verify_existing_contract(manifest: &PortableProfileManifest) -> Result<(), SidecarError> {
    let expected = match manifest.provenance() {
        ProfileProvenance::CallerDeclaredVsCodeLocalExport => {
            ProfileImportDisposition::RequiresUserImportAfterReview
        }
        ProfileProvenance::SyntheticFixture => ProfileImportDisposition::SyntheticOnlyNoImport,
    };
    if manifest.import_disposition() != expected
        || !manifest.requires_content_review()
        || manifest.content_evidence() != ProfileContentEvidence::OpaqueNotInspected
        || manifest.program_installation_evidence() != ProgramInstallationEvidence::NotPerformed
        || manifest.program_activation_evidence() != ProgramActivationEvidence::NotVerified
    {
        return Err(SidecarError::ExistingProfileContractMismatch);
    }
    Ok(())
}

// Verify the real typed manifest against the provided exact payload before
// encoding. This captures only opaque-byte consistency, never authenticity.
fn encode(manifest: &PortableProfileManifest, candidate: &[u8]) -> Result<Vec<u8>, SidecarError> {
    manifest.verify_candidate(candidate).map_err(source_error)?;
    verify_existing_contract(manifest)?;
    let length = manifest.logical_bytes().to_string();
    canonical_length(&length)?;
    if !digest_is_canonical(manifest.sha256()) {
        return Err(SidecarError::InvalidDigest);
    }
    let name = manifest.declared_file_name().as_bytes();
    if name.is_empty() || name.len() > MAX_NAME_UTF8_BYTES {
        return Err(SidecarError::InvalidFileNameEncoding);
    }
    let name_hex = hex_encode(name);
    let (provenance, import, reinstall, _, _) = provenance_labels(manifest.provenance());
    let values = [
        SCHEMA,
        VERSION,
        APP,
        PROFILE_TYPE,
        provenance,
        &name_hex,
        &length,
        manifest.sha256(),
        "opaque-not-inspected",
        import,
        reinstall,
        "not-assessed",
        "not-assessed",
        "not-assessed",
        "not-performed",
        "not-performed",
        "not-verified",
        "not-verified",
        "not-performed",
        "not-established",
        "not-established",
        "not-performed",
        "not-performed",
    ];
    let mut sidecar = String::new();
    for (key, value) in KEYS.iter().zip(values) {
        sidecar.push_str(key);
        sidecar.push('=');
        sidecar.push_str(value);
        sidecar.push('\n');
    }
    if sidecar.len() > MAX_SIDECAR_BYTES {
        return Err(SidecarError::TooLarge);
    }
    Ok(sidecar.into_bytes())
}

fn parse_fields(sidecar: &[u8]) -> Result<BTreeMap<&str, &str>, SidecarError> {
    if sidecar.len() > MAX_SIDECAR_BYTES {
        return Err(SidecarError::TooLarge);
    }
    let text = std::str::from_utf8(sidecar).map_err(|_| SidecarError::InvalidUtf8)?;
    if !text.is_ascii() {
        return Err(SidecarError::InvalidAscii);
    }
    if text.is_empty() || !text.ends_with('\n') || text.contains('\r') {
        return Err(SidecarError::InvalidSyntax);
    }
    let mut fields = BTreeMap::new();
    let mut order = Vec::new();
    for line in text.split_terminator('\n') {
        let (key, value) = line.split_once('=').ok_or(SidecarError::InvalidSyntax)?;
        if key.is_empty()
            || value.is_empty()
            || value.contains('=')
            || value.bytes().any(|byte| !(b'!'..=b'~').contains(&byte))
        {
            return Err(SidecarError::InvalidSyntax);
        }
        if !KEYS.contains(&key) {
            return Err(SidecarError::UnknownField);
        }
        if fields.insert(key, value).is_some() {
            return Err(SidecarError::DuplicateField);
        }
        order.push(key);
    }
    if fields.len() != KEYS.len() {
        return Err(SidecarError::MissingField);
    }
    if order.as_slice() != KEYS {
        return Err(SidecarError::NoncanonicalOrder);
    }
    Ok(fields)
}

// Untrusted metadata cannot construct the actual manifest's private fields.
// With separately supplied bounded candidate bytes, invoke the real package
// constructor, then compare its minted length/digest/provenance and actual
// verify_candidate. No path/I/O or authenticity evidence.
fn decode(sidecar: &[u8], candidate: &[u8]) -> Result<ReviewedSidecar, SidecarError> {
    let fields = parse_fields(sidecar)?;
    if fields["schema"] != SCHEMA {
        return Err(SidecarError::UnsupportedSchema);
    }
    if fields["version"] != VERSION {
        return Err(SidecarError::UnsupportedVersion);
    }
    if fields["app"] != APP || fields["profile_type"] != PROFILE_TYPE {
        return Err(SidecarError::UnsupportedAppOrType);
    }
    let provenance = match fields["provenance"] {
        "caller-declared-local-export" => ProfileProvenance::CallerDeclaredVsCodeLocalExport,
        "synthetic-fixture" => ProfileProvenance::SyntheticFixture,
        _ => return Err(SidecarError::InvalidProvenance),
    };
    let (_, import, reinstall, declared_app, manual_reinstall) = provenance_labels(provenance);
    let constants = [
        ("content", "opaque-not-inspected"),
        ("manual_import", import),
        ("manual_reinstall", reinstall),
        ("target_app", "not-assessed"),
        ("target_compatibility", "not-assessed"),
        ("offline_package", "not-assessed"),
        ("program_installation", "not-performed"),
        ("program_binary_transfer", "not-performed"),
        ("activation", "not-verified"),
        ("license", "not-verified"),
        ("import_performed", "not-performed"),
        ("manifest_authentication", "not-established"),
        ("archive_publication", "not-established"),
        ("transport", "not-performed"),
        ("destination_write", "not-performed"),
    ];
    if constants.iter().any(|(key, value)| fields[*key] != *value) {
        return Err(SidecarError::SemanticsMismatch);
    }
    let length = canonical_length(fields["logical_bytes"])?;
    let digest = fields["sha256"];
    if !digest_is_canonical(digest) {
        return Err(SidecarError::InvalidDigest);
    }
    if candidate.len() != length {
        return Err(SidecarError::PayloadLengthMismatch);
    }
    let name = decode_filename_hex(fields["filename_utf8_hex"])?;
    let package = PortableProfilePackage::from_opaque_bytes(&name, candidate.to_vec(), provenance)
        .map_err(source_error)?;
    let (manifest, _opaque_bytes) = package.into_parts();
    if manifest.logical_bytes() != length {
        return Err(SidecarError::PayloadLengthMismatch);
    }
    if manifest.sha256() != digest {
        return Err(SidecarError::PayloadDigestMismatch);
    }
    manifest.verify_candidate(candidate).map_err(source_error)?;
    verify_existing_contract(&manifest)?;
    if encode(&manifest, candidate)?.as_slice() != sidecar {
        return Err(SidecarError::NoncanonicalEncoding);
    }
    let manual_import = manifest.import_disposition();
    let content = manifest.content_evidence();
    let program_installation = manifest.program_installation_evidence();
    let activation = manifest.program_activation_evidence();
    Ok(ReviewedSidecar {
        manifest,
        declared_app,
        content,
        manual_import,
        manual_reinstall,
        target_and_offline: NotAssessed::TargetAndOfflinePackage,
        program_installation,
        binary_transfer: NotPerformed::BinaryTransferOrImport,
        activation,
        license: NotVerified::License,
        profile_import: NotPerformed::BinaryTransferOrImport,
        authentication_or_publication: NotEstablished::ManifestAuthenticationOrArchivePublication,
    })
}

fn fixture(
    name: &str,
    payload: &[u8],
    provenance: ProfileProvenance,
) -> (PortableProfileManifest, Vec<u8>) {
    let (manifest, bytes) =
        PortableProfilePackage::from_opaque_bytes(name, payload.to_vec(), provenance)
            .unwrap()
            .into_parts();
    assert_eq!(bytes, payload);
    let sidecar = encode(&manifest, payload).unwrap();
    (manifest, sidecar)
}
fn ordinary() -> (PortableProfileManifest, Vec<u8>) {
    fixture(
        "fixture.code-profile",
        b"abc",
        ProfileProvenance::CallerDeclaredVsCodeLocalExport,
    )
}
fn replace_field(sidecar: &[u8], key: &str, new_value: &str) -> Vec<u8> {
    let text = std::str::from_utf8(sidecar).unwrap();
    let mut count = 0;
    let mut output = String::new();
    for line in text.lines() {
        if line.split_once('=').is_some_and(|(k, _)| k == key) {
            count += 1;
            output.push_str(key);
            output.push('=');
            output.push_str(new_value);
        } else {
            output.push_str(line);
        }
        output.push('\n');
    }
    assert_eq!(count, 1);
    output.into_bytes()
}
fn remove_field(sidecar: &[u8], key: &str) -> Vec<u8> {
    let text = std::str::from_utf8(sidecar).unwrap();
    let mut count = 0;
    let mut output = String::new();
    for line in text.lines() {
        if line.split_once('=').is_some_and(|(k, _)| k == key) {
            count += 1;
            continue;
        }
        output.push_str(line);
        output.push('\n');
    }
    assert_eq!(count, 1);
    output.into_bytes()
}
fn expect_error(sidecar: &[u8], payload: &[u8], expected: SidecarError) {
    assert_eq!(decode(sidecar, payload).unwrap_err(), expected);
}
fn assert_no_operations(r: &ReviewedSidecar) {
    assert_eq!(r.content, ProfileContentEvidence::OpaqueNotInspected);
    assert_eq!(r.target_and_offline, NotAssessed::TargetAndOfflinePackage);
    assert_eq!(
        r.program_installation,
        ProgramInstallationEvidence::NotPerformed
    );
    assert_eq!(r.binary_transfer, NotPerformed::BinaryTransferOrImport);
    assert_eq!(r.activation, ProgramActivationEvidence::NotVerified);
    assert_eq!(r.license, NotVerified::License);
    assert_eq!(r.profile_import, NotPerformed::BinaryTransferOrImport);
    assert_eq!(
        r.authentication_or_publication,
        NotEstablished::ManifestAuthenticationOrArchivePublication
    );
    let debug = format!("{r:?}");
    assert!(!debug.contains(r.manifest.declared_file_name()));
    assert!(!debug.contains(r.manifest.sha256()));
}

#[test]
fn declared_profile_roundtrip_exact_bytes_and_manual_only() {
    let (manifest, sidecar) = ordinary();
    let r = decode(&sidecar, b"abc").unwrap();
    assert_eq!(r.manifest, manifest);
    assert_eq!(r.declared_app, AppDeclaration::CallerDeclaredVsCode);
    assert_eq!(
        r.manual_import,
        ProfileImportDisposition::RequiresUserImportAfterReview
    );
    assert_eq!(
        r.manual_reinstall,
        ManualReinstall::IfAppAbsentReviewOfflinePackageThenUserReinstallAndRecheck
    );
    assert_eq!(encode(&r.manifest, b"abc").unwrap(), sidecar);
    assert_no_operations(&r);
}

#[test]
fn synthetic_profile_roundtrip_never_import_or_reinstall() {
    let (manifest, sidecar) = fixture(
        "fixture.code-profile",
        b"abc",
        ProfileProvenance::SyntheticFixture,
    );
    let r = decode(&sidecar, b"abc").unwrap();
    assert_eq!(r.manifest, manifest);
    assert_eq!(r.declared_app, AppDeclaration::SyntheticVsCodeFormatOnly);
    assert_eq!(
        r.manual_import,
        ProfileImportDisposition::SyntheticOnlyNoImport
    );
    assert_eq!(r.manual_reinstall, ManualReinstall::SyntheticNotApplicable);
    assert_no_operations(&r);
}

#[test]
fn unicode_filename_and_opaque_non_utf8_payload_preserved() {
    let name = "ملف-😀-إعداد.code-profile";
    let payload = b"\xef\xbb\xbf{\"synthetic\":true}\r\n\xff";
    let (manifest, sidecar) = fixture(name, payload, ProfileProvenance::SyntheticFixture);
    assert!(std::str::from_utf8(&sidecar).unwrap().is_ascii());
    let r = decode(&sidecar, payload).unwrap();
    assert_eq!(r.manifest, manifest);
    assert_eq!(r.manifest.declared_file_name(), name);
    assert_eq!(r.manifest.verify_candidate(payload), Ok(()));
    assert_eq!(encode(&r.manifest, payload).unwrap(), sidecar);
    assert_no_operations(&r);
}

#[test]
fn valid_literal_replacement_character_is_not_invalid_utf8() {
    let name = "literal-�.code-profile";
    let (_, s) = fixture(name, b"abc", ProfileProvenance::SyntheticFixture);
    let r = decode(&s, b"abc").unwrap();
    assert_eq!(r.manifest.declared_file_name(), name);
    assert_no_operations(&r);
}

#[test]
fn sidecar_does_not_embed_opaque_payload_or_plain_filename() {
    let name = "synthetic-data-marker.code-profile";
    let payload = b"SYNTHETIC-OPAQUE-PAYLOAD-MARKER";
    let (_, s) = fixture(name, payload, ProfileProvenance::SyntheticFixture);
    let text = std::str::from_utf8(&s).unwrap();
    assert!(!text.contains(name));
    assert!(!text.contains(std::str::from_utf8(payload).unwrap()));
    assert!(text.contains(&hex_encode(name.as_bytes())));
    let r = decode(&s, payload).unwrap();
    assert_no_operations(&r);
}

#[test]
fn same_length_payload_change_rejected() {
    let (_, s) = ordinary();
    expect_error(&s, b"abd", SidecarError::PayloadDigestMismatch);
}

#[test]
fn truncated_payload_rejected() {
    let (_, s) = ordinary();
    expect_error(&s, b"ab", SidecarError::PayloadLengthMismatch);
}

#[test]
fn extra_payload_byte_rejected() {
    let (_, s) = ordinary();
    expect_error(&s, b"abcd", SidecarError::PayloadLengthMismatch);
}

#[test]
fn encode_rejects_same_length_candidate_change() {
    let (manifest, _) = ordinary();
    assert_eq!(
        encode(&manifest, b"abd"),
        Err(SidecarError::PayloadDigestMismatch)
    );
}

#[test]
fn encode_rejects_candidate_length_change() {
    let (manifest, _) = ordinary();
    assert_eq!(
        encode(&manifest, b"ab"),
        Err(SidecarError::PayloadLengthMismatch)
    );
}

#[test]
fn recomputed_pair_only_proves_new_bytes_not_authenticity() {
    let (old_m, old_s) = ordinary();
    let (new_m, new_s) = fixture(
        "fixture.code-profile",
        b"abd",
        ProfileProvenance::CallerDeclaredVsCodeLocalExport,
    );
    assert_ne!(old_m.sha256(), new_m.sha256());
    assert_ne!(old_s, new_s);
    expect_error(&old_s, b"abd", SidecarError::PayloadDigestMismatch);
    let r = decode(&new_s, b"abd").unwrap();
    assert_eq!(r.manifest, new_m);
    assert_no_operations(&r);
}

#[test]
fn outer_invalid_utf8_rejected() {
    expect_error(&[0xff, 0xfe], b"abc", SidecarError::InvalidUtf8);
}

#[test]
fn outer_utf8_bom_non_ascii_rejected() {
    let (_, s) = ordinary();
    let mut changed = vec![0xef, 0xbb, 0xbf];
    changed.extend_from_slice(&s);
    expect_error(&changed, b"abc", SidecarError::InvalidAscii);
}

#[test]
fn outer_valid_unicode_not_canonical_ascii_rejected() {
    let (_, s) = ordinary();
    let changed = replace_field(&s, "app", "تطبيق");
    expect_error(&changed, b"abc", SidecarError::InvalidAscii);
}

#[test]
fn sidecar_size_bound_checked_before_utf8() {
    let big = vec![0xff; MAX_SIDECAR_BYTES + 1];
    expect_error(&big, b"abc", SidecarError::TooLarge);
}

#[test]
fn all_required_fields_missing_are_rejected() {
    let (_, s) = ordinary();
    for key in KEYS {
        let changed = remove_field(&s, key);
        expect_error(&changed, b"abc", SidecarError::MissingField);
    }
}

#[test]
fn all_duplicate_known_fields_rejected() {
    let (_, s) = ordinary();
    let str_s = std::str::from_utf8(&s).unwrap();
    for key in KEYS {
        let line = str_s
            .lines()
            .find(|line| line.split_once('=').is_some_and(|(k, _)| k == key))
            .unwrap();
        let mut changed = s.clone();
        changed.extend_from_slice(line.as_bytes());
        changed.push(b'\n');
        expect_error(&changed, b"abc", SidecarError::DuplicateField);
    }
}

#[test]
fn unknown_field_rejected() {
    let (_, mut s) = ordinary();
    s.extend_from_slice(b"installed_path=unknown\n");
    expect_error(&s, b"abc", SidecarError::UnknownField);
}

#[test]
fn noncanonical_field_order_rejected() {
    let (_, s) = ordinary();
    let text = std::str::from_utf8(&s).unwrap();
    let mut lines: Vec<&str> = text.lines().collect();
    lines.swap(0, 1);
    let changed = lines.join("\n") + "\n";
    expect_error(changed.as_bytes(), b"abc", SidecarError::NoncanonicalOrder);
}

#[test]
fn missing_terminal_lf_rejected() {
    let (_, mut s) = ordinary();
    assert_eq!(s.pop(), Some(b'\n'));
    expect_error(&s, b"abc", SidecarError::InvalidSyntax);
}

#[test]
fn blank_line_rejected() {
    let (_, mut s) = ordinary();
    s.push(b'\n');
    expect_error(&s, b"abc", SidecarError::InvalidSyntax);
}

#[test]
fn crlf_is_not_canonical_rejected() {
    let (_, s) = ordinary();
    let changed = std::str::from_utf8(&s).unwrap().replace('\n', "\r\n");
    expect_error(changed.as_bytes(), b"abc", SidecarError::InvalidSyntax);
}

#[test]
fn extra_equals_and_whitespace_rejected() {
    let (_, s) = ordinary();
    for value in ["vscode=other", " vscode", "vscode ", "vscode\t"] {
        expect_error(
            &replace_field(&s, "app", value),
            b"abc",
            SidecarError::InvalidSyntax,
        );
    }
}

#[test]
fn future_schema_rejected() {
    let (_, s) = ordinary();
    let changed = replace_field(&s, "schema", "other-format");
    expect_error(&changed, b"abc", SidecarError::UnsupportedSchema);
}

#[test]
fn future_version_rejected() {
    let (_, s) = ordinary();
    let changed = replace_field(&s, "version", "2");
    expect_error(&changed, b"abc", SidecarError::UnsupportedVersion);
}

#[test]
fn wrong_app_rejected() {
    let (_, s) = ordinary();
    let changed = replace_field(&s, "app", "other-app");
    expect_error(&changed, b"abc", SidecarError::UnsupportedAppOrType);
}

#[test]
fn executable_type_rejected() {
    let (_, s) = ordinary();
    let changed = replace_field(&s, "profile_type", "exe");
    expect_error(&changed, b"abc", SidecarError::UnsupportedAppOrType);
}

#[test]
fn invalid_provenance_rejected() {
    let (_, s) = ordinary();
    let changed = replace_field(&s, "provenance", "verified-official-export");
    expect_error(&changed, b"abc", SidecarError::InvalidProvenance);
}

#[test]
fn changed_provenance_cannot_gain_manual_semantics() {
    let (_, s) = ordinary();
    let changed = replace_field(&s, "provenance", "synthetic-fixture");
    expect_error(&changed, b"abc", SidecarError::SemanticsMismatch);
}

#[test]
fn all_manual_and_non_claim_semantics_escalations_rejected() {
    let (_, s) = ordinary();
    for (key, value) in [
        ("content", "inspected-safe"),
        ("manual_import", "automatic-import"),
        ("manual_reinstall", "automatic-install"),
        ("target_app", "present"),
        ("target_compatibility", "compatible"),
        ("offline_package", "available"),
        ("program_installation", "performed"),
        ("program_binary_transfer", "performed"),
        ("activation", "verified"),
        ("license", "verified"),
        ("import_performed", "performed"),
        ("manifest_authentication", "established"),
        ("archive_publication", "established"),
        ("transport", "performed"),
        ("destination_write", "performed"),
    ] {
        expect_error(
            &replace_field(&s, key, value),
            b"abc",
            SidecarError::SemanticsMismatch,
        );
    }
}

#[test]
fn synthetic_cannot_be_promoted_to_real_import() {
    let (_, s) = fixture(
        "fixture.code-profile",
        b"abc",
        ProfileProvenance::SyntheticFixture,
    );
    let changed = replace_field(&s, "manual_import", "requires-user-import-after-review");
    expect_error(&changed, b"abc", SidecarError::SemanticsMismatch);
    let changed = replace_field(&s, "provenance", "caller-declared-local-export");
    expect_error(&changed, b"abc", SidecarError::SemanticsMismatch);
}

#[test]
fn malformed_length_names_and_bounds_rejected() {
    let (_, s) = ordinary();
    for value in [
        "0",
        "03",
        "-1",
        "+3",
        "1.0",
        "16777217",
        "9999999999999999999999999",
        "3x",
    ] {
        expect_error(
            &replace_field(&s, "logical_bytes", value),
            b"abc",
            SidecarError::InvalidLength,
        );
    }
    assert_eq!(canonical_length("1"), Ok(1));
    assert_eq!(
        canonical_length(&MAX_PORTABLE_PROFILE_BYTES.to_string()),
        Ok(MAX_PORTABLE_PROFILE_BYTES)
    );
}

#[test]
fn declared_length_mismatch_before_payload_copy() {
    let (_, s) = ordinary();
    let changed = replace_field(&s, "logical_bytes", "4");
    expect_error(&changed, b"abc", SidecarError::PayloadLengthMismatch);
}

#[test]
fn digest_wrong_shape_rejected() {
    let (_, s) = ordinary();
    for value in [
        "abc",
        "g",
        &"a".repeat(63),
        &"F".repeat(64),
        &"g".repeat(64),
    ] {
        expect_error(
            &replace_field(&s, "sha256", value),
            b"abc",
            SidecarError::InvalidDigest,
        );
    }
}

#[test]
fn valid_shape_wrong_digest_rejected() {
    let (_, s) = ordinary();
    let changed = replace_field(&s, "sha256", &"0".repeat(64));
    expect_error(&changed, b"abc", SidecarError::PayloadDigestMismatch);
}

#[test]
fn filename_hex_odd_uppercase_and_nonhex_rejected() {
    let (_, s) = ordinary();
    for value in ["f", "FF", "gg", "12z4"] {
        expect_error(
            &replace_field(&s, "filename_utf8_hex", value),
            b"abc",
            SidecarError::InvalidFileNameEncoding,
        );
    }
}

#[test]
fn filename_decoded_invalid_utf8_rejected() {
    let (_, s) = ordinary();
    let changed = replace_field(&s, "filename_utf8_hex", "ff");
    expect_error(&changed, b"abc", SidecarError::InvalidFileNameEncoding);
}

#[test]
fn filename_hex_bound_without_large_payload() {
    let (_, s) = ordinary();
    let value = "61".repeat(MAX_NAME_UTF8_BYTES + 1);
    expect_error(
        &replace_field(&s, "filename_utf8_hex", &value),
        b"abc",
        SidecarError::InvalidFileNameEncoding,
    );
}

#[test]
fn decoded_pathlike_or_wrong_type_refused_by_real_profile_contract() {
    let (_, s) = ordinary();
    for name in [
        "../fixture.code-profile",
        "folder/fixture.code-profile",
        r"C:\fixture.code-profile",
        "fixture.exe",
        "profile\u{202e}.code-profile",
        ".code-profile",
    ] {
        let change = replace_field(&s, "filename_utf8_hex", &hex_encode(name.as_bytes()));
        expect_error(&change, b"abc", SidecarError::InvalidProfileLeaf);
    }
}

#[test]
fn existing_profile_leaf_length_guard_reused() {
    let (_, s) = ordinary();
    let name = format!("{}.code-profile", "a".repeat(256));
    let changed = replace_field(&s, "filename_utf8_hex", &hex_encode(name.as_bytes()));
    expect_error(&changed, b"abc", SidecarError::InvalidProfileLeaf);
}

#[test]
fn known_digest_vector_and_canonical_length_in_sidecar() {
    let (_, s) = ordinary();
    let f = parse_fields(&s).unwrap();
    assert_eq!(f["logical_bytes"], "3");
    assert_eq!(
        f["sha256"],
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(f["schema"], SCHEMA);
    assert_eq!(f["version"], VERSION);
    assert_no_operations(&decode(&s, b"abc").unwrap());
}
