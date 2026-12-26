//! Test-only design proof for paging already-held Recovery records.
//! Raw ordinals are report-local positions, not file identity, uniqueness,
//! recoverability or permission to act. Supplied tokens are test-only;
//! no host epoch issuance, UI, timer, worker or IO.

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

// Trial row budget, not a wall-clock deadline or native latency claim.
const MAX_STEP_ROWS: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
struct ViewScope {
    report_epoch: u64,
    revision: u64,
    source: String,
    filter: UndeleteCategoryFilter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PageToken {
    report_epoch: u64,
    revision: u64,
    request_id: u64,
}

impl PageToken {
    fn matches_scope(self, scope: &ViewScope) -> bool {
        self.report_epoch == scope.report_epoch && self.revision == scope.revision
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BeginError {
    RetiredScope,
    StaleRequest,
    Page(PageError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SliceResult {
    Pending { examined: usize },
    Committed { examined: usize },
    Boundary { examined: usize },
    IgnoredStaleRequest,
    RetiredScope,
    InvalidBudget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CancelResult {
    Cancelled,
    IgnoredStaleRequest,
    RetiredScope,
}

// The unfinished array is private and never returned as a page. No report
// reference or pointer is retained between calls.
struct PendingPage {
    token: PageToken,
    cursor: usize,
    reverse: bool,
    opposite: bool,
    partial: RawPage,
}

impl PendingPage {
    fn new(
        report: &UndeleteScanReport,
        scope: &ViewScope,
        token: PageToken,
        request: PageRequest,
    ) -> Result<Self, PageError> {
        let anchor_index = |ordinal: usize| {
            let index = ordinal.checked_sub(1).ok_or(PageError::InvalidAnchor)?;
            if !report
                .files
                .get(index)
                .is_some_and(|entry| matches_held_row(entry, &scope.source, scope.filter))
            {
                return Err(PageError::InvalidAnchor);
            }
            Ok(index)
        };
        let (cursor, reverse, opposite) = match request {
            PageRequest::First => (0, false, false),
            PageRequest::Last => (report.files.len(), true, false),
            PageRequest::After(ordinal) => (anchor_index(ordinal)? + 1, false, true),
            PageRequest::Before(ordinal) => (anchor_index(ordinal)?, true, true),
        };
        Ok(Self {
            token,
            cursor,
            reverse,
            opposite,
            partial: RawPage {
                ordinals: [0; PAGE_ROWS],
                len: 0,
                has_previous: false,
                has_next: false,
            },
        })
    }

    fn next_index(&mut self, report_len: usize) -> Option<usize> {
        if self.reverse {
            let index = self.cursor.checked_sub(1)?;
            self.cursor = index;
            Some(index)
        } else if self.cursor < report_len {
            let index = self.cursor;
            self.cursor += 1;
            Some(index)
        } else {
            None
        }
    }

    // Some(more) completes the page. The lookahead qualifies as an examined
    // raw row but is never retained; None means no page may be committed yet.
    fn scan_slice(
        &mut self,
        report: &UndeleteScanReport,
        scope: &ViewScope,
        budget: usize,
    ) -> (usize, Option<bool>) {
        let mut examined = 0;
        while examined < budget {
            let Some(index) = self.next_index(report.files.len()) else {
                return (examined, Some(false));
            };
            examined += 1;
            if matches_held_row(&report.files[index], &scope.source, scope.filter) {
                if self.partial.len == PAGE_ROWS {
                    return (examined, Some(true));
                }
                self.partial.ordinals[self.partial.len] = index + 1;
                self.partial.len += 1;
            }
        }
        // Finishing exactly at the end of the supplied raw slice does not
        // need an additional empty step.
        let exhausted = if self.reverse {
            self.cursor == 0
        } else {
            self.cursor == report.files.len()
        };
        (examined, exhausted.then_some(false))
    }

    fn finish(self, more: bool) -> Result<RawPage, PageError> {
        let mut page = self.partial;
        if page.len == 0 && self.opposite {
            return Err(PageError::AtBoundary);
        }
        if page.len > 0 {
            if self.reverse {
                page.ordinals[..page.len].reverse();
                page.has_previous = more;
                page.has_next = self.opposite;
            } else {
                page.has_previous = self.opposite;
                page.has_next = more;
            }
        }
        Ok(page)
    }
}

/// Model only. The supplied scope token must be issued by a future trusted
/// native session for its immutable held-report view. Matching length, epoch,
/// or ordinal does not by itself detect arbitrary direct report mutation.
struct PageSession {
    scope: ViewScope,
    report_len: usize,
    last_request_id: Option<u64>,
    pending: Option<PendingPage>,
    committed: Option<RawPage>,
    retired: bool,
}

impl PageSession {
    fn open(report: &UndeleteScanReport, scope: ViewScope) -> Result<Self, PageError> {
        if !report.drive_letter.eq_ignore_ascii_case(&scope.source) {
            return Err(PageError::ReportOutOfScope);
        }
        Ok(Self {
            scope,
            report_len: report.files.len(),
            last_request_id: None,
            pending: None,
            committed: None,
            retired: false,
        })
    }

    fn retire(&mut self) {
        self.pending = None;
        self.committed = None;
        self.retired = true;
    }

    // report_len is a defensive bounds check, not a report identity.
    fn ensure_current(&mut self, report: &UndeleteScanReport, current: &ViewScope) -> bool {
        if self.retired
            || &self.scope != current
            || report.files.len() != self.report_len
            || !report.drive_letter.eq_ignore_ascii_case(&current.source)
        {
            self.retire();
            false
        } else {
            true
        }
    }

    // Only the previous committed page can be read while loading; callers
    // must mark it inactive. If the supplied scope is stale, even that page
    // disappears before it can be displayed.
    fn committed_page(
        &mut self,
        report: &UndeleteScanReport,
        current: &ViewScope,
    ) -> Option<&RawPage> {
        if !self.ensure_current(report, current) {
            return None;
        }
        self.committed.as_ref()
    }

    fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    fn begin(
        &mut self,
        report: &UndeleteScanReport,
        current: &ViewScope,
        token: PageToken,
        request: PageRequest,
    ) -> Result<(), BeginError> {
        if !self.ensure_current(report, current) {
            return Err(BeginError::RetiredScope);
        }
        if !token.matches_scope(current)
            || self
                .last_request_id
                .is_some_and(|last| token.request_id <= last)
        {
            return Err(BeginError::StaleRequest);
        }
        let pending =
            PendingPage::new(report, current, token, request).map_err(BeginError::Page)?;
        // A valid new request replaces the unfinished one, but does not
        // affect the last committed page until a complete descriptor exists.
        self.last_request_id = Some(token.request_id);
        self.pending = Some(pending);
        Ok(())
    }

    fn step(
        &mut self,
        report: &UndeleteScanReport,
        current: &ViewScope,
        tick: PageToken,
        budget: usize,
    ) -> SliceResult {
        if !self.ensure_current(report, current) {
            return SliceResult::RetiredScope;
        }
        let Some(pending) = self.pending.as_mut() else {
            return SliceResult::IgnoredStaleRequest;
        };
        if pending.token != tick {
            return SliceResult::IgnoredStaleRequest;
        }
        if !(1..=MAX_STEP_ROWS).contains(&budget) {
            return SliceResult::InvalidBudget;
        }
        let (examined, complete) = pending.scan_slice(report, current, budget);
        let Some(more) = complete else {
            return SliceResult::Pending { examined };
        };
        let pending = self.pending.take().expect("completed pending page");
        match pending.finish(more) {
            Ok(page) => {
                self.committed = Some(page);
                SliceResult::Committed { examined }
            }
            Err(PageError::AtBoundary) => SliceResult::Boundary { examined },
            Err(_) => unreachable!("only a boundary can occur after a valid request"),
        }
    }

    fn cancel(
        &mut self,
        report: &UndeleteScanReport,
        current: &ViewScope,
        token: PageToken,
    ) -> CancelResult {
        if !self.ensure_current(report, current) {
            return CancelResult::RetiredScope;
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.token == token)
        {
            self.pending = None;
            CancelResult::Cancelled
        } else {
            CancelResult::IgnoredStaleRequest
        }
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
    fn scope(filter: UndeleteCategoryFilter) -> ViewScope {
        ViewScope {
            report_epoch: 10,
            revision: 20,
            source: "C".into(),
            filter,
        }
    }

    fn token(scope: &ViewScope, request_id: u64) -> PageToken {
        PageToken {
            report_epoch: scope.report_epoch,
            revision: scope.revision,
            request_id,
        }
    }

    // An independent count of raw examined ordinals, including the one
    // qualifying lookahead. The anchor check on begin is separate.
    fn expected_examined(
        report: &UndeleteScanReport,
        scope: &ViewScope,
        request: PageRequest,
    ) -> usize {
        let (start, end, reverse) = match request {
            PageRequest::First => (0, report.files.len(), false),
            PageRequest::Last => (0, report.files.len(), true),
            PageRequest::After(ordinal) => (ordinal, report.files.len(), false),
            PageRequest::Before(ordinal) => (0, ordinal - 1, true),
        };
        let mut examined = 0;
        let mut matching = 0;
        for offset in 0..(end - start) {
            let index = if reverse {
                end - offset - 1
            } else {
                start + offset
            };
            examined += 1;
            let entry = &report.files[index];
            if entry.source_drive.eq_ignore_ascii_case(&scope.source)
                && scope.filter.matches(&entry.category)
            {
                matching += 1;
                if matching > PAGE_ROWS {
                    break;
                }
            }
        }
        examined
    }

    fn complete_request(
        session: &mut PageSession,
        report: &UndeleteScanReport,
        scope: &ViewScope,
        request_id: &mut u64,
        request: PageRequest,
        budget: usize,
    ) -> RawPage {
        *request_id = request_id.checked_add(1).unwrap();
        let tick = token(scope, *request_id);
        let prior = session.committed_page(report, scope).cloned();
        let expected = raw_page(report, &scope.source, scope.filter, request).unwrap();
        session.begin(report, scope, tick, request).unwrap();
        assert_eq!(session.committed_page(report, scope), prior.as_ref());
        assert!(session.is_pending());

        let mut examined_total = 0;
        loop {
            let before = session.pending.as_ref().unwrap().cursor;
            match session.step(report, scope, tick, budget) {
                SliceResult::Pending { examined } => {
                    let pending = session.pending.as_ref().unwrap();
                    assert!((1..=budget).contains(&examined));
                    assert_eq!(pending.cursor.abs_diff(before), examined);
                    assert!(pending.partial.len <= PAGE_ROWS);
                    assert_eq!(pending.partial.ordinals.len(), PAGE_ROWS);
                    assert!(pending.partial.ordinals[pending.partial.len..]
                        .iter()
                        .all(|ordinal| *ordinal == 0));
                    examined_total += examined;
                    // No partial descriptor is exposed, even at 50 rows
                    // while a qualifying lookahead is still unknown.
                    assert_eq!(session.committed_page(report, scope), prior.as_ref());
                }
                SliceResult::Committed { examined } => {
                    assert!(examined <= budget);
                    examined_total += examined;
                    assert!(!session.is_pending());
                    break;
                }
                other => panic!("unexpected synthetic page result: {other:?}"),
            }
        }
        assert_eq!(examined_total, expected_examined(report, scope, request));
        let committed = session.committed_page(report, scope).unwrap().clone();
        assert_bounded(&committed);
        assert_eq!(committed, expected);
        committed
    }

    fn complete_walk_with_budget(
        report: &UndeleteScanReport,
        scope: &ViewScope,
        budget: usize,
        expected: &[usize],
    ) {
        let mut session = PageSession::open(report, scope.clone()).unwrap();
        let mut request_id = 0;
        let mut seen = Vec::new();
        let mut request = PageRequest::First;
        loop {
            let page = complete_request(
                &mut session,
                report,
                scope,
                &mut request_id,
                request,
                budget,
            );
            seen.extend_from_slice(page.ordinals());
            let Some(next) = page.next_request() else {
                break;
            };
            request = next;
        }
        assert_eq!(seen, expected);

        let mut reversed = Vec::new();
        let mut request = PageRequest::Last;
        loop {
            let page = complete_request(
                &mut session,
                report,
                scope,
                &mut request_id,
                request,
                budget,
            );
            reversed.extend(page.ordinals().iter().rev().copied());
            let Some(previous) = page.previous_request() else {
                break;
            };
            request = previous;
        }
        reversed.reverse();
        assert_eq!(reversed, expected);
    }

    #[test]
    fn incremental_raw_page_matches_synchronous_dense_sparse_and_duplicate_walks() {
        let images = scope(UndeleteCategoryFilter::Images);
        for count in [0, 1, 49, 50, 51, 250, 251, 100_000] {
            let report = held((0..count).map(|i| row(i, "C", "Images")).collect());
            let expected: Vec<_> = (1..=count).collect();
            for budget in [1, 7, 50, MAX_STEP_ROWS] {
                complete_walk_with_budget(&report, &images, budget, &expected);
            }
        }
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
                    entry.id = "duplicate-record-id".into();
                    if i % 7 == 0 {
                        entry.recoverability = Recoverability::Unrecoverable;
                    }
                    entry
                })
                .collect(),
        );
        let images_expected: Vec<_> = (0..100_000)
            .filter(|i| i % 997 == 0 || *i >= 99_995)
            .map(|i| i + 1)
            .collect();
        let documents_expected: Vec<_> = (0..100_000)
            .filter(|i| i % 997 != 0 && *i < 99_995 && i % 2 != 0)
            .map(|i| i + 1)
            .collect();
        let documents = scope(UndeleteCategoryFilter::Documents);
        let all = scope(UndeleteCategoryFilter::All);
        let audio = scope(UndeleteCategoryFilter::Audio);
        let mut all_expected = images_expected.clone();
        all_expected.extend_from_slice(&documents_expected);
        all_expected.sort_unstable();
        let foreign = held((0..100_000).map(|i| row(i, "Z", "Images")).collect());
        for budget in [1, 7, 50, MAX_STEP_ROWS] {
            complete_walk_with_budget(&report, &images, budget, &images_expected);
            complete_walk_with_budget(&report, &documents, budget, &documents_expected);
            complete_walk_with_budget(&report, &all, budget, &all_expected);
            complete_walk_with_budget(&report, &audio, budget, &[]);
            complete_walk_with_budget(&foreign, &images, budget, &[]);
        }
    }

    #[test]
    fn incremental_raw_page_roundtrip_and_atomic_lookahead_completion() {
        let scope = scope(UndeleteCategoryFilter::Images);
        let report = held((0..51).map(|i| row(i, "C", "Images")).collect());
        let mut session = PageSession::open(&report, scope.clone()).unwrap();
        let tick = token(&scope, 1);
        session
            .begin(&report, &scope, tick, PageRequest::First)
            .unwrap();
        assert_eq!(
            session.step(&report, &scope, tick, 50),
            SliceResult::Pending { examined: 50 }
        );
        assert_eq!(session.pending.as_ref().unwrap().partial.len, PAGE_ROWS);
        assert!(session.committed_page(&report, &scope).is_none());
        assert_eq!(
            session.step(&report, &scope, tick, 1),
            SliceResult::Committed { examined: 1 }
        );
        let first = session.committed_page(&report, &scope).unwrap().clone();
        assert_eq!(first.ordinals(), &(1..=50).collect::<Vec<_>>());
        assert_eq!(first.next_request(), Some(PageRequest::After(50)));
        let mut request_id = 1;
        let last_forward = complete_request(
            &mut session,
            &report,
            &scope,
            &mut request_id,
            first.next_request().unwrap(),
            1,
        );
        assert_eq!(last_forward.ordinals(), &[51]);
        assert_eq!(
            complete_request(
                &mut session,
                &report,
                &scope,
                &mut request_id,
                last_forward.previous_request().unwrap(),
                7,
            ),
            first
        );
        let last = complete_request(
            &mut session,
            &report,
            &scope,
            &mut request_id,
            PageRequest::Last,
            50,
        );
        assert_eq!(last.ordinals(), &(2..=51).collect::<Vec<_>>());
        let initial = complete_request(
            &mut session,
            &report,
            &scope,
            &mut request_id,
            last.previous_request().unwrap(),
            1,
        );
        assert_eq!(initial.ordinals(), &[1]);
        assert_eq!(
            complete_request(
                &mut session,
                &report,
                &scope,
                &mut request_id,
                initial.next_request().unwrap(),
                MAX_STEP_ROWS,
            ),
            last
        );

        let report = held((0..50).map(|i| row(i, "C", "Images")).collect());
        let mut session = PageSession::open(&report, scope.clone()).unwrap();
        session
            .begin(&report, &scope, tick, PageRequest::First)
            .unwrap();
        assert_eq!(
            session.step(&report, &scope, tick, 50),
            SliceResult::Committed { examined: 50 }
        );
        assert_eq!(
            session
                .committed_page(&report, &scope)
                .unwrap()
                .next_request(),
            None
        );
    }

    #[test]
    fn incremental_raw_page_cancel_and_stale_request_preserve_only_committed_page() {
        let report = held((0..250).map(|i| row(i, "C", "Images")).collect());
        let scope = scope(UndeleteCategoryFilter::Images);
        let mut session = PageSession::open(&report, scope.clone()).unwrap();
        let mut request_id = 0;
        let first = complete_request(
            &mut session,
            &report,
            &scope,
            &mut request_id,
            PageRequest::First,
            50,
        );
        let old_tick = token(&scope, request_id);
        let next_tick = token(&scope, request_id + 1);
        session
            .begin(&report, &scope, next_tick, first.next_request().unwrap())
            .unwrap();
        let start = session.pending.as_ref().unwrap().cursor;
        for bad_budget in [0, MAX_STEP_ROWS + 1, usize::MAX] {
            assert_eq!(
                session.step(&report, &scope, next_tick, bad_budget),
                SliceResult::InvalidBudget
            );
            assert_eq!(session.pending.as_ref().unwrap().cursor, start);
        }
        assert_eq!(
            session.step(&report, &scope, next_tick, 7),
            SliceResult::Pending { examined: 7 }
        );
        let cursor = session.pending.as_ref().unwrap().cursor;
        assert_eq!(
            session.step(&report, &scope, old_tick, 50),
            SliceResult::IgnoredStaleRequest
        );
        assert_eq!(
            session.cancel(&report, &scope, old_tick),
            CancelResult::IgnoredStaleRequest
        );
        assert_eq!(session.pending.as_ref().unwrap().cursor, cursor);
        assert_eq!(session.committed_page(&report, &scope), Some(&first));
        assert_eq!(
            session.cancel(&report, &scope, next_tick),
            CancelResult::Cancelled
        );
        assert!(!session.is_pending());
        assert_eq!(
            session.step(&report, &scope, next_tick, 50),
            SliceResult::IgnoredStaleRequest
        );
        assert_eq!(session.committed_page(&report, &scope), Some(&first));
        assert_eq!(
            session.begin(&report, &scope, next_tick, PageRequest::Last),
            Err(BeginError::StaleRequest)
        );
        let replacement_tick = token(&scope, next_tick.request_id + 1);
        session
            .begin(
                &report,
                &scope,
                replacement_tick,
                first.next_request().unwrap(),
            )
            .unwrap();
        assert_eq!(
            session.step(&report, &scope, replacement_tick, 7),
            SliceResult::Pending { examined: 7 }
        );
        let cursor = session.pending.as_ref().unwrap().cursor;
        let newer_tick = token(&scope, replacement_tick.request_id + 1);
        let mut wrong_token = newer_tick;
        wrong_token.revision += 1;
        assert_eq!(
            session.begin(&report, &scope, wrong_token, PageRequest::Last),
            Err(BeginError::StaleRequest)
        );
        assert_eq!(
            session.begin(&report, &scope, newer_tick, PageRequest::After(0)),
            Err(BeginError::Page(PageError::InvalidAnchor))
        );
        assert_eq!(session.pending.as_ref().unwrap().cursor, cursor);
        // A valid new request supersedes a still-pending one, not the
        // committed page. Both older queued ticks remain harmless.
        session
            .begin(&report, &scope, newer_tick, PageRequest::Last)
            .unwrap();
        for stale in [next_tick, replacement_tick] {
            assert_eq!(
                session.step(&report, &scope, stale, 50),
                SliceResult::IgnoredStaleRequest
            );
        }
        assert_eq!(session.committed_page(&report, &scope), Some(&first));
        assert_eq!(
            session.step(&report, &scope, newer_tick, 51),
            SliceResult::Committed { examined: 51 }
        );
        assert_eq!(
            session.committed_page(&report, &scope).unwrap().ordinals(),
            &(201..=250).collect::<Vec<_>>()
        );

        let mut session = PageSession::open(&report, scope.clone()).unwrap();
        let tick = token(&scope, u64::MAX);
        session
            .begin(&report, &scope, tick, PageRequest::First)
            .unwrap();
        assert_eq!(
            session.cancel(&report, &scope, tick),
            CancelResult::Cancelled
        );
        assert_eq!(
            session.begin(&report, &scope, token(&scope, 0), PageRequest::First),
            Err(BeginError::StaleRequest)
        );
        assert!(session.committed_page(&report, &scope).is_none());
    }

    #[test]
    fn incremental_raw_page_actual_scope_retirement_drops_pending_and_prior() {
        let report = held((0..100).map(|i| row(i, "C", "Images")).collect());
        let scope = scope(UndeleteCategoryFilter::Images);
        let replacement = held((0..100).map(|i| row(i, "C", "Documents")).collect());
        // Same length and IDs do not establish an epoch. Actual current
        // epoch/revision changes must retire even before a delayed tick.
        assert_eq!(report.files.len(), replacement.files.len());
        assert_eq!(report.files[0].id, replacement.files[0].id);
        let mut new_epoch = scope.clone();
        new_epoch.report_epoch += 1;
        let mut new_revision = scope.clone();
        new_revision.revision += 1;
        let mut new_filter = scope.clone();
        new_filter.filter = UndeleteCategoryFilter::Documents;
        let mut new_source = scope.clone();
        new_source.source = "Z".into();
        for (actual, actual_report) in [
            (&new_epoch, &replacement),
            (&new_revision, &report),
            (&new_filter, &report),
            (&new_source, &report),
        ] {
            let mut session = PageSession::open(&report, scope.clone()).unwrap();
            let mut request_id = 0;
            let first = complete_request(
                &mut session,
                &report,
                &scope,
                &mut request_id,
                PageRequest::First,
                50,
            );
            let old = token(&scope, request_id + 1);
            session
                .begin(&report, &scope, old, first.next_request().unwrap())
                .unwrap();
            assert_eq!(
                session.step(&report, &scope, old, 1),
                SliceResult::Pending { examined: 1 }
            );
            assert_eq!(
                session.step(actual_report, actual, old, 1),
                SliceResult::RetiredScope
            );
            assert!(!session.is_pending());
            assert!(session.committed_page(actual_report, actual).is_none());
            assert_eq!(
                session.begin(&report, &scope, token(&scope, 9), PageRequest::First),
                Err(BeginError::RetiredScope)
            );
        }

        let mut session = PageSession::open(&report, scope.clone()).unwrap();
        let mut request_id = 0;
        complete_request(
            &mut session,
            &report,
            &scope,
            &mut request_id,
            PageRequest::First,
            50,
        );
        // Even before a continuation arrives, current-page access checks
        // the supplied current scope and never returns a stale page.
        assert!(session.committed_page(&replacement, &new_epoch).is_none());
        assert!(session.retired);

        let mut session = PageSession::open(&report, scope.clone()).unwrap();
        let tick = token(&scope, 1);
        session
            .begin(&report, &scope, tick, PageRequest::First)
            .unwrap();
        assert_eq!(
            session.cancel(&replacement, &new_epoch, tick),
            CancelResult::RetiredScope
        );
        assert!(!session.is_pending());

        let mut wrong_drive = held((0..100).map(|i| row(i, "C", "Images")).collect());
        wrong_drive.drive_letter = "Z".into();
        let mut session = PageSession::open(&report, scope.clone()).unwrap();
        session
            .begin(&report, &scope, tick, PageRequest::First)
            .unwrap();
        assert_eq!(
            session.step(&wrong_drive, &scope, tick, 1),
            SliceResult::RetiredScope
        );
        assert!(session.committed_page(&wrong_drive, &scope).is_none());

        let shortened = held((0..99).map(|i| row(i, "C", "Images")).collect());
        let mut session = PageSession::open(&report, scope.clone()).unwrap();
        let mut request_id = 0;
        complete_request(
            &mut session,
            &report,
            &scope,
            &mut request_id,
            PageRequest::First,
            50,
        );
        assert!(session.committed_page(&shortened, &scope).is_none());
        assert!(session.retired);

        let mut session = PageSession::open(&report, scope.clone()).unwrap();
        let mut request_id = 0;
        complete_request(
            &mut session,
            &report,
            &scope,
            &mut request_id,
            PageRequest::First,
            50,
        );
        session
            .begin(&report, &scope, token(&scope, 2), PageRequest::Last)
            .unwrap();
        session.retire();
        assert_eq!(
            session.step(&report, &scope, token(&scope, 2), 50),
            SliceResult::RetiredScope
        );
        assert!(session.committed_page(&report, &scope).is_none());
    }

    #[test]
    fn incremental_raw_page_boundary_and_invalid_anchor_do_not_replace_prior() {
        let report = held(vec![
            row(0, "C", "Images"),
            row(1, "Z", "Images"),
            row(2, "C", "Documents"),
            row(3, "C", "image"),
        ]);
        let scope = scope(UndeleteCategoryFilter::Images);
        let mut session = PageSession::open(&report, scope.clone()).unwrap();
        let mut request_id = 0;
        let first = complete_request(
            &mut session,
            &report,
            &scope,
            &mut request_id,
            PageRequest::First,
            1,
        );
        for invalid in [0, 2, 3, 5, usize::MAX] {
            for request in [PageRequest::After(invalid), PageRequest::Before(invalid)] {
                assert_eq!(
                    session.begin(&report, &scope, token(&scope, 2), request),
                    Err(BeginError::Page(PageError::InvalidAnchor))
                );
                assert_eq!(session.committed_page(&report, &scope), Some(&first));
                assert!(!session.is_pending());
            }
        }
        for (request_id, request) in [(2, PageRequest::Before(1)), (3, PageRequest::After(4))] {
            let tick = token(&scope, request_id);
            session.begin(&report, &scope, tick, request).unwrap();
            assert_eq!(
                session.step(&report, &scope, tick, 1),
                SliceResult::Boundary { examined: 0 }
            );
            assert_eq!(session.committed_page(&report, &scope), Some(&first));
            assert!(!session.is_pending());
        }
        let mut foreign = held(Vec::new());
        foreign.drive_letter = "Z".into();
        assert!(matches!(
            PageSession::open(&foreign, scope),
            Err(PageError::ReportOutOfScope)
        ));
    }
}
