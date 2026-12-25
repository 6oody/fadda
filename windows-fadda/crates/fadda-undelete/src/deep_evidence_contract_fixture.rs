//! Pure test-only evidence-contract candidate. It deliberately does not change
//! production Deep report, save admission, public types, UI, CLI or I/O.
//! The model calls the real private detector and PNG boundary parser, rather
//! than inferring a container proof from a file extension or public row.

mod mint {
    use std::num::NonZeroU64;

    // Private proof token: created only after the actual bounded PNG parser
    // succeeds. In production this would be returned by the parser itself, so
    // the detector would not repeat parsing as this test-only parity model does.
    struct PngBoundaryProof(NonZeroU64);

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum BoundaryKind {
        SignatureEstimate,
        PngChunksAndCrc,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum DecodeEvidence {
        NotAttempted,
        // Future decoded/failed/budget/unsupported states require an actual
        // separately reviewed decoder; no such state is minted here.
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum OriginalIdentity {
        Unknown,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum ReviewDisposition {
        ReviewOnly,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum ReviewIntent {
        Review,
        ExplicitFragmentExport,
        RecoverOriginal,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum IntentResolution {
        ReviewOnly,
        NeedsSeparateFragmentExportAuthority,
        RefuseUnknownOriginal,
    }

    // Data-only projection, not a write or export permission. The legacy
    // four-field CLI stays unchanged; this proposes a separate versioned shape.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct ReviewEvidenceV1 {
        pub(super) schema_version: u16,
        pub(super) extension: &'static str,
        pub(super) span_bytes: u64,
        pub(super) boundary: BoundaryKind,
        pub(super) decode: DecodeEvidence,
        pub(super) original: OriginalIdentity,
        pub(super) disposition: ReviewDisposition,
    }

    // No public fields, From<DeletedFileEntry>, from-extension constructor or
    // conversion from user-supplied/serialized ReviewEvidenceV1. Only inspect()
    // below can mint this private evidence from actual bounded input checks.
    pub(super) struct DetectorEvidence {
        extension: &'static str,
        span: NonZeroU64,
        boundary: BoundaryKind,
    }

    fn prove_png(cluster: &[u8], cap: u64) -> Option<PngBoundaryProof> {
        let end = super::super::png_container_boundary(cluster, cap)?;
        Some(PngBoundaryProof(NonZeroU64::new(end)?))
    }

    pub(super) fn inspect(cluster: &[u8], cap: u64) -> Option<DetectorEvidence> {
        let actual = super::super::detect_cluster_signature(cluster, cap)?;
        let span = NonZeroU64::new(actual.estimated_size)?;
        if span.get() > cap || span.get() > u64::try_from(cluster.len()).ok()? {
            return None;
        }

        if cluster.starts_with(super::super::PNG_SIGNATURE) {
            // Typed proof is minted from the structural parser, not "png" in
            // a caller-controlled filename or an estimated span.
            let PngBoundaryProof(verified_end) = prove_png(cluster, cap)?;
            if actual.ext != "png" || span != verified_end {
                return None;
            }
            Some(DetectorEvidence {
                extension: actual.ext,
                span: verified_end,
                boundary: BoundaryKind::PngChunksAndCrc,
            })
        } else if actual.ext == "png" {
            // Do not accidentally upgrade a generic signature to a structural
            // PNG proof if the generic detector gains another branch later.
            None
        } else {
            Some(DetectorEvidence {
                extension: actual.ext,
                span,
                boundary: BoundaryKind::SignatureEstimate,
            })
        }
    }

    impl DetectorEvidence {
        pub(super) fn project(&self) -> ReviewEvidenceV1 {
            ReviewEvidenceV1 {
                schema_version: 1,
                extension: self.extension,
                span_bytes: self.span.get(),
                boundary: self.boundary,
                decode: DecodeEvidence::NotAttempted,
                original: OriginalIdentity::Unknown,
                disposition: ReviewDisposition::ReviewOnly,
            }
        }

        pub(super) fn resolve_intent(&self, intent: ReviewIntent) -> IntentResolution {
            // There is no write capability in this model. A fragment export
            // must later obtain separate explicit, source-scoped authority;
            // the typed evidence cannot authorize original-file recovery.
            match intent {
                ReviewIntent::Review => IntentResolution::ReviewOnly,
                ReviewIntent::ExplicitFragmentExport => {
                    IntentResolution::NeedsSeparateFragmentExportAuthority
                }
                ReviewIntent::RecoverOriginal => IntentResolution::RefuseUnknownOriginal,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::mint::*;
    use crate::{DeletedFileEntry, PayloadLocation, Recoverability, ScanSource};

    const PLAIN: &str = concat!(
        "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000f494441547801010400fbff",
        "0011223300ae0067783b2eaa0000000049454e44ae426082",
    );
    const EMBEDDED: &str = concat!(
        "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000001874455874436f6d6d656e74",
        "0049454e442d696e736964652d64617461be0567ad0000000f494441547801010400fbff0011223300ae0067783b2eaa",
        "0000000049454e44ae426082",
    );
    const SPLIT: &str = concat!(
        "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000449444154780101045b1cf0",
        "1b0000000b4944415400fbff0011223300ae0067a0b630e70000000049454e44ae426082",
    );
    const NATIVE_KNOWN: &str = concat!(
        "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de000006c874455874436f6d6d656e74",
        "0049454e442d696e736964652d6461746151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151515151",
        "51e72550170000000f494441547801010400fbff0011223300ae0067783b2eaa0000000049454e44ae426082",
    );
    const BAD_ZLIB: &str = concat!(
        "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de000000044944415478010000456a05",
        "430000000049454e44ae426082",
    );
    const FAKE_IEND: &str = "89504e470d0a1a0a0000000049454e44ae426082";
    const BAD_CRC: &str = concat!(
        "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000f494441547801010400fbff",
        "0011223300ae0067783b2eaa0000000049454e44ae426083",
    );

    fn bytes(hex: &str) -> Vec<u8> {
        assert_eq!(hex.len() % 2, 0);
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("fixed synthetic hex"))
            .collect()
    }

    fn cluster(hex: &str) -> Vec<u8> {
        let mut value = bytes(hex);
        assert!(value.len() <= 4096);
        value.resize(4096, 0x8d);
        value
    }

    fn require_not_decoded_or_original(projected: ReviewEvidenceV1) {
        assert_eq!(projected.schema_version, 1);
        assert_eq!(projected.decode, DecodeEvidence::NotAttempted);
        assert_eq!(projected.original, OriginalIdentity::Unknown);
        assert_eq!(projected.disposition, ReviewDisposition::ReviewOnly);
    }

    #[test]
    fn deep_evidence_real_png_boundary_not_decode_or_original() {
        for (hex, expected) in [
            (PLAIN, 72),
            (EMBEDDED, 108),
            (SPLIT, 84),
            (NATIVE_KNOWN, 1820),
        ] {
            let input = cluster(hex);
            let actual = crate::detect_cluster_signature(&input, 4096).unwrap();
            let evidence = inspect(&input, 4096).expect("exact real boundary");
            let projected = evidence.project();
            assert_eq!(actual.ext, "png");
            assert_eq!(actual.estimated_size, expected);
            assert_eq!(projected.extension, actual.ext);
            assert_eq!(projected.span_bytes, actual.estimated_size);
            assert_eq!(projected.boundary, BoundaryKind::PngChunksAndCrc);
            require_not_decoded_or_original(projected);
        }
    }

    #[test]
    fn deep_evidence_crc_valid_invalid_zlib_never_mints_decode_proof() {
        let input = cluster(BAD_ZLIB);
        let actual = crate::detect_cluster_signature(&input, 4096).unwrap();
        assert_eq!(actual.estimated_size, 61);
        let evidence = inspect(&input, 4096).expect("structurally bounded, not decoded");
        let projected = evidence.project();
        assert_eq!(projected.boundary, BoundaryKind::PngChunksAndCrc);
        assert_eq!(projected.span_bytes, 61);
        require_not_decoded_or_original(projected);
        assert_eq!(
            evidence.resolve_intent(ReviewIntent::RecoverOriginal),
            IntentResolution::RefuseUnknownOriginal
        );
        assert_eq!(
            evidence.resolve_intent(ReviewIntent::ExplicitFragmentExport),
            IntentResolution::NeedsSeparateFragmentExportAuthority
        );
    }

    #[test]
    fn deep_evidence_malformed_png_refuses_without_extension_fallback() {
        for input in [
            cluster(FAKE_IEND),
            cluster(BAD_CRC),
            cluster("89504e470d0a1a0a"),
        ] {
            assert!(crate::detect_cluster_signature(&input, 4096).is_none());
            assert!(inspect(&input, 4096).is_none());
        }
        let input = cluster(PLAIN);
        for cap in [0, 7, 71] {
            assert!(crate::detect_cluster_signature(&input, cap).is_none());
            assert!(inspect(&input, cap).is_none());
        }
        assert!(inspect(&bytes(EMBEDDED)[..107], 4096).is_none());
    }

    #[test]
    fn deep_evidence_other_signatures_are_only_estimates() {
        // These are inert illustrative signature bytes, not valid decoded files.
        let mut pdf = b"%PDF-1.7\nsynthetic signature only\n%%EOF".to_vec();
        pdf.resize(4096, 0x8d);
        let mut jpg = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 1, 2, 3, 0xff, 0xd9];
        jpg.resize(4096, 0x8d);
        for (input, extension) in [(pdf, "pdf"), (jpg, "jpg")] {
            let actual = crate::detect_cluster_signature(&input, 4096).unwrap();
            let evidence = inspect(&input, 4096).unwrap();
            let projected = evidence.project();
            assert_eq!(projected.extension, extension);
            assert_eq!(projected.span_bytes, actual.estimated_size);
            assert_eq!(projected.boundary, BoundaryKind::SignatureEstimate);
            require_not_decoded_or_original(projected);
            assert!(inspect(&input, 0).is_none());
        }
    }

    #[test]
    fn deep_evidence_public_row_claims_do_not_mint_boundary_proof() {
        // A freely constructible public legacy row is not an authority or an
        // evidence token. There is intentionally no constructor taking it.
        let fabricated = DeletedFileEntry {
            id: "fabricated-carve".into(),
            source_drive: "X".into(),
            mft_record: None,
            name: "invented.png".into(),
            original_path: Some("invented/original.png".into()),
            extension: "png".into(),
            category: "image".into(),
            size_bytes: 1820,
            modified_unix_secs: 0,
            scan_source: ScanSource::DeepCarve,
            recoverability: Recoverability::Recoverable,
            total_clusters: 1,
            overwritten_clusters: 0,
            note_ar: "invented decoded and original".into(),
            payload: PayloadLocation::CarvedSpan {
                cluster_offset: 7,
                byte_length: 1820,
            },
        };
        assert_eq!(fabricated.extension, "png");
        assert_eq!(fabricated.recoverability, Recoverability::Recoverable);
        assert!(fabricated.original_path.is_some());
        // Invalid bytes still do not mint evidence despite the above claims.
        assert!(inspect(&cluster(FAKE_IEND), 4096).is_none());
        let mut other = b"%PDF-1.7\nnot an original-file proof\n%%EOF".to_vec();
        other.resize(4096, 0x8d);
        let actual = inspect(&other, 4096).unwrap().project();
        assert_eq!(actual.extension, "pdf");
        assert_eq!(actual.boundary, BoundaryKind::SignatureEstimate);
        require_not_decoded_or_original(actual);
    }

    #[test]
    fn deep_evidence_versioned_projection_and_intent_are_separate() {
        let input = cluster(EMBEDDED);
        let evidence = inspect(&input, 4096).unwrap();
        let projection = evidence.project();
        assert_eq!(projection.schema_version, 1);
        assert_eq!(projection.extension, "png");
        assert_eq!(projection.span_bytes, 108);
        assert_eq!(projection.boundary, BoundaryKind::PngChunksAndCrc);
        require_not_decoded_or_original(projection);
        // Display projection is data only and not an argument to any authority
        // method. Intent resolution on the detector token remains review-only
        // or requiring separate authority, never actual write admission.
        assert_eq!(
            evidence.resolve_intent(ReviewIntent::Review),
            IntentResolution::ReviewOnly
        );
        assert_eq!(
            evidence.resolve_intent(ReviewIntent::ExplicitFragmentExport),
            IntentResolution::NeedsSeparateFragmentExportAuthority
        );
        assert_eq!(
            evidence.resolve_intent(ReviewIntent::RecoverOriginal),
            IntentResolution::RefuseUnknownOriginal
        );
        // Model of the legacy four-field row, from the actual detector result.
        // The production CLI source is deliberately not edited by this test.
        let actual = crate::detect_cluster_signature(&input, 4096).unwrap();
        let legacy = format!(
            "  {} | {} | {} bytes | {}",
            "carve-X-7", actual.ext, actual.estimated_size, "carved_cluster_00000007.png"
        );
        assert_eq!(
            legacy,
            "  carve-X-7 | png | 108 bytes | carved_cluster_00000007.png"
        );
        assert_eq!(legacy.split(" | ").count(), 4);
    }
}
