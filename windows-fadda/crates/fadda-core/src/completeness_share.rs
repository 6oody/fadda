//! Bounded, canonical-current-writer diagnostic projection.
//!
//! This module performs no I/O. A future caller must bind the selected report
//! role to a reviewed existing local file and provide an already bounded read.
//! No CLI entry point, automatic export, or network operation is enabled here.

use crate::ScanCompletenessReport;

/// The maximum accepted serialized report size. This is an admission limit,
/// not a claim that every report produced by the writer fits within it.
pub const MAX_CANONICAL_REPORT_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletenessReportRole {
    LastCold,
    LastScan,
}

impl CompletenessReportRole {
    fn label(self) -> &'static str {
        match self {
            Self::LastCold => "last_cold",
            Self::LastScan => "last_scan",
        }
    }
}

fn unavailable(role: CompletenessReportRole) -> String {
    format!(
        "{{\"schema_version\":1,\"kind\":\"{}\",\"report_state\":\"unavailable_or_invalid\"}}\n",
        role.label()
    )
}

fn filesystem_token(value: &str) -> &'static str {
    if value.eq_ignore_ascii_case("NTFS") {
        "\"NTFS\""
    } else if value.eq_ignore_ascii_case("FAT32") {
        "\"FAT32\""
    } else if value.eq_ignore_ascii_case("exFAT") {
        "\"exFAT\""
    } else if value.eq_ignore_ascii_case("ReFS") {
        "\"ReFS\""
    } else {
        "null"
    }
}

fn sampling_token(value: &str) -> &'static str {
    match value {
        "FSCTL_GET_NTFS_VOLUME_DATA" => "\"FSCTL_GET_NTFS_VOLUME_DATA\"",
        "GetDiskFreeSpaceExW" => "\"GetDiskFreeSpaceExW\"",
        "unavailable" => "\"unavailable\"",
        _ => "null",
    }
}

/// Project only a record that is a byte-for-byte fixed point of the current
/// completeness writer and reader. The legacy reader alone is permissive:
/// it accepts missing/defaulted fields and token prefixes. The equality
/// guard is mandatory and deliberately rejects even valid reformatted JSON.
///
/// None, malformed/noncanonical, non-UTF-8 and oversized input all produce
/// the same bounded status for a role; there is no raw-data fallback.
/// This is not a general JSON validator, authentication of the input, or
/// proof that the measured counts are accurate. Aggregate values can still
/// be sensitive. A caller must preview the projection before any sharing.
pub fn project_canonical_completeness(role: CompletenessReportRole, raw: Option<&[u8]>) -> String {
    let Some(raw) = raw.filter(|bytes| bytes.len() <= MAX_CANONICAL_REPORT_BYTES) else {
        return unavailable(role);
    };
    let Ok(text) = std::str::from_utf8(raw) else {
        return unavailable(role);
    };
    let Some(report) = ScanCompletenessReport::from_json(text) else {
        return unavailable(role);
    };
    // Regeneration is private, in memory only. Do not print or return it.
    if report.to_json().as_bytes() != raw {
        return unavailable(role);
    }

    // Exactly these keys; strings are reconstructed from checked enums or
    // fixed tokens, never copied from arbitrary input. Canonical input has
    // both explicit numeric counters; a nullable walk count stays nullable.
    let walk_errors = report
        .walk_directory_iteration_errors
        .map_or_else(|| "null".into(), |count| count.to_string());
    format!(
        concat!(
            "{{\"schema_version\":1,\"kind\":\"{}\",\"report_state\":\"available\",",
            "\"scan_mode\":\"{}\",\"base_index_mode\":\"{}\",",
            "\"filesystem\":{},\"sampling_method\":{},",
            "\"fallback_detail_present\":{},\"indexed_files\":{},",
            "\"indexed_logical_bytes\":{},\"walk_iteration_errors\":{}}}\n"
        ),
        role.label(),
        report.scan_mode.as_str(),
        report.base_index_mode.as_str(),
        filesystem_token(&report.filesystem_type),
        sampling_token(&report.volume_sampling_method),
        report.mft_fallback_reason.is_some(),
        report.indexed_files,
        report.indexed_logical_bytes,
        walk_errors
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NtfsMetadataBreakdown, ScanMode};

    // Every field of the actual R39 report is exercised; no filesystem,
    // environment variable, persisted report, or real path is accessed.
    fn fixture() -> ScanCompletenessReport {
        ScanCompletenessReport {
            scan_mode: ScanMode::WalkFallback,
            base_index_mode: ScanMode::MftDirect,
            filesystem_type: "exFAT".into(),
            target_root: "X:\\ACCOUNT_SENTINEL\\PROJECT_SENTINEL\\عربي😀".into(),
            mft_fallback_reason: Some(
                "ERROR_SENTINEL STORAGE_SENTINEL \"indexed_files\": 999\\\n\r\t\u{0001}😀".into(),
            ),
            timestamp_unix: 987654321,
            index_schema_version: 3,
            index_db_bytes: 4,
            indexed_dirs: 5,
            indexed_files: 6,
            indexed_logical_bytes: 7,
            indexed_allocated_bytes: 8,
            mft_total_records: 9,
            mft_records_read: 10,
            mft_in_use_records: 11,
            mft_unused_records: 12,
            mft_extension_records: 13,
            mft_corrupt_or_bad_usa_records: 14,
            mft_wof_files_indexed: 15,
            volume_sampling_method: "GetDiskFreeSpaceExW".into(),
            volume_total_bytes: 1600,
            volume_used_bytes: 17,
            volume_free_bytes: 1583,
            ntfs_reserved_bytes: 19,
            os_available_free_bytes: 20,
            scan_time_volume_used_bytes: 21,
            scan_time_volume_free_bytes: 22,
            reconcile_time_volume_used_bytes: 23,
            reconcile_time_volume_free_bytes: 24,
            volume_baseline_drift_bytes: -25,
            volume_baseline_moved: true,
            ntfs_metadata_files: 26,
            ntfs_metadata: NtfsMetadataBreakdown {
                mft_bytes: 27,
                mft_mirr_bytes: 28,
                logfile_bytes: 29,
                bitmap_bytes: 30,
                secure_bytes: 31,
                extend_usnjrnl_bytes: 32,
                badclus_bytes: 33,
                other_meta_bytes: 34,
            },
            dir_index_allocation_bytes: 35,
            reparse_junctions_skipped: 36,
            cloud_placeholders_skipped: 37,
            cloud_placeholder_logical_bytes: 38,
            hardlink_extra_names_deduped: 39,
            ads_stream_count: 40,
            ads_bytes: 41,
            orphan_records_count: 42,
            orphan_records_bytes: 43,
            permission_denied_dirs: 44,
            walk_directory_iteration_errors: Some(0),
            walk_entry_metadata_errors: Some(49),
            pagefile_bytes: 45,
            hiberfil_bytes: 46,
            swapfile_bytes: 47,
            usn_records_applied: 48,
        }
    }

    fn project(role: CompletenessReportRole, report: &ScanCompletenessReport) -> String {
        let canonical = report.to_json();
        let parsed = ScanCompletenessReport::from_json(&canonical).unwrap();
        assert_eq!(parsed.to_json().as_bytes(), canonical.as_bytes());
        project_canonical_completeness(role, Some(canonical.as_bytes()))
    }

    #[test]
    fn canonical_projection_full_current_writer_roundtrip_all_modes() {
        let mut report = fixture();
        let walk = project(CompletenessReportRole::LastScan, &report);
        assert_eq!(
            walk,
            concat!(
                "{\"schema_version\":1,\"kind\":\"last_scan\",\"report_state\":\"available\",",
                "\"scan_mode\":\"WALK_FALLBACK\",\"base_index_mode\":\"MFT_DIRECT\",",
                "\"filesystem\":\"exFAT\",\"sampling_method\":\"GetDiskFreeSpaceExW\",",
                "\"fallback_detail_present\":true,\"indexed_files\":6,",
                "\"indexed_logical_bytes\":7,\"walk_iteration_errors\":0}\n"
            )
        );

        // New local receipt counter is intentionally outside the existing
        // sharing allowlist. No broader projection or export is authorized.
        assert!(!walk.contains("walk_entry_metadata_errors"));
        let canonical = report.to_json();
        let legacy = canonical.replace("  \"walk_entry_metadata_errors\": 49,\n", "");
        assert_eq!(
            project_canonical_completeness(
                CompletenessReportRole::LastScan,
                Some(legacy.as_bytes())
            ),
            unavailable(CompletenessReportRole::LastScan)
        );

        report.scan_mode = ScanMode::MftDirect;
        report.base_index_mode = ScanMode::MftDirect;
        report.filesystem_type = "NTFS".into();
        report.volume_sampling_method = "FSCTL_GET_NTFS_VOLUME_DATA".into();
        report.mft_fallback_reason = None;
        let cold = project(CompletenessReportRole::LastCold, &report);
        assert_eq!(
            cold,
            concat!(
                "{\"schema_version\":1,\"kind\":\"last_cold\",\"report_state\":\"available\",",
                "\"scan_mode\":\"MFT_DIRECT\",\"base_index_mode\":\"MFT_DIRECT\",",
                "\"filesystem\":\"NTFS\",\"sampling_method\":\"FSCTL_GET_NTFS_VOLUME_DATA\",",
                "\"fallback_detail_present\":false,\"indexed_files\":6,",
                "\"indexed_logical_bytes\":7,\"walk_iteration_errors\":null}\n"
            )
        );

        report.scan_mode = ScanMode::UsnIncremental;
        report.volume_sampling_method = "unavailable".into();
        let warm = project(CompletenessReportRole::LastScan, &report);
        assert_eq!(
            warm,
            concat!(
                "{\"schema_version\":1,\"kind\":\"last_scan\",\"report_state\":\"available\",",
                "\"scan_mode\":\"USN_INCREMENTAL\",\"base_index_mode\":\"MFT_DIRECT\",",
                "\"filesystem\":\"NTFS\",\"sampling_method\":\"unavailable\",",
                "\"fallback_detail_present\":false,\"indexed_files\":6,",
                "\"indexed_logical_bytes\":7,\"walk_iteration_errors\":null}\n"
            )
        );
    }

    #[test]
    fn canonical_projection_preserves_null_zero_and_exact_u64() {
        let mut report = fixture();
        report.indexed_files = 0;
        report.indexed_logical_bytes = 0;
        report.walk_directory_iteration_errors = None;
        report.mft_fallback_reason = None;
        report.volume_used_bytes = 0;
        let zero = project(CompletenessReportRole::LastScan, &report);
        assert!(zero.ends_with(
            "\"fallback_detail_present\":false,\"indexed_files\":0,\"indexed_logical_bytes\":0,\"walk_iteration_errors\":null}\n"
        ));

        report.indexed_files = u64::MAX;
        report.indexed_logical_bytes = u64::MAX;
        report.walk_directory_iteration_errors = Some(u64::MAX);
        report.index_schema_version = u32::MAX;
        report.timestamp_unix = u64::MAX;
        report.ntfs_metadata.mft_bytes = u64::MAX;
        report.indexed_allocated_bytes = u64::MAX;
        report.volume_used_bytes = 1;
        report.volume_baseline_drift_bytes = i64::MIN;
        report.mft_fallback_reason = Some(String::new());
        assert_eq!(report.accounted_bytes(), u64::MAX);
        assert_eq!(report.ntfs_metadata.total_bytes(), u64::MAX);
        assert_eq!(report.reconciled_gap_bytes(), i64::MIN);
        assert!(report.coverage_pct().is_finite());
        let max = project(CompletenessReportRole::LastScan, &report);
        assert!(max.ends_with(concat!(
            "\"fallback_detail_present\":true,\"indexed_files\":18446744073709551615,",
            "\"indexed_logical_bytes\":18446744073709551615,",
            "\"walk_iteration_errors\":18446744073709551615}\n"
        )));
    }

    #[test]
    fn canonical_projection_drops_private_strings_and_extra_metrics() {
        let mut report = fixture();
        report.filesystem_type = "FS_SENTINEL \u{0000} عربي😀".into();
        report.volume_sampling_method = "SAMPLE_SENTINEL \\ \"".into();
        let projected = project(CompletenessReportRole::LastScan, &report);
        assert_eq!(
            projected,
            concat!(
                "{\"schema_version\":1,\"kind\":\"last_scan\",\"report_state\":\"available\",",
                "\"scan_mode\":\"WALK_FALLBACK\",\"base_index_mode\":\"MFT_DIRECT\",",
                "\"filesystem\":null,\"sampling_method\":null,",
                "\"fallback_detail_present\":true,\"indexed_files\":6,",
                "\"indexed_logical_bytes\":7,\"walk_iteration_errors\":0}\n"
            )
        );
        for excluded in [
            "ACCOUNT_SENTINEL",
            "PROJECT_SENTINEL",
            "STORAGE_SENTINEL",
            "ERROR_SENTINEL",
            "FS_SENTINEL",
            "SAMPLE_SENTINEL",
            "987654321",
            "timestamp_unix",
            "target_root",
            "mft_fallback_reason",
            "ntfs_metadata",
            "permission_denied_dirs",
        ] {
            assert!(!projected.contains(excluded), "excluded field or sentinel");
        }

        for (input, expected) in [
            ("nTfS", "\"NTFS\""),
            ("fat32", "\"FAT32\""),
            ("EXfat", "\"exFAT\""),
            ("refs", "\"ReFS\""),
            ("ntfs EXTRA_SENTINEL", "null"),
            (" NTFS", "null"),
            ("", "null"),
        ] {
            report.filesystem_type = input.into();
            let output = project(CompletenessReportRole::LastScan, &report);
            assert!(output.contains(&format!("\"filesystem\":{expected},")));
        }
        for (input, expected) in [
            (
                "FSCTL_GET_NTFS_VOLUME_DATA",
                "\"FSCTL_GET_NTFS_VOLUME_DATA\"",
            ),
            ("GetDiskFreeSpaceExW", "\"GetDiskFreeSpaceExW\""),
            ("unavailable", "\"unavailable\""),
            ("UNAVAILABLE", "null"),
            ("", "null"),
        ] {
            report.volume_sampling_method = input.into();
            let output = project(CompletenessReportRole::LastScan, &report);
            assert!(output.contains(&format!("\"sampling_method\":{expected},")));
        }
    }

    #[test]
    fn canonical_projection_rejects_noncanonical_and_legacy_documents() {
        let canonical = fixture().to_json();
        let files = "  \"indexed_files\": 6,\n";
        let bytes = "  \"indexed_logical_bytes\": 7,\n";
        let base = "  \"base_index_mode\": \"MFT_DIRECT\",\n";
        let canonical_unavailable = concat!(
            "{\"schema_version\":1,\"kind\":\"last_scan\",",
            "\"report_state\":\"unavailable_or_invalid\"}\n"
        );
        let cases = [
            (
                "nested prefix",
                canonical.replacen(
                    "{\n",
                    "{\n  \"EXTRA_SENTINEL\":{\"indexed_files\":999},\n",
                    1,
                ),
            ),
            (
                "duplicate",
                canonical.replace(files, &format!("{files}{files}")),
            ),
            (
                "decimal prefix",
                canonical.replace(files, "  \"indexed_files\": 6.5,\n"),
            ),
            ("missing count", canonical.replace(files, "")),
            ("missing logical bytes", canonical.replace(bytes, "")),
            ("missing legacy base", canonical.replace(base, "")),
            (
                "unknown key",
                canonical.replacen("{\n", "{\n  \"EXTRA_SENTINEL\":0,\n", 1),
            ),
            (
                "null prefix",
                canonical.replace(
                    "\"walk_directory_iteration_errors\": 0",
                    "\"walk_directory_iteration_errors\": nulljunk",
                ),
            ),
            (
                "nonstandard escape",
                canonical.replace("ERROR_SENTINEL", "\\qERROR_SENTINEL"),
            ),
            ("trailing bytes", format!("{canonical}EXTRA_SENTINEL")),
            ("truncation", canonical.trim_end_matches("}\n").to_owned()),
            ("CRLF", canonical.replace('\n', "\r\n")),
            ("BOM", format!("\u{feff}{canonical}")),
            ("leading whitespace", format!(" {canonical}")),
            (
                "unknown mode",
                canonical.replace("\"WALK_FALLBACK\"", "\"MODE_SENTINEL\""),
            ),
            (
                "unknown base",
                canonical.replace("\"MFT_DIRECT\"", "\"BASE_SENTINEL\""),
            ),
            (
                "boolean prefix",
                canonical.replace(
                    "\"volume_baseline_moved\": true",
                    "\"volume_baseline_moved\": truejunk",
                ),
            ),
            (
                "integer overflow",
                canonical.replace(files, "  \"indexed_files\": 18446744073709551616,\n"),
            ),
            (
                "narrow integer overflow",
                canonical.replace(
                    "\"index_schema_version\": 3",
                    "\"index_schema_version\": 4294967299",
                ),
            ),
            (
                "leading zero",
                canonical.replace(files, "  \"indexed_files\": 06,\n"),
            ),
            (
                "noncanonical escape",
                canonical.replace("عربي", "\\u0639ربي"),
            ),
            (
                "wrong computed sum",
                canonical.replace(
                    &format!("\"accounted_bytes\": {}", fixture().accounted_bytes()),
                    "\"accounted_bytes\": 0",
                ),
            ),
            (
                "missing metadata field",
                canonical.replace("    \"mft_bytes\": 27,\n", ""),
            ),
            (
                "reordered keys",
                canonical.replace(&format!("{files}{bytes}"), &format!("{bytes}{files}")),
            ),
        ];
        for (case, mutated) in cases {
            assert_ne!(mutated, canonical, "fixture unchanged: {case}");
            assert_eq!(
                project_canonical_completeness(
                    CompletenessReportRole::LastScan,
                    Some(mutated.as_bytes())
                ),
                canonical_unavailable,
                "not rejected: {case}"
            );
        }
    }

    #[test]
    fn canonical_projection_missing_utf8_and_size_fail_closed() {
        let role = CompletenessReportRole::LastCold;
        let generic = concat!(
            "{\"schema_version\":1,\"kind\":\"last_cold\",",
            "\"report_state\":\"unavailable_or_invalid\"}\n"
        );
        assert_eq!(project_canonical_completeness(role, None), generic);
        assert_eq!(project_canonical_completeness(role, Some(b"")), generic);
        assert_eq!(
            project_canonical_completeness(role, Some(&[0xff, 0xfe])),
            generic
        );

        let mut report = fixture();
        report.target_root.clear();
        let overhead = report.to_json().len();
        report.target_root = "x".repeat(MAX_CANONICAL_REPORT_BYTES - overhead);
        let at_limit = report.to_json();
        assert_eq!(at_limit.len(), MAX_CANONICAL_REPORT_BYTES);
        let projected = project_canonical_completeness(role, Some(at_limit.as_bytes()));
        assert!(projected.contains("\"report_state\":\"available\""));
        assert!(projected.len() < 512);

        report.target_root.push('x');
        let over_limit = report.to_json();
        assert_eq!(over_limit.len(), MAX_CANONICAL_REPORT_BYTES + 1);
        assert_eq!(
            project_canonical_completeness(role, Some(over_limit.as_bytes())),
            generic
        );
    }
}
