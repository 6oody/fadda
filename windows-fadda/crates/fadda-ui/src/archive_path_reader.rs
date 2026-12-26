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

fn token_units(c: char) -> usize {
    if escaped(c) {
        format!("\\u{{{:x}}}", u32::from(c)).len()
    } else {
        c.len_utf16()
    }
}

pub(crate) fn display_fragment(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if escaped(c) {
                format!("\\u{{{:x}}}", u32::from(c))
            } else {
                c.to_string()
            }
        })
        .collect()
}

pub(crate) fn is_long(raw: &str) -> bool {
    let mut units = 0;
    for c in raw.chars() {
        units += token_units(c);
        if units > SHORT_DISPLAY_UNITS {
            return true;
        }
    }
    false
}

fn has_drive_root(raw: &str) -> bool {
    let b = raw.as_bytes();
    b.len() >= 4 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}

fn bounded_prefix(raw: &str, max_units: usize) -> (&str, bool) {
    let mut units = 0;
    for (index, c) in raw.char_indices() {
        units += token_units(c);
        if units > max_units {
            return (&raw[..index], true);
        }
    }
    (raw, false)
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
            let mut piece_start = start;
            let mut units = 0;
            for (relative, c) in component.char_indices() {
                let size = token_units(c);
                if units + size > PAGE_DISPLAY_UNITS {
                    ranges.push((piece_start, start + relative, units));
                    piece_start = start + relative;
                    units = 0;
                }
                units += size;
            }
            ranges.push((piece_start, end, units));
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
