//! Shared read-only fixture bitset. No runtime callers or filesystem access.

const GROUPS: usize = 500;
const FILES_PER_GROUP: usize = 100;
pub(crate) const EXPECTED: usize = GROUPS * FILES_PER_GROUP;
const LOGICAL_BYTES: u64 = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum End {
    Exhausted,
    Unfinished,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Receipt {
    pub(crate) matched: usize,
    pub(crate) missing: usize,
    pub(crate) unexpected: usize,
    pub(crate) duplicates: usize,
    pub(crate) wrong_length: usize,
    pub(crate) input_errors: usize,
    pub(crate) end: End,
}

impl Receipt {
    pub(crate) fn verified(&self) -> bool {
        self.end == End::Exhausted
            && self.missing == 0
            && self.unexpected == 0
            && self.duplicates == 0
            && self.wrong_length == 0
            && self.input_errors == 0
    }
}

pub(crate) struct Witness {
    pub(crate) seen: [u8; EXPECTED.div_ceil(8)],
    matched: usize,
    unexpected: usize,
    duplicates: usize,
    wrong_length: usize,
    input_errors: usize,
}

impl Witness {
    pub(crate) fn new() -> Self {
        Self {
            seen: [0; EXPECTED.div_ceil(8)],
            matched: 0,
            unexpected: 0,
            duplicates: 0,
            wrong_length: 0,
            input_errors: 0,
        }
    }

    pub(crate) fn observe(&mut self, row: Result<(&str, u64), ()>) {
        let Ok((relative, logical_len)) = row else {
            self.record_input_errors(1);
            return;
        };
        self.observe_index(grid_index(relative), logical_len);
    }

    pub(crate) fn observe_index(&mut self, index: Option<usize>, logical_len: u64) {
        let Some(index) = index else {
            self.unexpected = self.unexpected.saturating_add(1);
            return;
        };
        if logical_len != LOGICAL_BYTES {
            self.wrong_length = self.wrong_length.saturating_add(1);
            return;
        }
        let byte = &mut self.seen[index / 8];
        let mask = 1u8 << (index % 8);
        if *byte & mask != 0 {
            self.duplicates = self.duplicates.saturating_add(1);
        } else {
            *byte |= mask;
            self.matched += 1;
        }
    }

    pub(crate) fn record_input_errors(&mut self, count: usize) {
        self.input_errors = self.input_errors.saturating_add(count);
    }

    pub(crate) fn finish(self, end: End) -> Receipt {
        Receipt {
            matched: self.matched,
            missing: EXPECTED - self.matched,
            unexpected: self.unexpected,
            duplicates: self.duplicates,
            wrong_length: self.wrong_length,
            input_errors: self.input_errors,
            end,
        }
    }
}

fn decimal3(s: &str) -> Option<usize> {
    let [a, b, c] = *s.as_bytes() else {
        return None;
    };
    [a, b, c]
        .iter()
        .all(u8::is_ascii_digit)
        .then(|| usize::from(a - b'0') * 100 + usize::from(b - b'0') * 10 + usize::from(c - b'0'))
}

pub(crate) fn grid_index(path: &str) -> Option<usize> {
    if path.len() != "g000/item-000.bin".len() {
        return None;
    }
    let (group, file) = path.split_once('/')?;
    grid_index_components(group, file)
}

pub(crate) fn grid_index_components(group: &str, file: &str) -> Option<usize> {
    let group = decimal3(group.strip_prefix('g')?)?;
    let file = decimal3(file.strip_prefix("item-")?.strip_suffix(".bin")?)?;
    (group < GROUPS && file < FILES_PER_GROUP).then_some(group * FILES_PER_GROUP + file)
}
