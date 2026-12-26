//! Test-only design proof for paging already-held Recovery records.
//! Raw ordinals are report-local positions, not file identity, uniqueness,
//! recoverability or permission to act. No host/session epoch, UI or IO.

use crate::state::UndeleteCategoryFilter;
use fadda_undelete::{DeletedFileEntry, UndeleteScanReport};

const PAGE_ROWS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageRequest {
    First,
    Last,
    After(usize),
    Before(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageError {
    ReportOutOfScope,
    InvalidAnchor,
    AtBoundary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RawPage {
    // One-based indices into the supplied report.files, never unique-file IDs.
    // Fixed storage; unused slots are zero and never exposed.
    ordinals: [usize; PAGE_ROWS],
    len: usize,
    has_previous: bool,
    has_next: bool,
}

impl RawPage {
    fn ordinals(&self) -> &[usize] {
        &self.ordinals[..self.len]
    }

    fn previous_request(&self) -> Option<PageRequest> {
        if self.has_previous {
            self.ordinals().first().copied().map(PageRequest::Before)
        } else {
            None
        }
    }

    fn next_request(&self) -> Option<PageRequest> {
        if self.has_next {
            self.ordinals().last().copied().map(PageRequest::After)
        } else {
            None
        }
    }
}

fn matches_held_row(
    entry: &DeletedFileEntry,
    source: &str,
    filter: UndeleteCategoryFilter,
) -> bool {
    // Inspection is report-local metadata, including a supplied unavailable
    // row if one exists. Do not reconstruct rows from aggregate counts.
    entry.source_drive.eq_ignore_ascii_case(source) && filter.matches(&entry.category)
}

fn fill_page(mut ordinals: impl Iterator<Item = usize>, reverse: bool, opposite: bool) -> RawPage {
    let mut page = RawPage {
        ordinals: [0; PAGE_ROWS],
        len: 0,
        has_previous: false,
        has_next: false,
    };
    for slot in &mut page.ordinals {
        let Some(ordinal) = ordinals.next() else {
            break;
        };
        *slot = ordinal;
        page.len += 1;
    }
    // One qualifying lookahead only, never retained as another descriptor.
    let more = ordinals.next().is_some();
    if page.len > 0 {
        if reverse {
            page.ordinals[..page.len].reverse();
            page.has_previous = more;
            page.has_next = opposite;
        } else {
            page.has_previous = opposite;
            page.has_next = more;
        }
    }
    page
}

/// Positions are only meaningful within this supplied report. A future UI
/// must bind a current immutable report/session epoch before using requests.
/// These are cursor windows, not numbered pages: Last returns the final
/// up-to-50 matching records. First→Next and Last→Previous each traverse the
/// entire admitted raw order without deduplicating or claiming a total.
fn raw_page(
    report: &UndeleteScanReport,
    source: &str,
    filter: UndeleteCategoryFilter,
    request: PageRequest,
) -> Result<RawPage, PageError> {
    if !report.drive_letter.eq_ignore_ascii_case(source) {
        return Err(PageError::ReportOutOfScope);
    }
    let eligible = |entry: &DeletedFileEntry| matches_held_row(entry, source, filter);
    let anchor_index = |ordinal: usize| {
        let index = ordinal.checked_sub(1).ok_or(PageError::InvalidAnchor)?;
        if !report.files.get(index).is_some_and(eligible) {
            return Err(PageError::InvalidAnchor);
        }
        Ok(index)
    };
    let page = match request {
        PageRequest::First | PageRequest::After(_) => {
            let start = match request {
                PageRequest::After(ordinal) => anchor_index(ordinal)? + 1,
                _ => 0,
            };
            // start is within 0..=files.len(); slice instead of iterating a
            // skipped prefix. Each one-based ordinal is at most files.len().
            let ordinals = report.files[start..]
                .iter()
                .enumerate()
                .filter(|(_, entry)| eligible(entry))
                .map(|(offset, _)| start + offset + 1);
            fill_page(ordinals, false, matches!(request, PageRequest::After(_)))
        }
        PageRequest::Last | PageRequest::Before(_) => {
            let end = match request {
                PageRequest::Before(ordinal) => anchor_index(ordinal)?,
                _ => report.files.len(),
            };
            let ordinals = report.files[..end]
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, entry)| eligible(entry))
                .map(|(index, _)| index + 1);
            fill_page(ordinals, true, matches!(request, PageRequest::Before(_)))
        }
    };
    if page.len == 0 && matches!(request, PageRequest::After(_) | PageRequest::Before(_)) {
        Err(PageError::AtBoundary)
    } else {
        Ok(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fadda_undelete::{PayloadLocation, Recoverability, ScanSource};

    fn row(index: usize, source: &str, category: &str) -> DeletedFileEntry {
        DeletedFileEntry {
            id: format!("synthetic-{index}"),
            source_drive: source.into(),
            mft_record: None,
            name: format!("recorded-{index}"),
            original_path: Some(format!("opaque recorded text {index}")),
            extension: "txt".into(),
            category: category.into(),
            size_bytes: 17,
            modified_unix_secs: 0,
            scan_source: ScanSource::QuickMft,
            recoverability: Recoverability::Recoverable,
            total_clusters: 0,
            overwritten_clusters: 0,
            note_ar: "بيانات تجريبية".into(),
            payload: PayloadLocation::Missing,
        }
    }

    fn held(files: Vec<DeletedFileEntry>) -> UndeleteScanReport {
        UndeleteScanReport {
            drive_letter: "C".into(),
            scan_source: ScanSource::QuickMft,
            elapsed_ms: 0,
            records_or_clusters_scanned: 0,
            recoverable_count: 99,
            partial_count: 19,
            unrecoverable_count: 123_456,
            files,
            scope_note_ar: "تقرير تجريبي ممسوك في الذاكرة".into(),
        }
    }

    fn assert_bounded(page: &RawPage) {
        assert!(page.len <= PAGE_ROWS);
        assert_eq!(page.ordinals.len(), PAGE_ROWS);
        assert!(page.ordinals().iter().all(|ordinal| *ordinal > 0));
        assert!(page.ordinals[page.len..]
            .iter()
            .all(|ordinal| *ordinal == 0));
        assert!(page.ordinals().windows(2).all(|pair| pair[0] < pair[1]));
    }

    fn assert_complete_walk(
        report: &UndeleteScanReport,
        source: &str,
        filter: UndeleteCategoryFilter,
        expected: &[usize],
    ) {
        let mut current = raw_page(report, source, filter, PageRequest::First).unwrap();
        let mut traversed = Vec::new();
        assert!(!current.has_previous);
        assert_eq!(
            current.ordinals(),
            &expected[..expected.len().min(PAGE_ROWS)]
        );
        loop {
            assert_bounded(&current);
            traversed.extend_from_slice(current.ordinals());
            let Some(next_request) = current.next_request() else {
                assert!(!current.has_next);
                break;
            };
            let next = raw_page(report, source, filter, next_request).unwrap();
            assert!(current.ordinals().last() < next.ordinals().first());
            let previous =
                raw_page(report, source, filter, next.previous_request().unwrap()).unwrap();
            assert_eq!(previous, current);
            current = next;
        }
        assert_eq!(traversed, expected);

        let mut current = raw_page(report, source, filter, PageRequest::Last).unwrap();
        let mut reversed = Vec::new();
        assert!(!current.has_next);
        assert_eq!(
            current.ordinals(),
            &expected[expected.len().saturating_sub(PAGE_ROWS)..]
        );
        loop {
            assert_bounded(&current);
            reversed.extend(current.ordinals().iter().rev().copied());
            let Some(previous_request) = current.previous_request() else {
                assert!(!current.has_previous);
                break;
            };
            let previous = raw_page(report, source, filter, previous_request).unwrap();
            assert!(previous.ordinals().last() < current.ordinals().first());
            let next = raw_page(report, source, filter, previous.next_request().unwrap()).unwrap();
            assert_eq!(next, current);
            current = previous;
        }
        reversed.reverse();
        assert_eq!(reversed, expected);
    }

    #[test]
    fn raw_page_dense_boundaries_walk_exactly_without_aggregate_rows() {
        for count in [0, 1, 49, 50, 51, 99, 100, 101, 250, 251, 100_000] {
            let report = held((0..count).map(|i| row(i, "C", "Images")).collect());
            let expected: Vec<_> = (1..=count).collect();
            assert_complete_walk(&report, "c", UndeleteCategoryFilter::All, &expected);
            assert_complete_walk(&report, "C", UndeleteCategoryFilter::Images, &expected);
        }
    }

    #[test]
    fn raw_page_keeps_duplicate_ordinals_and_held_unavailable_metadata() {
        let mut rows: Vec<_> = (0..250).map(|i| row(i, "C", "iMaGe")).collect();
        for (i, entry) in rows.iter_mut().enumerate() {
            entry.id = "same-id".into();
            if i % 7 == 0 {
                entry.recoverability = Recoverability::Unrecoverable;
            }
        }
        let report = held(rows);
        let expected: Vec<_> = (1..=250).collect();
        let first = raw_page(
            &report,
            "C",
            UndeleteCategoryFilter::Images,
            PageRequest::First,
        )
        .unwrap();
        assert_eq!(first.ordinals(), &expected[..PAGE_ROWS]);
        assert_eq!(report.files[0].id, report.files[1].id);
        assert_ne!(report.files[0].name, report.files[1].name);
        assert_eq!(
            report.files[0].recoverability,
            Recoverability::Unrecoverable
        );
        assert_complete_walk(&report, "C", UndeleteCategoryFilter::Images, &expected);
        // No fabricated rows from the held report's large aggregate count.
        assert_eq!(
            raw_page(
                &held(Vec::new()),
                "C",
                UndeleteCategoryFilter::All,
                PageRequest::First
            )
            .unwrap()
            .ordinals(),
            &[]
        );
    }

    #[test]
    fn raw_page_sparse_scope_and_categories_do_not_skip_late_raw_records() {
        let report = held(
            (0..100_000)
                .map(|i| {
                    let mut entry = if i % 997 == 0 || i >= 99_995 {
                        row(i, "c", "Images")
                    } else if i % 2 == 0 {
                        row(i, "Z", "Images")
                    } else {
                        row(i, "C", "Documents")
                    };
                    // Identical textual IDs do not collapse distinct records.
                    entry.id = "repeated".into();
                    entry
                })
                .collect(),
        );
        let images: Vec<_> = (0..100_000)
            .filter(|i| i % 997 == 0 || *i >= 99_995)
            .map(|i| i + 1)
            .collect();
        let documents: Vec<_> = (0..100_000)
            .filter(|i| i % 997 != 0 && *i < 99_995 && i % 2 != 0)
            .map(|i| i + 1)
            .collect();
        assert!(images.len() > PAGE_ROWS * 2);
        assert_eq!(images.last(), Some(&100_000));
        assert_complete_walk(&report, "C", UndeleteCategoryFilter::Images, &images);
        assert_complete_walk(&report, "C", UndeleteCategoryFilter::Documents, &documents);
        let mut all = images.clone();
        all.extend_from_slice(&documents);
        all.sort_unstable();
        assert_complete_walk(&report, "C", UndeleteCategoryFilter::All, &all);
        assert_complete_walk(&report, "C", UndeleteCategoryFilter::Audio, &[]);
        let foreign = held((0..100_000).map(|i| row(i, "Z", "Images")).collect());
        assert_complete_walk(&foreign, "C", UndeleteCategoryFilter::Images, &[]);
    }

    #[test]
    fn raw_page_rejects_invalid_scope_positions_and_boundary_requests() {
        let report = held(vec![
            row(0, "C", "Images"),
            row(1, "Z", "Images"),
            row(2, "C", "Documents"),
            row(3, "C", "image"),
        ]);
        let filter = UndeleteCategoryFilter::Images;
        assert_eq!(
            raw_page(&report, "Z", filter, PageRequest::First),
            Err(PageError::ReportOutOfScope)
        );
        for invalid in [0, 2, 3, 5, usize::MAX] {
            assert_eq!(
                raw_page(&report, "C", filter, PageRequest::After(invalid)),
                Err(PageError::InvalidAnchor)
            );
            assert_eq!(
                raw_page(&report, "C", filter, PageRequest::Before(invalid)),
                Err(PageError::InvalidAnchor)
            );
        }
        assert_eq!(
            raw_page(&report, "C", filter, PageRequest::Before(1)),
            Err(PageError::AtBoundary)
        );
        assert_eq!(
            raw_page(&report, "C", filter, PageRequest::After(4)),
            Err(PageError::AtBoundary)
        );
        let first = raw_page(&report, "C", filter, PageRequest::First).unwrap();
        assert_eq!(first.ordinals(), &[1, 4]);
        assert_eq!(first.previous_request(), None);
        assert_eq!(first.next_request(), None);
        let after = raw_page(&report, "C", filter, PageRequest::After(1)).unwrap();
        assert_eq!(after.ordinals(), &[4]);
        let before = raw_page(&report, "C", filter, PageRequest::Before(4)).unwrap();
        assert_eq!(before.ordinals(), &[1]);
    }

    #[test]
    fn raw_page_uses_only_the_current_supplied_report_not_prior_identity() {
        let old = held(vec![row(0, "C", "Images"), row(1, "C", "Images")]);
        let filter = UndeleteCategoryFilter::Images;
        let prior = raw_page(&old, "C", filter, PageRequest::First).unwrap();
        let mut replacement = held(vec![row(0, "C", "Images"), row(1, "Z", "Images")]);
        replacement.files[0].name = "different recorded name".into();
        replacement.files[0].original_path = Some("different raw text".into());
        // Same length and IDs are not an epoch or identity. This pure model
        // resolves only positions in the supplied report, not a cached row.
        assert_eq!(old.files.len(), replacement.files.len());
        assert_eq!(old.files[0].id, replacement.files[0].id);
        assert_ne!(
            old.files[0].original_path,
            replacement.files[0].original_path
        );
        assert_eq!(prior.ordinals(), &[1, 2]);
        let current = raw_page(&replacement, "C", filter, PageRequest::First).unwrap();
        assert_eq!(current.ordinals(), &[1]);
        assert_eq!(
            raw_page(&replacement, "C", filter, PageRequest::After(2)),
            Err(PageError::InvalidAnchor)
        );
        // An ordinal from a different report can still happen to exist:
        // only a future host/session epoch can reject that stale request.
        assert_eq!(
            raw_page(&replacement, "C", filter, PageRequest::After(1)),
            Err(PageError::AtBoundary)
        );
    }

    #[test]
    fn raw_page_last_is_an_end_cursor_not_an_invented_page_number() {
        let report = held((0..51).map(|i| row(i, "C", "Images")).collect());
        let filter = UndeleteCategoryFilter::Images;
        let first = raw_page(&report, "C", filter, PageRequest::First).unwrap();
        assert_eq!(first.ordinals(), &(1..=50).collect::<Vec<_>>());
        let end_forward = raw_page(&report, "C", filter, first.next_request().unwrap()).unwrap();
        assert_eq!(end_forward.ordinals(), &[51]);
        let last = raw_page(&report, "C", filter, PageRequest::Last).unwrap();
        assert_eq!(last.ordinals(), &(2..=51).collect::<Vec<_>>());
        let start_backward =
            raw_page(&report, "C", filter, last.previous_request().unwrap()).unwrap();
        assert_eq!(start_backward.ordinals(), &[1]);
        assert_complete_walk(&report, "C", filter, &(1..=51).collect::<Vec<_>>());
    }
}
