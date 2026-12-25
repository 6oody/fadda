//! HELD PRIVATE TEST-ONLY observer of existing cold collector output.
//! No raw record reader or byte parser, IO, journal query, persistence,
//! receipt publication, action permission, or production callsites.
use crate::mft::{ParsedMftRecord, MFT_RECORD_INDEX_MASK, NTFS_ROOT_RECORD_INDEX};
use crate::smart::{classify_file_candidate, should_track_mft_file, MAX_TRACKED_FILES};
use crate::PersistentIndex;
use fadda_core::{DirAggregate, IndexedFileEntry, ScanCompletenessReport, ScanMode};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CollectorRows {
    // Count of rows emitted by the collector over what it accepted/delivered.
    // NOT a complete eligible source census, even when zero.
    ExactEmitted(usize),
    AtLeastCap(usize),
    Unavailable,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IssuerAdmission {
    RequiresFullAnalysis,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Gap {
    NotColdMft,
    RootIdentityMismatch,
    AggregateMismatch,
    SchemaMismatch,
    CandidateRowsUnavailable,
    CandidateCountContradiction,
    AtCapExactCensusUnavailable,
    DeliveredRecordsIncomplete,
    RecordAccountingMismatch,
    InvalidRecordObserved,
    OrphanObserved,
    ExtensionBaseIdentityUnproven,
    ExtraNameEvidenceObserved,
    SpecialPopulationObserved,
    CandidateProjectionContradiction,
    OriginalFileIdentityUnavailable,
    OriginalParentSequenceUnavailable,
    OriginalIdentityContradiction,
    ParentReferenceMismatch,
    MetadataAssociationMismatch,
    ExactLogicalDataMissing,
    KnownNonordinary,
    PossiblyLossyName,
    CompleteAttributeParseUnproven,
    ExactNameNamespaceUnproven,
    ActualSingleLinkUnproven,
    OrdinaryReparseUnproven,
    VolumeSerialUnavailable,
    InitialJournalUnavailable,
    PostJournalBoundaryUnproven,
    CurrentScopeBindingUnavailable,
    ExactV6GenerationUnavailable,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct ColdObservation {
    emitted: CollectorRows,
    admission: IssuerAdmission,
    root_frn: Option<u64>,
    volume_serial: Option<u64>,
    pre_journal: Option<(u64, i64)>,
    gaps: BTreeSet<Gap>,
}

fn exact_drive_root(root: &str) -> bool {
    matches!(root.as_bytes(),[letter,b':',b'\\'] if letter.is_ascii_uppercase())
}
fn full_frn(frn: u64) -> bool {
    frn != 0 && frn >> 48 != 0
}

fn observe_current_cold(
    index: &PersistentIndex,
    report: &ScanCompletenessReport,
) -> ColdObservation {
    let mut gaps = BTreeSet::new();
    let cold = report.scan_mode == ScanMode::MftDirect
        && report.base_index_mode == ScanMode::MftDirect
        && index.base_scan_mode == ScanMode::MftDirect
        && report.filesystem_type.eq_ignore_ascii_case("NTFS")
        && report.mft_fallback_reason.is_none();
    if !cold {
        gaps.insert(Gap::NotColdMft);
    }
    let root = if exact_drive_root(&report.target_root) {
        let mut matches = index.nodes.values().filter(|node| {
            full_frn(node.frn)
                && node.frn & MFT_RECORD_INDEX_MASK == NTFS_ROOT_RECORD_INDEX
                && node.parent_frn == node.frn
                && node.full_path == Path::new(&report.target_root)
        });
        let first = matches.next();
        if matches.next().is_none() {
            first
        } else {
            None
        }
    } else {
        None
    };
    if root.is_none() {
        gaps.insert(Gap::RootIdentityMismatch);
    }
    if index.schema_version != 6 || report.index_schema_version != 6 {
        gaps.insert(Gap::SchemaMismatch);
    }
    if !root.is_some_and(|r| {
        u64::from(r.subtree_files) == report.indexed_files
            && r.subtree_bytes == report.indexed_logical_bytes
    }) || index.nodes.len() as u64 != report.indexed_dirs
    {
        gaps.insert(Gap::AggregateMismatch);
    }

    // These counters testify to delivery/classification only. A Base record
    // can still have stopped attribute parsing, lossy namespace, or unknown tags.
    if report.mft_total_records == 0
        || report.mft_total_records != report.mft_records_read
        || index.mft_total_records != report.mft_total_records
    {
        gaps.insert(Gap::DeliveredRecordsIncomplete);
    }
    let accounted = report
        .mft_in_use_records
        .checked_add(report.mft_unused_records)
        .and_then(|n| n.checked_add(report.mft_corrupt_or_bad_usa_records));
    if accounted != Some(report.mft_records_read)
        || report.mft_extension_records > report.mft_in_use_records
        || report.indexed_files > report.mft_in_use_records
    {
        gaps.insert(Gap::RecordAccountingMismatch);
    }
    if report.mft_corrupt_or_bad_usa_records > 0 {
        gaps.insert(Gap::InvalidRecordObserved);
    }
    if report.orphan_records_count > 0 {
        gaps.insert(Gap::OrphanObserved);
    }
    if report.mft_extension_records > 0 {
        gaps.insert(Gap::ExtensionBaseIdentityUnproven);
    }
    if report.hardlink_extra_names_deduped > 0 {
        gaps.insert(Gap::ExtraNameEvidenceObserved);
    }
    if report.mft_wof_files_indexed > 0
        || report.cloud_placeholders_skipped > 0
        || report.reparse_junctions_skipped > 0
    {
        gaps.insert(Gap::SpecialPopulationObserved);
    }

    let count = index.file_candidate_coverage().retained_count();
    let emitted = match count {
        None => {
            gaps.insert(Gap::CandidateRowsUnavailable);
            CollectorRows::Unavailable
        }
        Some(_) if !cold || root.is_none() => {
            gaps.insert(Gap::CandidateRowsUnavailable);
            CollectorRows::Unavailable
        }
        Some(n) if n as u64 > report.indexed_files || n > MAX_TRACKED_FILES => {
            gaps.insert(Gap::CandidateCountContradiction);
            CollectorRows::Unavailable
        }
        Some(n) if n == MAX_TRACKED_FILES => {
            // Existing append+compact never shrinks below cap once reached;
            // exact cap vs overflow is not established.
            gaps.insert(Gap::AtCapExactCensusUnavailable);
            CollectorRows::AtLeastCap(n)
        }
        Some(n) => CollectorRows::ExactEmitted(n),
    };
    let mut paths = BTreeSet::new();
    for row in index.recorded_file_candidates() {
        if !paths.insert(row.path.clone())
            || !should_track_mft_file(&row.name, row.size_bytes)
            || classify_file_candidate(&row.name, &row.path, row.size_bytes) != Some(row.category)
            || !index.nodes.get(&row.parent_frn).is_some_and(|p| {
                full_frn(p.frn)
                    && p.frn == row.parent_frn
                    && p.full_path.join(&row.name) == row.path
            })
        {
            gaps.insert(Gap::CandidateProjectionContradiction);
        }
    }
    let volume_serial = (index.volume_serial != 0).then_some(index.volume_serial);
    let pre_journal = (index.usn_journal_id != 0 && index.last_usn >= 0)
        .then_some((index.usn_journal_id, index.last_usn));
    if volume_serial.is_none() {
        gaps.insert(Gap::VolumeSerialUnavailable);
    }
    if pre_journal.is_none() {
        gaps.insert(Gap::InitialJournalUnavailable);
    }
    // Independently missing from these exact current outputs. Never infer
    // any from retained count, complete MFT slot count, mode, or pre-cursor.
    gaps.extend([
        Gap::OriginalFileIdentityUnavailable,
        Gap::OriginalParentSequenceUnavailable,
        Gap::CompleteAttributeParseUnproven,
        Gap::ExactNameNamespaceUnproven,
        Gap::ActualSingleLinkUnproven,
        Gap::OrdinaryReparseUnproven,
        Gap::PostJournalBoundaryUnproven,
        Gap::CurrentScopeBindingUnavailable,
        Gap::ExactV6GenerationUnavailable,
    ]);
    ColdObservation {
        emitted,
        admission: IssuerAdmission::RequiresFullAnalysis,
        root_frn: root.map(|r| r.frn),
        volume_serial,
        pre_journal,
        gaps,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ParsedAssociation {
    observed_file_frn: Option<u64>,
    original_parent_frn: Option<u64>,
    same_low_parent_record: Option<bool>,
    exact_parent_reference_matches: bool,
    extra_name_observations: Option<u32>,
    explicit_data_flag: Option<bool>,
    admission: IssuerAdmission,
    gaps: BTreeSet<Gap>,
}
fn observe_existing_record_association(
    original: Option<&ParsedMftRecord>,
    output: &IndexedFileEntry,
    resolved_parent: &DirAggregate,
) -> ParsedAssociation {
    let mut gaps = BTreeSet::from([
        Gap::CompleteAttributeParseUnproven,
        Gap::ExactNameNamespaceUnproven,
        Gap::ActualSingleLinkUnproven,
        Gap::OrdinaryReparseUnproven,
        Gap::PostJournalBoundaryUnproven,
        Gap::CurrentScopeBindingUnavailable,
        Gap::ExactV6GenerationUnavailable,
    ]);
    let Some(record) = original else {
        gaps.extend([
            Gap::OriginalFileIdentityUnavailable,
            Gap::OriginalParentSequenceUnavailable,
        ]);
        return ParsedAssociation {
            observed_file_frn: None,
            original_parent_frn: None,
            same_low_parent_record: None,
            exact_parent_reference_matches: false,
            extra_name_observations: None,
            explicit_data_flag: None,
            admission: IssuerAdmission::RequiresFullAnalysis,
            gaps,
        };
    };
    // Full FRNs exist in ParsedMftRecord before being dropped/masked in the
    // file collector. This only checks association of the supplied observation.
    let file_valid = full_frn(record.frn)
        && record.frn & MFT_RECORD_INDEX_MASK == record.record_index
        && record.record_index >= 16
        && !record.is_dir;
    if !file_valid {
        gaps.insert(Gap::OriginalIdentityContradiction);
    }
    let low_match =
        record.parent_frn & MFT_RECORD_INDEX_MASK == resolved_parent.frn & MFT_RECORD_INDEX_MASK;
    let parent_match = full_frn(record.parent_frn)
        && full_frn(resolved_parent.frn)
        && record.parent_frn == resolved_parent.frn
        && output.parent_frn == resolved_parent.frn;
    if !parent_match {
        gaps.insert(Gap::ParentReferenceMismatch);
    }
    if record.name != output.name
        || record.size_bytes != output.size_bytes
        || record.mtime_secs != output.mtime_secs
        || resolved_parent.full_path.join(&output.name) != output.path
    {
        gaps.insert(Gap::MetadataAssociationMismatch);
    }
    if !record.has_explicit_data {
        gaps.insert(Gap::ExactLogicalDataMissing);
    }
    if record.extra_hardlinks > 0 {
        gaps.insert(Gap::ExtraNameEvidenceObserved);
    }
    if record.is_dir
        || record.is_reparse_or_offline
        || record.is_junction_or_symlink
        || record.is_cloud_placeholder
        || record.is_wof_file
    {
        gaps.insert(Gap::KnownNonordinary);
    }
    // Literal U+FFFD is not proof of invalid source text; current lossy String
    // lacks the original code-unit provenance to distinguish those histories.
    if record.name.contains('\u{fffd}') {
        gaps.insert(Gap::PossiblyLossyName);
    }
    ParsedAssociation {
        observed_file_frn: file_valid.then_some(record.frn),
        original_parent_frn: full_frn(record.parent_frn).then_some(record.parent_frn),
        same_low_parent_record: Some(low_match),
        exact_parent_reference_matches: parent_match,
        extra_name_observations: Some(record.extra_hardlinks),
        explicit_data_flag: Some(record.has_explicit_data),
        admission: IssuerAdmission::RequiresFullAnalysis,
        gaps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MIB: u64 = 1024 * 1024;
    fn id(n: u64) -> u64 {
        (3u64 << 48) | n
    }
    fn fixture(files: usize) -> (PersistentIndex, ScanCompletenessReport) {
        let mut index = PersistentIndex::new(123, 456, 789);
        index.base_scan_mode = ScanMode::MftDirect;
        index.mft_total_records = files as u64 + 30;
        let root = std::path::PathBuf::from(r"X:\");
        let group = root.join("group");
        for (frn, parent, path, own, own_count) in [
            (id(5), id(5), root.clone(), 0, 0),
            (id(10), id(5), group, files as u64 * MIB, files as u32),
        ] {
            index.nodes.insert(
                frn,
                DirAggregate {
                    frn,
                    parent_frn: parent,
                    name: path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    full_path: path,
                    own_bytes: own,
                    own_files: own_count,
                    subtree_bytes: files as u64 * MIB,
                    subtree_files: files as u32,
                    newest_mtime_secs: 1,
                    oldest_mtime_secs: 1,
                    ext_hist: [0; 16],
                    has_cache_tag: false,
                    has_executables: false,
                    dirty: false,
                    cached_ai: None,
                },
            );
        }
        let report = ScanCompletenessReport {
            scan_mode: ScanMode::MftDirect,
            base_index_mode: ScanMode::MftDirect,
            filesystem_type: "NTFS".into(),
            target_root: r"X:\".into(),
            index_schema_version: 6,
            indexed_dirs: 2,
            indexed_files: files as u64,
            indexed_logical_bytes: files as u64 * MIB,
            mft_total_records: index.mft_total_records,
            mft_records_read: index.mft_total_records,
            mft_in_use_records: files as u64 + 2,
            mft_unused_records: 28,
            ..Default::default()
        };
        (index, report)
    }
    fn entry(index: &PersistentIndex, name: &str) -> IndexedFileEntry {
        let path = index.nodes[&id(10)].full_path.join(name);
        IndexedFileEntry {
            path: path.clone(),
            name: name.into(),
            size_bytes: MIB,
            mtime_secs: 1,
            parent_frn: id(10),
            category: classify_file_candidate(name, &path, MIB).unwrap(),
        }
    }
    fn original(output: &IndexedFileEntry) -> ParsedMftRecord {
        ParsedMftRecord {
            record_index: 100,
            frn: id(100),
            parent_frn: output.parent_frn,
            is_dir: false,
            is_reparse_or_offline: false,
            is_junction_or_symlink: false,
            is_cloud_placeholder: false,
            is_wof_file: false,
            name: output.name.clone(),
            size_bytes: output.size_bytes,
            allocated_bytes: MIB,
            has_explicit_data: true,
            ads_stream_count: 0,
            ads_bytes: 0,
            dir_index_alloc_bytes: 0,
            extra_hardlinks: 0,
            mtime_secs: output.mtime_secs,
        }
    }
    #[test]
    fn emitted_under_cap_exact_zero_one_and_aggregate_only_unavailable() {
        let (mut idx, rep) = fixture(1);
        idx.record_file_candidates(Vec::new());
        let zero = observe_current_cold(&idx, &rep);
        assert_eq!(zero.emitted, CollectorRows::ExactEmitted(0));
        assert_eq!(zero.admission, IssuerAdmission::RequiresFullAnalysis);
        let row = entry(&idx, "changed.log");
        idx.record_file_candidates(vec![row]);
        let one = observe_current_cold(&idx, &rep);
        assert_eq!(one.emitted, CollectorRows::ExactEmitted(1));
        assert_eq!(one.admission, IssuerAdmission::RequiresFullAnalysis);
        assert!(one.gaps.contains(&Gap::OriginalFileIdentityUnavailable));
        assert!(one.gaps.contains(&Gap::ActualSingleLinkUnproven));
        assert!(one.gaps.contains(&Gap::PostJournalBoundaryUnproven));
        idx.invalidate_file_candidates();
        let unavailable = observe_current_cold(&idx, &rep);
        assert_eq!(unavailable.emitted, CollectorRows::Unavailable);
        assert!(unavailable.gaps.contains(&Gap::CandidateRowsUnavailable));
        let mut warm = rep.clone();
        warm.scan_mode = ScanMode::UsnIncremental;
        assert!(observe_current_cold(&idx, &warm)
            .gaps
            .contains(&Gap::NotColdMft));
    }

    #[test]
    fn cap_is_lower_bound_not_exact_census_even_for_same_retained_vector_length() {
        let (mut idx, rep) = fixture(MAX_TRACKED_FILES + 1);
        let exactly: Vec<_> = (0..MAX_TRACKED_FILES)
            .map(|i| entry(&idx, &format!("n{i}.bin")))
            .collect();
        let mut overflow = exactly.clone();
        overflow.push(entry(&idx, "overflow.bin"));
        crate::smart::compact_tracked_files(&mut overflow);
        assert_eq!(exactly.len(), MAX_TRACKED_FILES);
        assert_eq!(overflow.len(), MAX_TRACKED_FILES);
        idx.record_file_candidates(exactly);
        let a = observe_current_cold(&idx, &rep);
        idx.record_file_candidates(overflow);
        let b = observe_current_cold(&idx, &rep);
        assert_eq!(a.emitted, CollectorRows::AtLeastCap(6000));
        assert_eq!(b.emitted, a.emitted);
        assert!(a.gaps.contains(&Gap::AtCapExactCensusUnavailable));
        assert_eq!(a.admission, IssuerAdmission::RequiresFullAnalysis);
        assert_eq!(b.admission, IssuerAdmission::RequiresFullAnalysis);
    }

    #[test]
    fn delivery_record_accounting_and_aggregate_contradictions_not_complete() {
        let (mut idx, mut rep) = fixture(1);
        let row = entry(&idx, "file.log");
        idx.record_file_candidates(vec![row]);
        rep.mft_records_read -= 1;
        rep.mft_corrupt_or_bad_usa_records = 1;
        rep.orphan_records_count = 1;
        rep.mft_extension_records = rep.mft_in_use_records + 1;
        rep.indexed_logical_bytes += 1;
        let p = observe_current_cold(&idx, &rep);
        assert_eq!(p.emitted, CollectorRows::ExactEmitted(1));
        for gap in [
            Gap::DeliveredRecordsIncomplete,
            Gap::RecordAccountingMismatch,
            Gap::InvalidRecordObserved,
            Gap::OrphanObserved,
            Gap::ExtensionBaseIdentityUnproven,
            Gap::AggregateMismatch,
        ] {
            assert!(p.gaps.contains(&gap), "{gap:?}");
        }
        assert_eq!(p.admission, IssuerAdmission::RequiresFullAnalysis);
        rep.target_root = r"Y:\".into();
        let unbound = observe_current_cold(&idx, &rep);
        assert_eq!(unbound.emitted, CollectorRows::Unavailable);
        assert!(unbound.gaps.contains(&Gap::RootIdentityMismatch));
    }

    #[test]
    fn original_full_parent_sequence_mismatch_not_same_identity() {
        let (idx, _) = fixture(1);
        let output = entry(&idx, "file.log");
        let parent = &idx.nodes[&id(10)];
        let mut record = original(&output);
        record.parent_frn = (2u64 << 48) | 10; // low record index matches, sequence does not
        let observed = observe_existing_record_association(Some(&record), &output, parent);
        assert_eq!(observed.observed_file_frn, Some(id(100)));
        assert_eq!(observed.same_low_parent_record, Some(true));
        assert!(!observed.exact_parent_reference_matches);
        assert!(observed.gaps.contains(&Gap::ParentReferenceMismatch));
        record.parent_frn = parent.frn;
        let exact = observe_existing_record_association(Some(&record), &output, parent);
        assert!(exact.exact_parent_reference_matches);
        assert!(!exact.gaps.contains(&Gap::ParentReferenceMismatch));
        assert_eq!(exact.admission, IssuerAdmission::RequiresFullAnalysis);
        assert!(exact.gaps.contains(&Gap::ExactNameNamespaceUnproven));
        let absent = observe_existing_record_association(None, &output, parent);
        assert_eq!(absent.observed_file_frn, None);
        assert!(absent.gaps.contains(&Gap::OriginalFileIdentityUnavailable));
    }

    #[test]
    fn literal_replacement_character_and_lossy_name_are_indistinguishable() {
        let (idx, _) = fixture(1);
        let literal = "\u{fffd}.log".to_owned();
        let lossy =
            String::from_utf16_lossy(&[0xd800, b'.' as u16, b'l' as u16, b'o' as u16, b'g' as u16]);
        assert_eq!(literal, lossy);
        let output = entry(&idx, &literal);
        let a = original(&output);
        let mut b = a.clone();
        b.name = lossy;
        let parent = &idx.nodes[&id(10)];
        let left = observe_existing_record_association(Some(&a), &output, parent);
        let right = observe_existing_record_association(Some(&b), &output, parent);
        assert_eq!(left, right);
        assert!(left.gaps.contains(&Gap::PossiblyLossyName));
        assert!(left.gaps.contains(&Gap::ExactNameNamespaceUnproven));
        assert_eq!(left.admission, IssuerAdmission::RequiresFullAnalysis);
    }

    #[test]
    fn zero_extra_names_is_not_verified_one_link_and_nonordinary_or_size_fallback_refuses() {
        let (idx, _) = fixture(1);
        let output = entry(&idx, "file.log");
        let parent = &idx.nodes[&id(10)];
        let mut record = original(&output);
        let p = observe_existing_record_association(Some(&record), &output, parent);
        assert_eq!(p.extra_name_observations, Some(0));
        assert!(p.gaps.contains(&Gap::ActualSingleLinkUnproven));
        assert!(p.gaps.contains(&Gap::OrdinaryReparseUnproven));
        assert!(!p.gaps.contains(&Gap::ExtraNameEvidenceObserved));
        record.extra_hardlinks = 2;
        record.is_wof_file = true;
        record.has_explicit_data = false;
        let q = observe_existing_record_association(Some(&record), &output, parent);
        assert_eq!(q.extra_name_observations, Some(2));
        for gap in [
            Gap::ExtraNameEvidenceObserved,
            Gap::KnownNonordinary,
            Gap::ExactLogicalDataMissing,
            Gap::CompleteAttributeParseUnproven,
        ] {
            assert!(q.gaps.contains(&gap));
        }
        assert_eq!(q.admission, IssuerAdmission::RequiresFullAnalysis);
    }

    #[test]
    fn pre_journal_and_low_level_root_presence_do_not_bind_current_scope_or_v6() {
        let (mut idx, rep) = fixture(1);
        let row = entry(&idx, "file.log");
        idx.record_file_candidates(vec![row]);
        let a = observe_current_cold(&idx, &rep);
        assert_eq!(a.volume_serial, Some(123));
        assert_eq!(a.pre_journal, Some((456, 789)));
        assert_eq!(a.root_frn, Some(id(5)));
        for gap in [
            Gap::PostJournalBoundaryUnproven,
            Gap::CurrentScopeBindingUnavailable,
            Gap::ExactV6GenerationUnavailable,
            Gap::CompleteAttributeParseUnproven,
        ] {
            assert!(a.gaps.contains(&gap));
        }
        assert_eq!(a.admission, IssuerAdmission::RequiresFullAnalysis);
        idx.volume_serial = 0;
        idx.usn_journal_id = 0;
        idx.last_usn = -1;
        let b = observe_current_cold(&idx, &rep);
        assert_eq!(b.volume_serial, None);
        assert_eq!(b.pre_journal, None);
        assert!(b.gaps.contains(&Gap::VolumeSerialUnavailable));
        assert!(b.gaps.contains(&Gap::InitialJournalUnavailable));
    }
}
