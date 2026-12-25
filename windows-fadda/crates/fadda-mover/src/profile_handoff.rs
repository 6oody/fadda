//! In-memory handoff contract for one explicitly supported local settings-profile format.
//!
//! VS Code documents local `.code-profile` export/import in its Profiles editor:
//! https://code.visualstudio.com/docs/configure/profiles
//! This module does not implement that exporter/importer, parse its internal format, inspect
//! settings/credentials, read files, write files, install or launch programs, or verify activation.
//! A suffix and caller-declared provenance are NOT proof of an authentic/portable export.
//! Only the exact opaque byte payload can be matched to its manifest's length and SHA-256.

use fadda_core::crypto::sha256_hex;
use std::fmt;

mod sidecar;
pub use self::sidecar::{
    decode_portable_profile_sidecar, encode_portable_profile_sidecar,
    PortableProfileAppDeclaration, PortableProfileManualReinstall,
    PortableProfileSidecarDescription, PortableProfileSidecarError, PortableProfileSidecarScope,
    MAX_PORTABLE_PROFILE_SIDECAR_BYTES, PORTABLE_PROFILE_SIDECAR_VERSION,
};

/// Prototype admission limit, not a statement about the VS Code format's maximum size.
pub const MAX_PORTABLE_PROFILE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileProvenance {
    /// The caller says this is a local Profiles export. The helper cannot attest to that assertion.
    CallerDeclaredVsCodeLocalExport,
    /// Inert model bytes only. Never a recommendation to import into a real application.
    SyntheticFixture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileImportDisposition {
    RequiresUserImportAfterReview,
    SyntheticOnlyNoImport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramInstallationEvidence {
    NotPerformed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramActivationEvidence {
    NotVerified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileContentEvidence {
    /// No claim about schema validity, portable settings, account/secret absence or safe import.
    OpaqueNotInspected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfilePackageError {
    InvalidDeclaredFileName,
    EmptyPayload,
    PayloadTooLarge,
    PayloadLengthMismatch,
    PayloadDigestMismatch,
}

/// A receipt for opaque bytes, not a migration or application-installation receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortableProfileManifest {
    declared_file_name: String,
    logical_bytes: usize,
    sha256: String,
    provenance: ProfileProvenance,
}

impl PortableProfileManifest {
    // Shared private constructor for opaque owned packages and borrowed
    // sidecar verification. No file I/O, no payload copy, no provenance attestation.
    fn from_opaque_slice(
        declared_file_name: &str,
        payload: &[u8],
        provenance: ProfileProvenance,
    ) -> Result<Self, ProfilePackageError> {
        if !is_declared_profile_leaf(declared_file_name) {
            return Err(ProfilePackageError::InvalidDeclaredFileName);
        }
        validate_payload_len(payload.len())?;
        Ok(Self {
            declared_file_name: declared_file_name.to_owned(),
            logical_bytes: payload.len(),
            sha256: sha256_hex(payload),
            provenance,
        })
    }

    pub fn declared_file_name(&self) -> &str {
        &self.declared_file_name
    }

    pub fn logical_bytes(&self) -> usize {
        self.logical_bytes
    }

    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    pub fn provenance(&self) -> ProfileProvenance {
        self.provenance
    }

    pub fn import_disposition(&self) -> ProfileImportDisposition {
        match self.provenance {
            ProfileProvenance::CallerDeclaredVsCodeLocalExport => {
                ProfileImportDisposition::RequiresUserImportAfterReview
            }
            ProfileProvenance::SyntheticFixture => ProfileImportDisposition::SyntheticOnlyNoImport,
        }
    }

    pub fn requires_user_import(&self) -> bool {
        self.import_disposition() == ProfileImportDisposition::RequiresUserImportAfterReview
    }

    pub fn content_evidence(&self) -> ProfileContentEvidence {
        ProfileContentEvidence::OpaqueNotInspected
    }

    pub fn requires_content_review(&self) -> bool {
        true
    }

    pub fn program_installation_evidence(&self) -> ProgramInstallationEvidence {
        ProgramInstallationEvidence::NotPerformed
    }

    pub fn program_activation_evidence(&self) -> ProgramActivationEvidence {
        ProgramActivationEvidence::NotVerified
    }

    /// Compare candidate bytes to this receipt. Success does not validate VS Code's
    /// profile structure, authenticate provenance, or apply settings to an application.
    pub fn verify_candidate(&self, candidate: &[u8]) -> Result<(), ProfilePackageError> {
        if candidate.len() != self.logical_bytes {
            return Err(ProfilePackageError::PayloadLengthMismatch);
        }
        if sha256_hex(candidate) != self.sha256 {
            return Err(ProfilePackageError::PayloadDigestMismatch);
        }
        Ok(())
    }
}

/// Owns original, unmodified bytes in memory. No file path or I/O authority is carried.
pub struct PortableProfilePackage {
    manifest: PortableProfileManifest,
    payload: Vec<u8>,
}

// Do not put opaque payload contents (which have NOT been inspected) into diagnostics.
impl fmt::Debug for PortableProfilePackage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PortableProfilePackage")
            .field("logical_bytes", &self.manifest.logical_bytes)
            .field("provenance", &self.manifest.provenance)
            .finish_non_exhaustive()
    }
}

impl PortableProfilePackage {
    pub fn from_opaque_bytes(
        declared_file_name: &str,
        payload: Vec<u8>,
        provenance: ProfileProvenance,
    ) -> Result<Self, ProfilePackageError> {
        let manifest =
            PortableProfileManifest::from_opaque_slice(declared_file_name, &payload, provenance)?;
        Ok(Self { manifest, payload })
    }

    pub fn manifest(&self) -> &PortableProfileManifest {
        &self.manifest
    }

    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    /// Hand off manifest and exact bytes without interpreting or writing them.
    pub fn into_parts(self) -> (PortableProfileManifest, Vec<u8>) {
        (self.manifest, self.payload)
    }
}

fn validate_payload_len(len: usize) -> Result<(), ProfilePackageError> {
    if len == 0 {
        Err(ProfilePackageError::EmptyPayload)
    } else if len > MAX_PORTABLE_PROFILE_BYTES {
        Err(ProfilePackageError::PayloadTooLarge)
    } else {
        Ok(())
    }
}

// Only a declared leaf with the documented suffix is accepted. This is not a
// complete Windows name/volume safety validator and must never authorize a write.
fn is_declared_profile_leaf(name: &str) -> bool {
    if name.encode_utf16().count() > 255
        || name.chars().any(|ch| {
            ch.is_control()
                || matches!(ch, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'
                    | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return false;
    }
    name.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.trim().is_empty()
            && stem != "."
            && stem != ".."
            && ext.eq_ignore_ascii_case("code-profile")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_profile_package_preserves_exact_bytes_and_digest() {
        // Arbitrary synthetic bytes, including BOM/CRLF and a non-UTF8 byte.
        // These are intentionally not an authentic VS Code profile.
        let raw = b"\xef\xbb\xbf{\"fixture\":true}\r\n\xff".to_vec();
        let package = PortableProfilePackage::from_opaque_bytes(
            "ملف-تجريبي.code-profile",
            raw.clone(),
            ProfileProvenance::SyntheticFixture,
        )
        .unwrap();
        assert_eq!(package.payload(), raw.as_slice());
        assert_eq!(
            package.manifest().declared_file_name(),
            "ملف-تجريبي.code-profile"
        );
        assert_eq!(package.manifest().logical_bytes(), raw.len());
        let (receipt, transferred) = package.into_parts();
        assert_eq!(transferred, raw);
        assert_eq!(receipt.verify_candidate(&transferred), Ok(()));
        // SHA-256 known vector (arbitrary bytes, not profile-format validation).
        let check = PortableProfilePackage::from_opaque_bytes(
            "digest.code-profile",
            b"abc".to_vec(),
            ProfileProvenance::SyntheticFixture,
        )
        .unwrap();
        assert_eq!(
            check.manifest().sha256(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn profile_candidate_digest_rejects_same_length_change_and_truncation() {
        let package = PortableProfilePackage::from_opaque_bytes(
            "sample.code-profile",
            b"abc".to_vec(),
            ProfileProvenance::SyntheticFixture,
        )
        .unwrap();
        let (receipt, original) = package.into_parts();
        assert_eq!(receipt.verify_candidate(&original), Ok(()));
        assert_eq!(
            receipt.verify_candidate(b"abd"),
            Err(ProfilePackageError::PayloadDigestMismatch)
        );
        assert_eq!(
            receipt.verify_candidate(b"ab"),
            Err(ProfilePackageError::PayloadLengthMismatch)
        );
        assert_eq!(
            receipt.verify_candidate(b"abcd"),
            Err(ProfilePackageError::PayloadLengthMismatch)
        );
    }

    #[test]
    fn declared_export_still_requires_user_import_without_installation_or_activation_claim() {
        // Simulate a caller's declaration, not an observed authentic export.
        let package = PortableProfilePackage::from_opaque_bytes(
            "declared.CODE-PROFILE",
            b"opaque mock bytes".to_vec(),
            ProfileProvenance::CallerDeclaredVsCodeLocalExport,
        )
        .unwrap();
        let receipt = package.manifest();
        assert_eq!(
            receipt.provenance(),
            ProfileProvenance::CallerDeclaredVsCodeLocalExport
        );
        assert_eq!(
            receipt.import_disposition(),
            ProfileImportDisposition::RequiresUserImportAfterReview
        );
        assert!(receipt.requires_user_import());
        assert!(receipt.requires_content_review());
        assert_eq!(
            receipt.content_evidence(),
            ProfileContentEvidence::OpaqueNotInspected
        );
        assert_eq!(
            receipt.program_installation_evidence(),
            ProgramInstallationEvidence::NotPerformed
        );
        assert_eq!(
            receipt.program_activation_evidence(),
            ProgramActivationEvidence::NotVerified
        );
    }

    #[test]
    fn synthetic_profile_fixture_is_not_an_import_recommendation() {
        let package = PortableProfilePackage::from_opaque_bytes(
            "fixture.code-profile",
            vec![0],
            ProfileProvenance::SyntheticFixture,
        )
        .unwrap();
        let receipt = package.manifest();
        assert_eq!(receipt.provenance(), ProfileProvenance::SyntheticFixture);
        assert_eq!(
            receipt.import_disposition(),
            ProfileImportDisposition::SyntheticOnlyNoImport
        );
        assert!(!receipt.requires_user_import());
        assert!(receipt.requires_content_review());
        assert_eq!(
            receipt.content_evidence(),
            ProfileContentEvidence::OpaqueNotInspected
        );
        assert_eq!(
            receipt.program_installation_evidence(),
            ProgramInstallationEvidence::NotPerformed
        );
        assert_eq!(
            receipt.program_activation_evidence(),
            ProgramActivationEvidence::NotVerified
        );
    }

    #[test]
    fn rejects_missing_wrong_or_path_like_declared_profile_leaf() {
        for name in [
            "",
            ".code-profile",
            " .code-profile",
            "profile.json",
            "folder/profile.code-profile",
            r"C:\fixture.code-profile",
            "name\0.code-profile",
            "x\u{202e}.code-profile",
            "profile.code-profile.exe",
        ] {
            assert_eq!(
                PortableProfilePackage::from_opaque_bytes(
                    name,
                    vec![1],
                    ProfileProvenance::SyntheticFixture,
                )
                .unwrap_err(),
                ProfilePackageError::InvalidDeclaredFileName,
                "{name:?}"
            );
        }
        let overlong = format!("{}.code-profile", "x".repeat(256));
        assert_eq!(
            PortableProfilePackage::from_opaque_bytes(
                &overlong,
                vec![1],
                ProfileProvenance::SyntheticFixture,
            )
            .unwrap_err(),
            ProfilePackageError::InvalidDeclaredFileName
        );
    }

    #[test]
    fn portable_profile_payload_admission_has_explicit_length_bound() {
        assert_eq!(
            PortableProfilePackage::from_opaque_bytes(
                "empty.code-profile",
                vec![],
                ProfileProvenance::SyntheticFixture,
            )
            .unwrap_err(),
            ProfilePackageError::EmptyPayload
        );
        // Arithmetic boundary only; don't allocate a large fixture.
        assert_eq!(validate_payload_len(1), Ok(()));
        assert_eq!(validate_payload_len(MAX_PORTABLE_PROFILE_BYTES), Ok(()));
        assert_eq!(
            validate_payload_len(MAX_PORTABLE_PROFILE_BYTES + 1),
            Err(ProfilePackageError::PayloadTooLarge)
        );
    }

    #[test]
    fn opaque_profile_package_debug_does_not_print_payload_or_name() {
        let package = PortableProfilePackage::from_opaque_bytes(
            "synthetic-name.code-profile",
            b"synthetic-byte-marker".to_vec(),
            ProfileProvenance::SyntheticFixture,
        )
        .unwrap();
        let rendered = format!("{package:?}");
        assert!(!rendered.contains("synthetic-byte-marker"));
        assert!(!rendered.contains("synthetic-name"));
        assert!(!rendered.contains("payload:"));
    }
}
