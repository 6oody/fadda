//! Local, read-only presentation of an already-observed configured path.
//! Never opens a path, chooses a source, or changes archive authority.

pub(crate) const SHORT_DISPLAY_UNITS: usize = 80;
const SUMMARY_NAME_UNITS: usize = 40;
#[cfg(any(windows, test))]
pub(crate) const PAGE_DISPLAY_UNITS: usize = 192;
#[cfg(any(windows, test))]
pub(crate) const PAGE_PIECES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchivePathRow {
    Documents,
    Desktop,
    Pictures,
}

impl ArchivePathRow {
    pub(crate) const ALL: [Self; 3] = [Self::Documents, Self::Desktop, Self::Pictures];

    pub(crate) fn index(self) -> usize {
        match self {
            Self::Documents => 0,
            Self::Desktop => 1,
            Self::Pictures => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchivePathCommand {
    Open,
    First,
    Previous,
    Next,
    Last,
    Close,
}

// Keep Archive observations display-only. Escape controls and explicit bidi
// formatting marks without altering the original path or pager ranges.
fn escaped(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}')
        || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

// A small, explicit set of common Arabic diacritics, not general Unicode
// grapheme segmentation. At a fragment/component start, render these marks
// visibly rather than presenting them attached to an unrelated glyph.
fn common_arabic_mark(c: char) -> bool {
    matches!(c, '\u{064b}'..='\u{065f}' | '\u{0670}')
}

fn fragment_escapes(c: char, leading: bool) -> bool {
    escaped(c) || (leading && common_arabic_mark(c))
}

fn next_leading(c: char, leading: bool) -> bool {
    c == '\\' || (leading && common_arabic_mark(c))
}

fn token_units(c: char, leading: bool) -> usize {
    if fragment_escapes(c, leading) {
        format!("\\u{{{:x}}}", u32::from(c)).len()
    } else {
        c.len_utf16()
    }
}

pub(crate) fn display_fragment(raw: &str) -> String {
    use std::fmt::Write as _;

    // The visible spelling never uses fewer UTF-8 bytes than the original.
    // Append directly instead of allocating a separate String for each scalar.
    let mut display = String::with_capacity(raw.len());
    let mut leading = true;
    for c in raw.chars() {
        let show_escape = fragment_escapes(c, leading);
        leading = next_leading(c, leading);
        if show_escape {
            write!(&mut display, "\\u{{{:x}}}", u32::from(c)).expect("String write");
        } else {
            display.push(c);
        }
    }
    // Escape expansion can grow the accumulator beyond the visible output.
    // Release that surplus without changing the ordinary exact-capacity case.
    if display.capacity() > display.len() {
        display.shrink_to_fit();
    }
    display
}

fn fragment_units(raw: &str) -> usize {
    let mut leading = true;
    raw.chars()
        .map(|c| {
            let units = token_units(c, leading);
            leading = next_leading(c, leading);
            units
        })
        .sum()
}

pub(crate) fn is_long(raw: &str) -> bool {
    let mut units = 0;
    let mut leading = true;
    for c in raw.chars() {
        units += token_units(c, leading);
        if units > SHORT_DISPLAY_UNITS {
            return true;
        }
        leading = next_leading(c, leading);
    }
    false
}

// Emit contiguous component byte ranges with their exact visible UTF-16 cost.
// Keep a base scalar and following recognized Arabic marks together when the
// group fits. An oversized group is split only on scalar/token boundaries;
// recognized marks starting a continuation are explicitly escaped. The
// callback can stop after the first range for bounded summary text.
fn display_ranges(raw: &str, max_units: usize, mut emit: impl FnMut(usize, usize, usize) -> bool) {
    debug_assert!(max_units >= 10);
    let mut chars = raw.char_indices().peekable();
    let mut piece_start = 0;
    let mut units = 0;
    let mut leading = true;
    while let Some((group_start, c)) = chars.next() {
        let mut group_end = group_start + c.len_utf8();
        while chars
            .peek()
            .is_some_and(|(_, following)| common_arabic_mark(*following))
        {
            let (index, mark) = chars.next().expect("peeked mark");
            group_end = index + mark.len_utf8();
        }
        let group = &raw[group_start..group_end];
        let group_units = fragment_units(group);
        if units > 0 && units + group_units > max_units {
            if !emit(piece_start, group_start, units) {
                return;
            }
            piece_start = group_start;
            units = 0;
            leading = true;
        }
        if group_units <= max_units {
            units += group_units;
            leading &= group.chars().all(common_arabic_mark);
        } else {
            for (relative, scalar) in group.char_indices() {
                let offset = group_start + relative;
                if units + token_units(scalar, leading) > max_units {
                    if !emit(piece_start, offset, units) {
                        return;
                    }
                    piece_start = offset;
                    units = 0;
                    leading = true;
                }
                units += token_units(scalar, leading);
                leading = next_leading(scalar, leading);
            }
        }
    }
    if units > 0 {
        emit(piece_start, raw.len(), units);
    }
}

/// Opaque recorded text uses the same local display engine, with its own
/// fixed visible UTF-16 budget. This is not PathReader admission.
pub(crate) const RECORDED_TEXT_DISPLAY_UNITS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OpaqueDisplayRange {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) display_units: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecordedRangeVisit {
    /// Exclusive byte end of the last delivered range, or zero if empty.
    pub(crate) delivered_end: usize,
    pub(crate) complete: bool,
}

/// Visit original UTF-8 byte ranges of already-held opaque recorded text.
/// The range contains no path authority or normalized/copyable path value.
/// Return false from the visitor to stop *after* the delivered range. A
/// stop on the final range is still complete; empty input is complete with
/// no callbacks. For dense runs (>2 consecutive recognized common Arabic
/// marks), make the run a separate span so its leading marks appear as
/// visible escape tokens. This is not general Unicode grapheme handling.
/// Use display_fragment on each original slice for display.
pub(crate) fn visit_recorded_text_ranges(
    raw: &str,
    mut emit: impl FnMut(OpaqueDisplayRange) -> bool,
) -> RecordedRangeVisit {
    let mut delivered_end = 0;
    {
        let mut visit_span = |from: usize, to: usize| {
            let mut keep_going = true;
            display_ranges(
                &raw[from..to],
                RECORDED_TEXT_DISPLAY_UNITS,
                |start, end, display_units| {
                    delivered_end = from + end;
                    keep_going = emit(OpaqueDisplayRange {
                        start: from + start,
                        end: from + end,
                        display_units,
                    });
                    keep_going
                },
            );
            keep_going
        };
        let mut chars = raw.char_indices().peekable();
        let mut span_start = 0;
        let mut keep_going = true;
        while let Some((start, c)) = chars.next() {
            if !common_arabic_mark(c) {
                continue;
            }
            let mut end = start + c.len_utf8();
            let mut marks = 1;
            while chars
                .peek()
                .is_some_and(|(_, next)| common_arabic_mark(*next))
            {
                let (index, mark) = chars.next().expect("peeked mark");
                end = index + mark.len_utf8();
                marks += 1;
            }
            if marks > 2 {
                if !visit_span(span_start, start) || !visit_span(start, end) {
                    keep_going = false;
                    break;
                }
                span_start = end;
            }
        }
        if keep_going {
            visit_span(span_start, raw.len());
        }
    }
    RecordedRangeVisit {
        delivered_end,
        complete: delivered_end == raw.len(),
    }
}

fn has_drive_root(raw: &str) -> bool {
    let b = raw.as_bytes();
    b.len() >= 4 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}

fn bounded_prefix(raw: &str, max_units: usize) -> (&str, bool) {
    let mut end = raw.len();
    display_ranges(raw, max_units, |_, range_end, _| {
        end = range_end;
        false
    });
    (&raw[..end], end < raw.len())
}

pub(crate) struct CompactPathSummary {
    pub(crate) root: String,
    pub(crate) last_name: String,
    pub(crate) name_shortened: bool,
}

pub(crate) fn compact_summary(raw: &str) -> Option<CompactPathSummary> {
    if !is_long(raw) || !has_drive_root(raw) || raw[3..].split('\\').any(str::is_empty) {
        return None;
    }
    let (_, last) = raw.rsplit_once('\\')?;
    if last.is_empty() {
        return None;
    }
    let (prefix, name_shortened) = bounded_prefix(last, SUMMARY_NAME_UNITS);
    Some(CompactPathSummary {
        root: display_fragment(&raw[..3]),
        last_name: display_fragment(prefix),
        name_shortened,
    })
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PathPiece {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) display_units: usize,
    // Root is zero; component ordinals begin at one.
    pub(crate) component: usize,
    pub(crate) part: usize,
    pub(crate) part_count: usize,
    // This is an actual original separator immediately after the last piece.
    pub(crate) separator_after: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct PathPage {
    pub(crate) pieces: Vec<PathPiece>,
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    display_units: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct PathReader {
    pages: Vec<PathPage>,
    current: usize,
}

impl PathReader {
    // Ranges only; never store a second copy of the original path.
    #[cfg(any(windows, test))]
    pub(crate) fn new(raw: &str) -> Option<Self> {
        if !is_long(raw) || !has_drive_root(raw) {
            return None;
        }
        let mut pages = Vec::<PathPage>::new();
        let mut add = |piece: PathPiece| {
            if pages.last().is_none_or(|page| {
                page.pieces.len() == PAGE_PIECES
                    || page.display_units + piece.display_units > PAGE_DISPLAY_UNITS
            }) {
                pages.push(PathPage {
                    pieces: Vec::new(),
                    display_units: 0,
                });
            }
            let page = pages.last_mut().expect("page created");
            page.display_units += piece.display_units;
            page.pieces.push(piece);
        };
        add(PathPiece {
            start: 0,
            end: 3,
            display_units: 3,
            component: 0,
            part: 0,
            part_count: 1,
            separator_after: false,
        });
        let mut start = 3;
        for (index, component) in raw[3..].split('\\').enumerate() {
            if component.is_empty() {
                return None;
            }
            let end = start + component.len();
            let separator_after = end < raw.len();
            let mut ranges = Vec::new();
            display_ranges(component, PAGE_DISPLAY_UNITS, |first, last, units| {
                ranges.push((start + first, start + last, units));
                true
            });
            let part_count = ranges.len();
            for (part, (start, end, display_units)) in ranges.into_iter().enumerate() {
                add(PathPiece {
                    start,
                    end,
                    display_units,
                    component: index + 1,
                    part,
                    part_count,
                    separator_after: separator_after && part + 1 == part_count,
                });
            }
            start = end + usize::from(separator_after);
        }
        Some(Self { pages, current: 0 })
    }

    pub(crate) fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub(crate) fn current(&self) -> usize {
        self.current
    }

    pub(crate) fn page(&self) -> &PathPage {
        &self.pages[self.current]
    }

    pub(crate) fn target(&self, command: ArchivePathCommand) -> Option<usize> {
        let target = match command {
            ArchivePathCommand::First => 0,
            ArchivePathCommand::Previous => self.current.checked_sub(1)?,
            ArchivePathCommand::Next => self.current.checked_add(1)?,
            ArchivePathCommand::Last => self.pages.len().checked_sub(1)?,
            ArchivePathCommand::Open | ArchivePathCommand::Close => return None,
        };
        (target < self.pages.len() && target != self.current).then_some(target)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn go(&mut self, command: ArchivePathCommand) -> bool {
        let Some(target) = self.target(command) else {
            return false;
        };
        self.current = target;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The exact pre-optimization projection: independent output oracle.
    fn old_display_fragment(raw: &str) -> String {
        let mut leading = true;
        raw.chars()
            .map(|c| {
                let show_escape = fragment_escapes(c, leading);
                leading = next_leading(c, leading);
                if show_escape {
                    format!("\\u{{{:x}}}", u32::from(c))
                } else {
                    c.to_string()
                }
            })
            .collect()
    }

    #[test]
    fn display_fragment_accumulator_preserves_exact_old_unicode_projection() {
        assert_eq!(display_fragment(""), old_display_fragment(""));
        assert_eq!(
            display_fragment("").capacity(),
            old_display_fragment("").capacity()
        );

        // Every Unicode scalar, including controls, marks and supplementary
        // characters; extra leading-state transitions for the special cases.
        for code in 0..=u32::from(char::MAX) {
            let Some(c) = char::from_u32(code) else {
                continue;
            };
            let mut utf8 = [0u8; 4];
            let raw = c.encode_utf8(&mut utf8);
            assert_eq!(display_fragment(raw), old_display_fragment(raw));
            if escaped(c) || common_arabic_mark(c) || c == '\\' {
                for before in ["", "A", "\\", "\u{0651}", "ع\u{0651}", "\\\u{064e}"] {
                    let raw = format!("{before}{c}\u{064e}🙂");
                    assert_eq!(display_fragment(&raw), old_display_fragment(&raw));
                }
            }
        }
        let dense_marks = "\u{064f}".repeat(32_767);
        let dense_controls = "\0".repeat(32_767);
        for raw in [
            r"\u{0}\u{200f}\u{651}",
            "ع\u{0651}ب\\\u{064e}🙂\u{fffd}",
            "\\\u{064e}\u{0651}\u{200f}\u{0000}",
            dense_marks.as_str(),
            dense_controls.as_str(),
        ] {
            assert_eq!(display_fragment(raw), old_display_fragment(raw));
        }
    }

    #[test]
    #[ignore = "explicit paired hosted Release projection benchmark"]
    fn display_fragment_accumulator_paired_projection_benchmark() {
        use std::hint::black_box;
        use std::time::Instant;

        const ROWS: usize = 128;
        const REPEATS: usize = 32;
        const PAIRS: usize = 9;
        #[inline(never)]
        fn elapsed(input: &[String], project: fn(&str) -> String) -> u128 {
            let start = Instant::now();
            let mut output_bytes = 0usize;
            for _ in 0..REPEATS {
                for raw in input {
                    let output = black_box(project(black_box(raw.as_str())));
                    output_bytes = output_bytes.wrapping_add(output.len());
                    black_box(&output);
                }
            }
            black_box(output_bytes);
            start.elapsed().as_nanos()
        }

        // 128 rows x two strings per scenario, no file or provider activity.
        for kind in ["ordinary", "mixed", "escape-heavy"] {
            let mut input = Vec::with_capacity(ROWS * 2);
            for i in 0..ROWS {
                let (label, path) = match kind {
                    "ordinary" => (
                        format!("{}-{i:03}", "a".repeat(140)),
                        format!(r"G:\Synthetic\{}{i:03}.faddabak", "folder\\".repeat(24)),
                    ),
                    "mixed" => (
                        format!("{}-{i:03}", "ع".repeat(140)),
                        format!(
                            r"G:\Synthetic\{}آخر-🙂-{i:03}.faddabak",
                            "مجلد\\".repeat(30)
                        ),
                    ),
                    _ => (
                        format!("{}-{i:03}", "\u{061c}\u{200f}ع\0".repeat(35)),
                        format!(
                            r"G:\Synthetic\{}{i:03}.faddabak",
                            "\\\u{0651}\u{202e}🙂\0".repeat(30)
                        ),
                    ),
                };
                input.extend([label, path]);
            }

            let mut old_capacity = 0usize;
            let mut new_capacity = 0usize;
            let mut old_max_capacity = 0usize;
            let mut new_max_capacity = 0usize;
            let mut output_bytes = 0usize;
            for raw in &input {
                let old = old_display_fragment(raw);
                let new = display_fragment(raw);
                assert_eq!(new, old);
                old_capacity += old.capacity();
                new_capacity += new.capacity();
                old_max_capacity = old_max_capacity.max(old.capacity());
                new_max_capacity = new_max_capacity.max(new.capacity());
                output_bytes += old.len();
            }
            // Warm both implementations, alternate every timed pair.
            black_box(elapsed(&input, old_display_fragment));
            black_box(elapsed(&input, display_fragment));
            let mut old_samples = [0u128; PAIRS];
            let mut new_samples = [0u128; PAIRS];
            for pair in 0..PAIRS {
                if pair % 2 == 0 {
                    old_samples[pair] = elapsed(&input, old_display_fragment);
                    new_samples[pair] = elapsed(&input, display_fragment);
                } else {
                    new_samples[pair] = elapsed(&input, display_fragment);
                    old_samples[pair] = elapsed(&input, old_display_fragment);
                }
                println!(
                    "ARCHIVE_FRAGMENT_PAIR kind={kind} pair={pair} old_ns={} new_ns={}",
                    old_samples[pair], new_samples[pair]
                );
            }
            old_samples.sort_unstable();
            new_samples.sort_unstable();
            println!(
                "ARCHIVE_FRAGMENT_BENCH kind={kind} rows={ROWS} strings={} repeats={REPEATS} pairs={PAIRS} scalars={} output_bytes={output_bytes} old_median_ns={} new_median_ns={} old_capacity={old_capacity} new_capacity={new_capacity} old_max_capacity={old_max_capacity} new_max_capacity={new_max_capacity}",
                input.len(), input.iter().map(|raw| raw.chars().count()).sum::<usize>(),
                old_samples[PAIRS / 2], new_samples[PAIRS / 2]
            );
        }
    }

    #[test]
    fn opaque_recorded_ranges_preserve_original_order_visible_budget_and_marks() {
        let inputs = [
            String::new(),
            "  relative?;\0\n\u{061c}\u{200e}\u{200f}🙂  ".into(),
            r"\\server\share\..\literal\u{651}\".into(),
            r"D:relative\..\not-a-validation-request".into(),
            format!("{}ع\u{0651}tail", "x".repeat(78)),
            format!("{}ع\u{0651}tail", "x".repeat(79)),
            format!("\\{}\u{200e}{}", "\u{064e}".repeat(300), "🙂".repeat(50)),
            format!("ع{}", "\u{0651}".repeat(32_766)),
            "\u{064f}".repeat(32_767),
            "\0".repeat(32_767),
        ];
        for raw in inputs {
            let mut cursor = 0;
            let mut reconstructed = String::new();
            let result = visit_recorded_text_ranges(&raw, |range| {
                assert_eq!(range.start, cursor);
                assert!(range.start < range.end && range.end <= raw.len());
                assert!(raw.is_char_boundary(range.start) && raw.is_char_boundary(range.end));
                let original = &raw[range.start..range.end];
                let visible = display_fragment(original);
                assert_eq!(visible.encode_utf16().count(), range.display_units);
                assert!((1..=RECORDED_TEXT_DISPLAY_UNITS).contains(&range.display_units));
                if original.chars().next().is_some_and(common_arabic_mark) {
                    assert!(visible.starts_with(r"\u{"));
                }
                reconstructed.push_str(original);
                cursor = range.end;
                true
            });
            assert_eq!(cursor, raw.len());
            assert_eq!(
                result,
                RecordedRangeVisit {
                    delivered_end: raw.len(),
                    complete: true,
                }
            );
            assert_eq!(reconstructed, raw);
        }

        for prefix in [78, 79] {
            let raw = format!("{}ع\u{0651}tail", "x".repeat(prefix));
            let mut segments = Vec::new();
            visit_recorded_text_ranges(&raw, |range| {
                segments.push(&raw[range.start..range.end]);
                true
            });
            assert_eq!(segments.len(), 2);
            assert!(segments.iter().any(|part| part.contains("ع\u{0651}")));
            assert_eq!(segments[0].ends_with("ع\u{0651}"), prefix == 78);
        }
    }

    #[test]
    fn opaque_recorded_range_visit_reports_only_delivered_prefix() {
        let raw = format!("{}ع\u{0651}{}🙂", "x".repeat(79), "\u{064e}".repeat(300));
        let mut full = Vec::new();
        let completed = visit_recorded_text_ranges(&raw, |range| {
            full.push(range);
            true
        });
        assert!(full.len() > 5);
        assert_eq!(completed.delivered_end, raw.len());
        assert!(completed.complete);
        for count in [1, 2, 5, full.len()] {
            let mut delivered = Vec::new();
            let status = visit_recorded_text_ranges(&raw, |range| {
                delivered.push(range);
                delivered.len() < count
            });
            assert_eq!(delivered.as_slice(), &full[..count]);
            assert_eq!(status.delivered_end, full[count - 1].end);
            assert_eq!(status.complete, count == full.len());
        }
        let once = visit_recorded_text_ranges("ع\u{0651}", |_| false);
        assert_eq!(once.delivered_end, "ع\u{0651}".len());
        assert!(once.complete);

        let empty = visit_recorded_text_ranges("", |_| panic!("empty text emits no range"));
        assert_eq!(
            empty,
            RecordedRangeVisit {
                delivered_end: 0,
                complete: true,
            }
        );
    }

    #[test]
    fn opaque_recorded_dense_mark_runs_use_visible_tokens_without_losing_raw_offsets() {
        let head = "headع";
        let dense = "\u{064e}".repeat(79);
        let raw = format!("{head}{dense}tail");
        let run_start = head.len();
        let run_end = run_start + dense.len();
        let mut ranges = Vec::new();
        let result = visit_recorded_text_ranges(&raw, |range| {
            ranges.push(range);
            true
        });
        assert!(result.complete);
        assert_eq!(result.delivered_end, raw.len());
        let mut cursor = 0;
        let mut reconstructed = String::new();
        let mut dense_count = 0;
        for range in &ranges {
            assert_eq!(range.start, cursor);
            let original = &raw[range.start..range.end];
            let escaped = display_fragment(original);
            assert_eq!(escaped.encode_utf16().count(), range.display_units);
            assert!(range.display_units <= RECORDED_TEXT_DISPLAY_UNITS);
            if range.start < run_end && range.end > run_start {
                assert!(range.start >= run_start && range.end <= run_end);
                let marks = original.chars().count();
                assert_eq!(escaped, r"\u{64e}".repeat(marks));
                dense_count += marks;
            }
            reconstructed.push_str(original);
            cursor = range.end;
        }
        assert_eq!(dense_count, 79);
        assert_eq!(reconstructed, raw);
        assert_eq!(cursor, raw.len());
        for stop in [1, 2, ranges.len() - 1, ranges.len()] {
            let mut delivered = Vec::new();
            let result = visit_recorded_text_ranges(&raw, |range| {
                delivered.push(range);
                delivered.len() < stop
            });
            assert_eq!(delivered.as_slice(), &ranges[..stop]);
            assert_eq!(result.delivered_end, ranges[stop - 1].end);
            assert_eq!(result.complete, stop == ranges.len());
        }
        for ordinary in ["ع\u{0651}", "ع\u{0651}\u{064e}"] {
            let mut ranges = Vec::new();
            visit_recorded_text_ranges(ordinary, |range| {
                ranges.push(range);
                true
            });
            assert_eq!(ranges.len(), 1);
            let range = ranges[0];
            assert_eq!(
                display_fragment(&ordinary[range.start..range.end]),
                ordinary
            );
        }
    }

    #[test]
    fn archive_path_reader_keeps_bounded_common_arabic_marks_with_base() {
        for mark in ['\u{064b}', '\u{0651}', '\u{065f}', '\u{0670}'] {
            for boundary in [190, 191] {
                let raw = format!(r"D:\{}ع{mark}tail", "x".repeat(boundary));
                let reader = PathReader::new(&raw).unwrap();
                let pieces: Vec<_> = reader
                    .pages
                    .iter()
                    .flat_map(|page| &page.pieces)
                    .filter(|piece| piece.component == 1)
                    .collect();
                assert_eq!(pieces.len(), 2);
                let expected = format!("ع{mark}");
                let base_at = raw.find('ع').unwrap();
                let containing = pieces
                    .iter()
                    .find(|piece| piece.start <= base_at && base_at < piece.end)
                    .unwrap();
                assert!(containing.end >= base_at + expected.len());
                assert!(raw[containing.start..containing.end].contains(expected.as_str()));
                assert_eq!(pieces[0].end == base_at, boundary == 191);
            }
            let fitting = format!(r"D:\{}\{}ع{mark}tail", "long".repeat(30), "x".repeat(38));
            let summary = compact_summary(&fitting).unwrap();
            assert_eq!(summary.last_name, format!("{}ع{mark}", "x".repeat(38)));
            assert!(summary.name_shortened);
            let crossing = format!(r"D:\{}\{}ع{mark}tail", "long".repeat(30), "x".repeat(39));
            let summary = compact_summary(&crossing).unwrap();
            assert_eq!(summary.last_name, "x".repeat(39));
            assert!(summary.name_shortened);
        }

        assert_eq!(
            display_fragment("D:\\\u{0651}\u{064e}ع\u{0651}"),
            r"D:\\u{651}\u{64e}عّ"
        );
        for component in [
            format!("ع{}", "\u{0651}".repeat(254)),
            format!("{}ع", "\u{064e}".repeat(254)),
            format!("{}\u{0670}end", "x".repeat(191)),
            format!("{}ع{}", "x".repeat(10), "\u{064f}".repeat(254)),
        ] {
            for limit in [SUMMARY_NAME_UNITS, PAGE_DISPLAY_UNITS] {
                let mut cursor = 0;
                let mut count = 0;
                display_ranges(&component, limit, |start, end, units| {
                    assert_eq!(start, cursor);
                    assert!(start < end && end <= component.len());
                    let part = &component[start..end];
                    assert_eq!(display_fragment(part).encode_utf16().count(), units);
                    assert!(units <= limit);
                    if part.chars().next().is_some_and(common_arabic_mark) {
                        assert!(display_fragment(part).starts_with(r"\u{"));
                    }
                    cursor = end;
                    count += 1;
                    true
                });
                assert_eq!(cursor, component.len());
                assert!(count > 1);
            }
        }
    }

    #[test]
    fn archive_path_reader_escapes_direction_marks_locally() {
        for (mark, token) in [
            ('\u{061c}', r"\u{61c}"),
            ('\u{200e}', r"\u{200e}"),
            ('\u{200f}', r"\u{200f}"),
        ] {
            let short = format!(r"D:\ع{mark}ب");
            assert_eq!(display_fragment(&short), format!(r"D:\ع{token}ب"));
            assert!(!is_long(&short));
            let boundary = format!(
                r"D:\{}{mark}",
                "x".repeat(SHORT_DISPLAY_UNITS - 3 - token.len())
            );
            assert!(!is_long(&boundary));
            assert!(is_long(&format!("{boundary}x")));

            let raw = format!(
                r"D:\{}{mark}end",
                "x".repeat(PAGE_DISPLAY_UNITS - token.len() + 1)
            );
            let reader = PathReader::new(&raw).unwrap();
            let mark_start = raw.find(mark).unwrap();
            let piece = reader
                .pages
                .iter()
                .flat_map(|page| &page.pieces)
                .find(|piece| piece.start <= mark_start && mark_start < piece.end)
                .unwrap();
            assert_eq!(piece.start, mark_start);
            assert_eq!(&raw[piece.start..piece.end], format!("{mark}end"));
            assert_eq!(
                display_fragment(&raw[piece.start..piece.end]),
                format!("{token}end")
            );
            assert_eq!(piece.display_units, token.len() + 3);

            let summarized = format!(r"D:\{}\{mark}صور", "x".repeat(100));
            assert_eq!(
                compact_summary(&summarized).unwrap().last_name,
                format!("{token}صور")
            );
        }
    }

    #[test]
    fn archive_path_reader_roundtrip_preserves_every_original_unit_and_escape_token() {
        let ordinary = format!(r"D:\Synthetic\{}مستندات", "folder\\".repeat(200));
        let escaped_and_supplementary = format!(
            r"E:\{}\آخر",
            "ع\u{202e}\u{061c}\u{200e}\u{200f}🙂e\u{301}".repeat(120)
        );
        let mut maximum = String::from(r"G:\");
        while maximum.len() + 129 < 32_767 {
            maximum.push_str(&"x".repeat(128));
            maximum.push('\\');
        }
        maximum.push_str(&"z".repeat(32_767 - maximum.len()));
        for raw in [&ordinary, &escaped_and_supplementary, &maximum] {
            let mut reader = PathReader::new(raw).expect("ordinary fabricated lexical shape");
            let summary = compact_summary(raw).expect("explicit compact summary");
            assert_eq!(summary.root, &raw[..3]);
            assert!(summary.last_name.encode_utf16().count() <= SUMMARY_NAME_UNITS);
            assert_eq!(reader.current(), 0);
            assert!(!reader.go(ArchivePathCommand::Previous));
            let mut reconstructed = String::new();
            let mut cursor = 0;
            for page in &reader.pages {
                assert!((1..=PAGE_PIECES).contains(&page.pieces.len()));
                assert!(page.display_units <= PAGE_DISPLAY_UNITS);
                for piece in &page.pieces {
                    assert_eq!(piece.start, cursor);
                    assert!(raw.is_char_boundary(piece.start) && raw.is_char_boundary(piece.end));
                    let original = &raw[piece.start..piece.end];
                    assert_eq!(
                        display_fragment(original).encode_utf16().count(),
                        piece.display_units
                    );
                    reconstructed.push_str(original);
                    cursor = piece.end;
                    if piece.separator_after {
                        assert_eq!(raw.as_bytes()[cursor], b'\\');
                        reconstructed.push('\\');
                        cursor += 1;
                    }
                }
            }
            assert_eq!(cursor, raw.len());
            assert_eq!(reconstructed, *raw);
            if reader.page_count() > 1 {
                assert!(reader.go(ArchivePathCommand::Last));
                assert!(!reader.go(ArchivePathCommand::Next));
                assert!(reader.go(ArchivePathCommand::First));
                assert!(!reader.go(ArchivePathCommand::Previous));
                assert!(reader.go(ArchivePathCommand::Next));
                assert_eq!(reader.current(), 1);
            }
        }
        assert!(!is_long(r"D:\Synthetic\صور"));
        assert!(compact_summary(r"D:\Synthetic\صور").is_none());
        assert!(PathReader::new("unsupported").is_none());
    }
}
