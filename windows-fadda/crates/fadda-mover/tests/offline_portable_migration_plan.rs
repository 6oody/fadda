//! Pure test-only acceptance model for a separate read-only migration review.
//! No production API, archive format/parser/writer change, file, app, installer,
//! network or target probe. All bytes and observations below are synthetic.

use fadda_core::crypto::sha256_hex;
use fadda_mover::profile_handoff::{
    PortableProfileManifest, PortableProfilePackage, ProfileContentEvidence,
    ProfileImportDisposition, ProfileProvenance, ProgramActivationEvidence,
    ProgramInstallationEvidence, MAX_PORTABLE_PROFILE_BYTES,
};
use std::collections::BTreeSet;

const MAX_ROWS: usize = 64;
const MAX_ENTRY: u64 = MAX_PORTABLE_PROFILE_BYTES as u64;
const MAX_TOTAL: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Data,
    DeclaredVsCodeProfile,
    SyntheticProfile,
    UnsupportedProgram,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureClaim {
    NotCaptured,
    OpaqueBytes,
}

#[derive(Clone)]
struct CaptureInput {
    claim: CaptureClaim,
    length: Option<u64>,
    digest: Option<String>,
    bytes: Option<Vec<u8>>,
    profile: Option<PortableProfileManifest>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Context {
    target: String,
    epoch: String,
}

#[derive(Clone)]
struct Observation<T> {
    context: Context,
    key: String,
    value: T,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Presence {
    Unknown,
    Present,
    Absent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Compatibility {
    Unknown,
    Compatible,
    Incompatible,
}
#[derive(Clone, Copy)]
struct AppFact {
    presence: Presence,
    compatibility: Compatibility,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PackageAvailability {
    UnavailableDeclared,
    UnverifiedLocalDeclaration,
    ReviewedLocalAvailabilityDeclared,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Absent,
    Occupied,
}

#[derive(Clone)]
struct Entry {
    id: String,
    kind: Kind,
    capture: CaptureInput,
    app: Option<Observation<AppFact>>,
    package: Option<Observation<PackageAvailability>>,
    destination: Option<Observation<Slot>>,
}

struct PlanInput {
    selected: Vec<String>,
    entries: Vec<Entry>,
    current: Option<Context>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ErrorCode {
    NoSelection,
    TooManyRows,
    InvalidContext,
    NoncanonicalSelectionId,
    DuplicateSelectionId,
    NoncanonicalRowId,
    DuplicateRowId,
    UnselectedRow,
    MissingSelectedRow,
    UnsupportedKind,
    NotCapturedClaimsBytes,
    MissingOrInvalidDigest,
    DeclaredLengthOutOfBound,
    EmptyProfile,
    CandidateBytesUnavailable,
    LengthMismatch,
    AggregateLimit,
    DigestMismatch,
    MissingProfileManifest,
    ProfileProvenanceMismatch,
    ProfileManifestMismatch,
    DataProfileConflict,
}
#[derive(Debug, PartialEq, Eq)]
struct PlanError {
    code: ErrorCode,
    id: Option<String>,
}
fn error(code: ErrorCode, id: Option<&str>) -> PlanError {
    PlanError {
        code,
        id: id.map(str::to_owned),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeclaredProvenance {
    Data,
    Profile(ProfileProvenance),
}

#[derive(Debug, PartialEq, Eq)]
enum CaptureReceipt {
    NotCaptured,
    DigestMatchedOpaqueBytes {
        length: u64,
        digest: String,
        provenance: DeclaredProvenance,
        content: ProfileContentEvidence,
        profile_disposition: Option<ProfileImportDisposition>,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BindingIssue {
    Unknown,
    UnknownContext,
    Unbound,
    Stale,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetApp {
    NotAppSpecific,
    SyntheticOnly,
    Review(BindingIssue),
    PresentDeclared,
    AbsentDeclared,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetCompatibility {
    NotAssessed,
    Unverified,
    CompatibleDeclared,
    IncompatibleDeclared,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OfflinePackage {
    NotAppSpecific,
    SyntheticOnly,
    Review(BindingIssue),
    Availability(PackageAvailability),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destination {
    NotAssessed,
    Review(BindingIssue),
    AbsentDeclared,
    OccupiedDeclared,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NextReview {
    CaptureRequiredNoOperation,
    ReviewDestination,
    ReviewCollisionNeverOverwrite,
    ReviewManualDestinationNoWrite,
    SyntheticNoImport,
    ReviewCurrentTargetApp,
    ReviewCompatibility,
    BlockedCompatibility,
    ReviewContentThenUserImportNotPerformed,
    BlockedOfflinePackageUnavailable,
    ReviewOfflinePackageAvailability,
    ReviewLocalPackageBeforeUserReinstall,
    UserReinstallThenRecheckCompatibilityAndImport,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    NotPerformed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Publication {
    NotEstablished,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verification {
    NotVerified,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Measurement {
    NotMeasured,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReviewOnly {
    NoOperations,
}

#[derive(Debug, PartialEq, Eq)]
struct RowReceipt {
    id: String,
    kind: Kind,
    capture: CaptureReceipt,
    target_app: TargetApp,
    compatibility: TargetCompatibility,
    offline_package: OfflinePackage,
    destination: Destination,
    next: NextReview,
    content_review_required: bool,
    archive_publication: Publication,
    transport: Operation,
    destination_write: Operation,
    binary_transfer: Operation,
    program_installation: ProgramInstallationEvidence,
    program_activation: ProgramActivationEvidence,
    license: Verification,
    profile_import: Operation,
}
#[derive(Debug, PartialEq, Eq)]
struct PlanReceipt {
    disposition: ReviewOnly,
    rows: Vec<RowReceipt>,
    selected_count: usize,
    captured_count: usize,
    opaque_bytes: u64,
    archive_authentication: Publication,
    destination_verified_bytes: Measurement,
}
fn valid_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_lowercase()
        && bytes.iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(*byte, b'_' | b'-')
        })
}
fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
fn within_remaining(total: u64, next: u64) -> bool {
    total.checked_add(next).is_some_and(|sum| sum <= MAX_TOTAL)
}
fn binding<'a, T>(
    observation: Option<&'a Observation<T>>,
    current: Option<&Context>,
    key: &str,
) -> Result<&'a T, BindingIssue> {
    let observation = observation.ok_or(BindingIssue::Unknown)?;
    let current = current.ok_or(BindingIssue::UnknownContext)?;
    if observation.context.target != current.target || observation.key != key {
        return Err(BindingIssue::Unbound);
    }
    if observation.context.epoch != current.epoch {
        return Err(BindingIssue::Stale);
    }
    Ok(&observation.value)
}

fn validate(input: &PlanInput) -> Result<PlanReceipt, PlanError> {
    if input.selected.is_empty() {
        return Err(error(ErrorCode::NoSelection, None));
    }
    if input.selected.len() > MAX_ROWS || input.entries.len() > MAX_ROWS {
        return Err(error(ErrorCode::TooManyRows, None));
    }
    if input
        .current
        .as_ref()
        .is_some_and(|c| !valid_id(&c.target) || !valid_id(&c.epoch))
    {
        return Err(error(ErrorCode::InvalidContext, None));
    }
    let mut selected = BTreeSet::new();
    for id in &input.selected {
        if !valid_id(id) {
            return Err(error(ErrorCode::NoncanonicalSelectionId, None));
        }
        if !selected.insert(id.as_str()) {
            return Err(error(ErrorCode::DuplicateSelectionId, Some(id)));
        }
    }
    let mut seen = BTreeSet::new();
    let mut checked = Vec::new();
    let mut total = 0;
    // First validate every declared selection and provided opaque buffer;
    // no readiness projection or partial receipt on structural error.
    for entry in &input.entries {
        if !valid_id(&entry.id) {
            return Err(error(ErrorCode::NoncanonicalRowId, None));
        }
        let err = |code| error(code, Some(&entry.id));
        if !seen.insert(entry.id.as_str()) {
            return Err(err(ErrorCode::DuplicateRowId));
        }
        if !selected.contains(entry.id.as_str()) {
            return Err(err(ErrorCode::UnselectedRow));
        }
        if entry.kind == Kind::UnsupportedProgram {
            return Err(err(ErrorCode::UnsupportedKind));
        }
        let input_capture = &entry.capture;
        let capture = match input_capture.claim {
            CaptureClaim::NotCaptured => {
                if input_capture.length.is_some()
                    || input_capture.digest.is_some()
                    || input_capture.bytes.is_some()
                    || input_capture.profile.is_some()
                {
                    return Err(err(ErrorCode::NotCapturedClaimsBytes));
                }
                CaptureReceipt::NotCaptured
            }
            CaptureClaim::OpaqueBytes => {
                let digest = input_capture
                    .digest
                    .as_deref()
                    .filter(|d| valid_digest(d))
                    .ok_or_else(|| err(ErrorCode::MissingOrInvalidDigest))?;
                let length = input_capture
                    .length
                    .filter(|n| *n <= MAX_ENTRY)
                    .ok_or_else(|| err(ErrorCode::DeclaredLengthOutOfBound))?;
                if entry.kind != Kind::Data && length == 0 {
                    return Err(err(ErrorCode::EmptyProfile));
                }
                let bytes = input_capture
                    .bytes
                    .as_deref()
                    .ok_or_else(|| err(ErrorCode::CandidateBytesUnavailable))?;
                if bytes.len() as u64 != length {
                    return Err(err(ErrorCode::LengthMismatch));
                }
                if !within_remaining(total, length) {
                    return Err(err(ErrorCode::AggregateLimit));
                }
                if sha256_hex(bytes) != digest {
                    return Err(err(ErrorCode::DigestMismatch));
                }
                let (provenance, profile_disposition, content) = match entry.kind {
                    Kind::Data => {
                        if input_capture.profile.is_some() {
                            return Err(err(ErrorCode::DataProfileConflict));
                        }
                        (
                            DeclaredProvenance::Data,
                            None,
                            ProfileContentEvidence::OpaqueNotInspected,
                        )
                    }
                    Kind::DeclaredVsCodeProfile | Kind::SyntheticProfile => {
                        // Use existing real private-field manifest minted only by package constructor.
                        // Actual verify_candidate is called; no profile parsing or source authenticity claim.
                        let manifest = input_capture
                            .profile
                            .as_ref()
                            .ok_or_else(|| err(ErrorCode::MissingProfileManifest))?;
                        let expected = if entry.kind == Kind::DeclaredVsCodeProfile {
                            ProfileProvenance::CallerDeclaredVsCodeLocalExport
                        } else {
                            ProfileProvenance::SyntheticFixture
                        };
                        if manifest.provenance() != expected {
                            return Err(err(ErrorCode::ProfileProvenanceMismatch));
                        }
                        if manifest.logical_bytes() as u64 != length
                            || manifest.sha256() != digest
                            || manifest.verify_candidate(bytes).is_err()
                        {
                            return Err(err(ErrorCode::ProfileManifestMismatch));
                        }
                        if !manifest.requires_content_review()
                            || manifest.program_installation_evidence()
                                != ProgramInstallationEvidence::NotPerformed
                            || manifest.program_activation_evidence()
                                != ProgramActivationEvidence::NotVerified
                        {
                            return Err(err(ErrorCode::ProfileManifestMismatch));
                        }
                        (
                            DeclaredProvenance::Profile(expected),
                            Some(manifest.import_disposition()),
                            manifest.content_evidence(),
                        )
                    }
                    Kind::UnsupportedProgram => unreachable!(),
                };
                total += length;
                CaptureReceipt::DigestMatchedOpaqueBytes {
                    length,
                    digest: digest.to_owned(),
                    provenance,
                    content,
                    profile_disposition,
                }
            }
        };
        checked.push((entry, capture));
    }
    if let Some(id) = selected.difference(&seen).next() {
        return Err(error(ErrorCode::MissingSelectedRow, Some(id)));
    }
    let mut rows = Vec::new();
    for (entry, capture) in checked {
        rows.push(project_row(entry, capture, input.current.as_ref()));
    }
    let captured_count = rows
        .iter()
        .filter(|r| matches!(r.capture, CaptureReceipt::DigestMatchedOpaqueBytes { .. }))
        .count();
    Ok(PlanReceipt {
        disposition: ReviewOnly::NoOperations,
        rows,
        selected_count: selected.len(),
        captured_count,
        opaque_bytes: total,
        archive_authentication: Publication::NotEstablished,
        destination_verified_bytes: Measurement::NotMeasured,
    })
}

fn project_row(entry: &Entry, capture: CaptureReceipt, current: Option<&Context>) -> RowReceipt {
    let mut target_app = TargetApp::NotAppSpecific;
    let mut compatibility = TargetCompatibility::NotAssessed;
    let mut offline_package = OfflinePackage::NotAppSpecific;
    let mut destination = Destination::NotAssessed;
    let mut next = match entry.kind {
        Kind::Data => {
            destination = match binding(entry.destination.as_ref(), current, &entry.id) {
                Ok(Slot::Absent) => Destination::AbsentDeclared,
                Ok(Slot::Occupied) => Destination::OccupiedDeclared,
                Err(issue) => Destination::Review(issue),
            };
            match destination {
                Destination::AbsentDeclared => NextReview::ReviewManualDestinationNoWrite,
                Destination::OccupiedDeclared => NextReview::ReviewCollisionNeverOverwrite,
                _ => NextReview::ReviewDestination,
            }
        }
        Kind::SyntheticProfile => {
            target_app = TargetApp::SyntheticOnly;
            offline_package = OfflinePackage::SyntheticOnly;
            NextReview::SyntheticNoImport
        }
        Kind::DeclaredVsCodeProfile => {
            offline_package = match binding(entry.package.as_ref(), current, "vscode") {
                Ok(value) => OfflinePackage::Availability(*value),
                Err(issue) => OfflinePackage::Review(issue),
            };
            match binding(entry.app.as_ref(), current, "vscode") {
                Err(issue) => {
                    target_app = TargetApp::Review(issue);
                    NextReview::ReviewCurrentTargetApp
                }
                Ok(AppFact {
                    presence: Presence::Present,
                    compatibility: fact,
                }) => {
                    target_app = TargetApp::PresentDeclared;
                    compatibility = match fact {
                        Compatibility::Compatible => TargetCompatibility::CompatibleDeclared,
                        Compatibility::Incompatible => TargetCompatibility::IncompatibleDeclared,
                        Compatibility::Unknown => TargetCompatibility::Unverified,
                    };
                    match compatibility {
                        TargetCompatibility::CompatibleDeclared => {
                            NextReview::ReviewContentThenUserImportNotPerformed
                        }
                        TargetCompatibility::IncompatibleDeclared => {
                            NextReview::BlockedCompatibility
                        }
                        _ => NextReview::ReviewCompatibility,
                    }
                }
                Ok(AppFact {
                    presence: Presence::Absent,
                    compatibility: Compatibility::Unknown,
                }) => {
                    target_app = TargetApp::AbsentDeclared;
                    match offline_package {
                        OfflinePackage::Availability(PackageAvailability::UnavailableDeclared) => {
                            NextReview::BlockedOfflinePackageUnavailable
                        }
                        OfflinePackage::Availability(
                            PackageAvailability::UnverifiedLocalDeclaration,
                        ) => NextReview::ReviewLocalPackageBeforeUserReinstall,
                        OfflinePackage::Availability(
                            PackageAvailability::ReviewedLocalAvailabilityDeclared,
                        ) => NextReview::UserReinstallThenRecheckCompatibilityAndImport,
                        _ => NextReview::ReviewOfflinePackageAvailability,
                    }
                }
                Ok(_) => {
                    target_app = TargetApp::Review(BindingIssue::Unknown);
                    NextReview::ReviewCurrentTargetApp
                }
            }
        }
        Kind::UnsupportedProgram => unreachable!(),
    };
    if capture == CaptureReceipt::NotCaptured && entry.kind != Kind::SyntheticProfile {
        next = NextReview::CaptureRequiredNoOperation;
    }
    RowReceipt {
        id: entry.id.clone(),
        kind: entry.kind,
        capture,
        target_app,
        compatibility,
        offline_package,
        destination,
        next,
        content_review_required: true,
        archive_publication: Publication::NotEstablished,
        transport: Operation::NotPerformed,
        destination_write: Operation::NotPerformed,
        binary_transfer: Operation::NotPerformed,
        program_installation: ProgramInstallationEvidence::NotPerformed,
        program_activation: ProgramActivationEvidence::NotVerified,
        license: Verification::NotVerified,
        profile_import: Operation::NotPerformed,
    }
}

fn context() -> Context {
    Context {
        target: "receiver-a".into(),
        epoch: "review-001".into(),
    }
}
fn observation<T>(key: &str, value: T) -> Observation<T> {
    Observation {
        context: context(),
        key: key.into(),
        value,
    }
}
fn app_fact(presence: Presence, compatibility: Compatibility) -> Observation<AppFact> {
    observation(
        "vscode",
        AppFact {
            presence,
            compatibility,
        },
    )
}
fn manifest(bytes: &[u8], provenance: ProfileProvenance) -> PortableProfileManifest {
    PortableProfilePackage::from_opaque_bytes("synthetic.code-profile", bytes.to_vec(), provenance)
        .unwrap()
        .into_parts()
        .0
}
fn data_capture(bytes: &[u8]) -> CaptureInput {
    CaptureInput {
        claim: CaptureClaim::OpaqueBytes,
        length: Some(bytes.len() as u64),
        digest: Some(sha256_hex(bytes)),
        bytes: Some(bytes.to_vec()),
        profile: None,
    }
}
fn profile_capture(bytes: &[u8], provenance: ProfileProvenance) -> CaptureInput {
    let mut input = data_capture(bytes);
    input.profile = Some(manifest(bytes, provenance));
    input
}
fn not_captured() -> CaptureInput {
    CaptureInput {
        claim: CaptureClaim::NotCaptured,
        length: None,
        digest: None,
        bytes: None,
        profile: None,
    }
}
fn profile() -> Entry {
    Entry {
        id: "profile-a".into(),
        kind: Kind::DeclaredVsCodeProfile,
        capture: profile_capture(b"abc", ProfileProvenance::CallerDeclaredVsCodeLocalExport),
        app: Some(app_fact(Presence::Present, Compatibility::Compatible)),
        package: Some(observation(
            "vscode",
            PackageAvailability::UnavailableDeclared,
        )),
        destination: None,
    }
}
fn data() -> Entry {
    Entry {
        id: "data-a".into(),
        kind: Kind::Data,
        capture: data_capture(b"abc"),
        app: None,
        package: None,
        destination: Some(observation("data-a", Slot::Absent)),
    }
}
fn plan(entries: Vec<Entry>) -> PlanInput {
    PlanInput {
        selected: entries.iter().map(|row| row.id.clone()).collect(),
        entries,
        current: Some(context()),
    }
}
fn expect_error(input: PlanInput, code: ErrorCode, id: Option<&str>) {
    assert_eq!(validate(&input), Err(error(code, id)));
}
fn expect_review(input: PlanInput) -> PlanReceipt {
    let receipt = validate(&input).expect("pure read-only plan");
    assert_eq!(receipt.disposition, ReviewOnly::NoOperations);
    assert_eq!(receipt.archive_authentication, Publication::NotEstablished);
    assert_eq!(receipt.destination_verified_bytes, Measurement::NotMeasured);
    for row in &receipt.rows {
        assert!(valid_id(&row.id));
        assert_ne!(row.kind, Kind::UnsupportedProgram);
        assert!(row.content_review_required);
        assert_eq!(row.archive_publication, Publication::NotEstablished);
        assert_eq!(row.transport, Operation::NotPerformed);
        assert_eq!(row.destination_write, Operation::NotPerformed);
        assert_eq!(row.binary_transfer, Operation::NotPerformed);
        assert_eq!(
            row.program_installation,
            ProgramInstallationEvidence::NotPerformed
        );
        assert_eq!(
            row.program_activation,
            ProgramActivationEvidence::NotVerified
        );
        assert_eq!(row.license, Verification::NotVerified);
        assert_eq!(row.profile_import, Operation::NotPerformed);
    }
    let debug = format!("{receipt:?}");
    assert!(
        !debug.contains("synthetic.code-profile")
            && !debug.contains("payload:")
            && !debug.contains("bytes: [97")
    );
    receipt
}

#[test]
fn empty_selection() {
    let input = plan(vec![]);
    expect_error(input, ErrorCode::NoSelection, None);
}

#[test]
fn duplicate_selected() {
    let mut input = plan(vec![profile()]);
    input.selected.push("profile-a".into());
    expect_error(input, ErrorCode::DuplicateSelectionId, Some("profile-a"));
}

#[test]
fn duplicate_rows() {
    let mut input = plan(vec![profile(), profile()]);
    input.selected.pop();
    expect_error(input, ErrorCode::DuplicateRowId, Some("profile-a"));
}

#[test]
fn case_variant_id() {
    let mut row = profile();
    row.id = "Profile-A".into();
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::NoncanonicalSelectionId, None);
}

#[test]
fn unselected_extra() {
    let mut input = plan(vec![profile(), data()]);
    input.selected.pop();
    expect_error(input, ErrorCode::UnselectedRow, Some("data-a"));
}

#[test]
fn missing_selected_row() {
    let mut input = plan(vec![profile()]);
    input.selected.push("data-a".into());
    expect_error(input, ErrorCode::MissingSelectedRow, Some("data-a"));
}

#[test]
fn unsupported_installed_program() {
    let mut row = profile();
    row.kind = Kind::UnsupportedProgram;
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::UnsupportedKind, Some("profile-a"));
}

#[test]
fn noncanonical_row_id() {
    let mut input = plan(vec![profile()]);
    input.entries[0].id = "raw Path".into();
    expect_error(input, ErrorCode::NoncanonicalRowId, None);
}

#[test]
fn not_captured_claims_digest() {
    let mut row = profile();
    row.capture = not_captured();
    row.capture.digest = Some(sha256_hex(b"abc"));
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::NotCapturedClaimsBytes, Some("profile-a"));
}

#[test]
fn not_captured_claims_manifest() {
    let mut row = profile();
    row.capture = not_captured();
    row.capture.profile = Some(manifest(
        b"abc",
        ProfileProvenance::CallerDeclaredVsCodeLocalExport,
    ));
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::NotCapturedClaimsBytes, Some("profile-a"));
}

#[test]
fn missing_digest() {
    let mut row = profile();
    row.capture.digest = None;
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::MissingOrInvalidDigest, Some("profile-a"));
}

#[test]
fn empty_digest() {
    let mut row = profile();
    row.capture.digest = Some(String::new());
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::MissingOrInvalidDigest, Some("profile-a"));
}

#[test]
fn nonhex_digest() {
    let mut row = profile();
    row.capture.digest = Some("g".repeat(64));
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::MissingOrInvalidDigest, Some("profile-a"));
}

#[test]
fn digest_same_length_changed() {
    let mut row = profile();
    row.capture.bytes = Some(b"abd".to_vec());
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::DigestMismatch, Some("profile-a"));
}

#[test]
fn valid_shape_wrong_digest() {
    let mut row = profile();
    row.capture.digest = Some("0".repeat(64));
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::DigestMismatch, Some("profile-a"));
}

#[test]
fn length_truncated() {
    let mut row = profile();
    row.capture.bytes = Some(b"ab".to_vec());
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::LengthMismatch, Some("profile-a"));
}

#[test]
fn length_missing_typed_not_negative() {
    let mut row = data();
    row.capture.length = None;
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::DeclaredLengthOutOfBound, Some("data-a"));
}

#[test]
fn length_overbound_no_allocation() {
    let mut row = data();
    row.capture.length = Some(MAX_ENTRY + 1);
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::DeclaredLengthOutOfBound, Some("data-a"));
}

#[test]
fn empty_profile() {
    let mut row = profile();
    row.capture = data_capture(b"");
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::EmptyProfile, Some("profile-a"));
}

#[test]
fn capture_bytes_missing() {
    let mut row = profile();
    row.capture.bytes = None;
    let input = plan(vec![row]);
    expect_error(
        input,
        ErrorCode::CandidateBytesUnavailable,
        Some("profile-a"),
    );
}

#[test]
fn extra_bytes_length_not_byte_conversion() {
    let mut row = data();
    row.capture.bytes = Some(b"abcd".to_vec());
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::LengthMismatch, Some("data-a"));
}

#[test]
fn missing_typed_profile_manifest() {
    let mut row = profile();
    row.capture.profile = None;
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::MissingProfileManifest, Some("profile-a"));
}

#[test]
fn typed_manifest_wrong_provenance() {
    let mut row = profile();
    row.capture.profile = Some(manifest(b"abc", ProfileProvenance::SyntheticFixture));
    let input = plan(vec![row]);
    expect_error(
        input,
        ErrorCode::ProfileProvenanceMismatch,
        Some("profile-a"),
    );
}

#[test]
fn typed_manifest_wrong_length() {
    let mut row = profile();
    row.capture.profile = Some(manifest(
        b"abcd",
        ProfileProvenance::CallerDeclaredVsCodeLocalExport,
    ));
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::ProfileManifestMismatch, Some("profile-a"));
}

#[test]
fn typed_manifest_wrong_digest() {
    let mut row = profile();
    row.capture.profile = Some(manifest(
        b"abd",
        ProfileProvenance::CallerDeclaredVsCodeLocalExport,
    ));
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::ProfileManifestMismatch, Some("profile-a"));
}

#[test]
fn data_conflicting_profile_manifest() {
    let mut row = data();
    row.capture.profile = Some(manifest(
        b"abc",
        ProfileProvenance::CallerDeclaredVsCodeLocalExport,
    ));
    let input = plan(vec![row]);
    expect_error(input, ErrorCode::DataProfileConflict, Some("data-a"));
}

#[test]
fn row_limit() {
    let input = plan(
        (0..65)
            .map(|i| {
                let mut row = data();
                row.id = format!("d{i}");
                row
            })
            .collect(),
    );
    expect_error(input, ErrorCode::TooManyRows, None);
}

#[test]
fn bad_target_context() {
    let mut input = plan(vec![profile()]);
    input.current.as_mut().unwrap().target.clear();
    expect_error(input, ErrorCode::InvalidContext, None);
}

#[test]
fn aggregate_checked_arithmetic_boundaries() {
    assert!(within_remaining(MAX_TOTAL - 1, 1));
    assert!(!within_remaining(MAX_TOTAL - 1, 2));
    assert!(within_remaining(MAX_TOTAL, 0));
    assert!(!within_remaining(MAX_TOTAL, 1));
    assert!(!within_remaining(MAX_TOTAL + 1, 0));
    assert!(!within_remaining(u64::MAX, 1));
    assert!(!within_remaining(1, u64::MAX));
    assert_eq!(MAX_ENTRY, 16 * 1024 * 1024);
}

#[test]
fn profile_present_compatible() {
    let input = plan(vec![profile()]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(
        row.capture,
        CaptureReceipt::DigestMatchedOpaqueBytes {
            length: 3,
            digest: sha256_hex(b"abc"),
            provenance: DeclaredProvenance::Profile(
                ProfileProvenance::CallerDeclaredVsCodeLocalExport
            ),
            content: ProfileContentEvidence::OpaqueNotInspected,
            profile_disposition: Some(ProfileImportDisposition::RequiresUserImportAfterReview)
        }
    );
    assert_eq!(row.target_app, TargetApp::PresentDeclared);
    assert_eq!(row.compatibility, TargetCompatibility::CompatibleDeclared);
    assert_eq!(
        row.next,
        NextReview::ReviewContentThenUserImportNotPerformed
    );
    assert_eq!((receipt.captured_count, receipt.opaque_bytes), (1, 3));
}

#[test]
fn present_unknown_compat() {
    let mut p = profile();
    p.app = Some(app_fact(Presence::Present, Compatibility::Unknown));
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.next, NextReview::ReviewCompatibility);
    assert_eq!(row.compatibility, TargetCompatibility::Unverified);
}

#[test]
fn present_incompatible() {
    let mut p = profile();
    p.app = Some(app_fact(Presence::Present, Compatibility::Incompatible));
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.next, NextReview::BlockedCompatibility);
}

#[test]
fn app_unknown() {
    let mut p = profile();
    p.app = Some(app_fact(Presence::Unknown, Compatibility::Unknown));
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.target_app, TargetApp::Review(BindingIssue::Unknown));
    assert_eq!(row.next, NextReview::ReviewCurrentTargetApp);
}

#[test]
fn no_target_context() {
    let mut input = plan(vec![profile()]);
    input.current = None;
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(
        row.target_app,
        TargetApp::Review(BindingIssue::UnknownContext)
    );
    assert_eq!(row.next, NextReview::ReviewCurrentTargetApp);
}

#[test]
fn stale_app_epoch() {
    let mut p = profile();
    p.app.as_mut().unwrap().context.epoch = "review-old".into();
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.target_app, TargetApp::Review(BindingIssue::Stale));
    assert_eq!(row.compatibility, TargetCompatibility::NotAssessed);
    assert_eq!(row.next, NextReview::ReviewCurrentTargetApp);
}

#[test]
fn different_target() {
    let mut p = profile();
    p.app.as_mut().unwrap().context.target = "receiver-b".into();
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.target_app, TargetApp::Review(BindingIssue::Unbound));
    assert_eq!(row.next, NextReview::ReviewCurrentTargetApp);
}

#[test]
fn different_app() {
    let mut p = profile();
    p.app.as_mut().unwrap().key = "other-app".into();
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.target_app, TargetApp::Review(BindingIssue::Unbound));
}

#[test]
fn absent_offline_unavailable() {
    let mut p = profile();
    p.app = Some(app_fact(Presence::Absent, Compatibility::Unknown));
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.target_app, TargetApp::AbsentDeclared);
    assert_eq!(
        row.offline_package,
        OfflinePackage::Availability(PackageAvailability::UnavailableDeclared)
    );
    assert_eq!(row.next, NextReview::BlockedOfflinePackageUnavailable);
    assert_eq!(receipt.captured_count, 1);
}

#[test]
fn absent_offline_unknown() {
    let mut p = profile();
    p.app = Some(app_fact(Presence::Absent, Compatibility::Unknown));
    p.package = None;
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.next, NextReview::ReviewOfflinePackageAvailability);
}

#[test]
fn absent_package_stale() {
    let mut p = profile();
    p.app = Some(app_fact(Presence::Absent, Compatibility::Unknown));
    let mut pkg = observation(
        "vscode",
        PackageAvailability::ReviewedLocalAvailabilityDeclared,
    );
    pkg.context.epoch = "review-old".into();
    p.package = Some(pkg);
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(
        row.offline_package,
        OfflinePackage::Review(BindingIssue::Stale)
    );
    assert_eq!(row.next, NextReview::ReviewOfflinePackageAvailability);
}

#[test]
fn absent_wrong_app_package() {
    let mut p = profile();
    p.app = Some(app_fact(Presence::Absent, Compatibility::Unknown));
    p.package = Some(observation(
        "other-app",
        PackageAvailability::ReviewedLocalAvailabilityDeclared,
    ));
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(
        row.offline_package,
        OfflinePackage::Review(BindingIssue::Unbound)
    );
    assert_eq!(row.next, NextReview::ReviewOfflinePackageAvailability);
}

#[test]
fn absent_unverified_local_package() {
    let mut p = profile();
    p.app = Some(app_fact(Presence::Absent, Compatibility::Unknown));
    p.package = Some(observation(
        "vscode",
        PackageAvailability::UnverifiedLocalDeclaration,
    ));
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.next, NextReview::ReviewLocalPackageBeforeUserReinstall);
}

#[test]
fn absent_reviewed_local_availability() {
    let mut p = profile();
    p.app = Some(app_fact(Presence::Absent, Compatibility::Unknown));
    p.package = Some(observation(
        "vscode",
        PackageAvailability::ReviewedLocalAvailabilityDeclared,
    ));
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(
        row.next,
        NextReview::UserReinstallThenRecheckCompatibilityAndImport
    );
}

#[test]
fn absent_contradict_compatibility() {
    let mut p = profile();
    p.app = Some(app_fact(Presence::Absent, Compatibility::Compatible));
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.target_app, TargetApp::Review(BindingIssue::Unknown));
    assert_eq!(row.next, NextReview::ReviewCurrentTargetApp);
}

#[test]
fn synthetic_never_import() {
    let mut p = profile();
    p.kind = Kind::SyntheticProfile;
    p.capture = profile_capture(b"abc", ProfileProvenance::SyntheticFixture);
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.next, NextReview::SyntheticNoImport);
    assert_eq!(
        row.capture,
        CaptureReceipt::DigestMatchedOpaqueBytes {
            length: 3,
            digest: sha256_hex(b"abc"),
            provenance: DeclaredProvenance::Profile(ProfileProvenance::SyntheticFixture),
            content: ProfileContentEvidence::OpaqueNotInspected,
            profile_disposition: Some(ProfileImportDisposition::SyntheticOnlyNoImport)
        }
    );
}

#[test]
fn uncaptured_keep_target_separate() {
    let mut p = profile();
    p.capture = not_captured();
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!((receipt.captured_count, receipt.opaque_bytes), (0, 0));
    assert_eq!(row.next, NextReview::CaptureRequiredNoOperation);
    assert_eq!(row.target_app, TargetApp::PresentDeclared);
}

#[test]
fn zero_byte_data_valid() {
    let mut p = data();
    p.capture = data_capture(b"");
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!((receipt.captured_count, receipt.opaque_bytes), (1, 0));
    assert_eq!(row.next, NextReview::ReviewManualDestinationNoWrite);
    assert_eq!(row.target_app, TargetApp::NotAppSpecific);
}

#[test]
fn data_occupied_never_overwrite() {
    let mut p = data();
    p.destination = Some(observation("data-a", Slot::Occupied));
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.destination, Destination::OccupiedDeclared);
    assert_eq!(row.next, NextReview::ReviewCollisionNeverOverwrite);
}

#[test]
fn data_wrong_slot() {
    let mut p = data();
    p.destination = Some(observation("data-b", Slot::Absent));
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.destination, Destination::Review(BindingIssue::Unbound));
    assert_eq!(row.next, NextReview::ReviewDestination);
}

#[test]
fn data_stale() {
    let mut p = data();
    p.destination.as_mut().unwrap().context.epoch = "review-old".into();
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.destination, Destination::Review(BindingIssue::Stale));
    assert_eq!(row.next, NextReview::ReviewDestination);
}

#[test]
fn data_unknown() {
    let mut p = data();
    p.destination = None;
    let input = plan(vec![p]);
    let receipt = expect_review(input);
    let row = &receipt.rows[0];
    assert_eq!(row.destination, Destination::Review(BindingIssue::Unknown));
    assert_eq!(row.next, NextReview::ReviewDestination);
}

#[test]
fn mixed_receipt() {
    let mut p = profile();
    p.app = Some(app_fact(Presence::Absent, Compatibility::Unknown));
    let receipt = expect_review(plan(vec![data(), p]));
    assert_eq!(
        (
            receipt.selected_count,
            receipt.captured_count,
            receipt.opaque_bytes
        ),
        (2, 2, 6)
    );
    assert_eq!(
        receipt.rows[0].next,
        NextReview::ReviewManualDestinationNoWrite
    );
    assert_eq!(
        receipt.rows[1].next,
        NextReview::BlockedOfflinePackageUnavailable
    );
}
