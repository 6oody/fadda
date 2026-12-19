//! Test-only, untimed exact-name witness for the ordinary scale50k grid in
//! scripts/assert_recommendations_scale_ci.ps1. Input is a fabricated stream of
//! accepted entries relative to the owned grid, with '/' as the separator.
//! Profile labels and the separate A/B hardlink fixture are not grid input.
//! No files are opened here. A future adapter must supply accepted rows and a
//! real end-of-enumeration signal; seed verification alone is not that adapter.

const GROUPS: usize = 500;
const FILES_PER_GROUP: usize = 100;
const EXPECTED: usize = GROUPS * FILES_PER_GROUP;
const LOGICAL_BYTES: u64 = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum End {
    Exhausted,
    Unfinished,
}

#[derive(Debug, Eq, PartialEq)]
struct Receipt {
    matched: usize,
    missing: usize,
    unexpected: usize,
    duplicates: usize,
    wrong_length: usize,
    input_errors: usize,
    end: End,
}

impl Receipt {
    fn verified(&self) -> bool {
        self.end == End::Exhausted
            && self.missing == 0
            && self.unexpected == 0
            && self.duplicates == 0
            && self.wrong_length == 0
            && self.input_errors == 0
    }
}

struct Witness {
    seen: [u8; EXPECTED.div_ceil(8)],
    matched: usize,
    unexpected: usize,
    duplicates: usize,
    wrong_length: usize,
    input_errors: usize,
}

impl Witness {
    fn new() -> Self {
        Self {
            seen: [0; EXPECTED.div_ceil(8)],
            matched: 0,
            unexpected: 0,
            duplicates: 0,
            wrong_length: 0,
            input_errors: 0,
        }
    }

    fn observe(&mut self, row: Result<(&str, u64), ()>) {
        let Ok((relative, logical_len)) = row else {
            self.input_errors = self.input_errors.saturating_add(1);
            return;
        };
        let Some(index) = grid_index(relative) else {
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

    fn finish(self, end: End) -> Receipt {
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

fn grid_index(path: &str) -> Option<usize> {
    if path.len() != "g000/item-000.bin".len() {
        return None;
    }
    let (group, file) = path.split_once('/')?;
    let group = decimal3(group.strip_prefix('g')?)?;
    let file = decimal3(file.strip_prefix("item-")?.strip_suffix(".bin")?)?;
    (group < GROUPS && file < FILES_PER_GROUP).then_some(group * FILES_PER_GROUP + file)
}

fn feed_grid(witness: &mut Witness, replacement: Option<(usize, &str)>) -> (usize, u64) {
    let mut file_count = 0;
    let mut logical_bytes = 0;
    for slot in (0..EXPECTED).rev() {
        let default = format!("g{:03}/item-{:03}.bin", slot / 100, slot % 100);
        let relative = replacement
            .filter(|(replace_slot, _)| *replace_slot == slot)
            .map_or(default.as_str(), |(_, relative)| relative);
        witness.observe(Ok((relative, 1024)));
        file_count += 1;
        logical_bytes += 1024;
    }
    (file_count, logical_bytes)
}

#[test]
fn exact_grid_needs_every_leaf_and_explicit_end() {
    let mut witness = Witness::new();
    assert_eq!(witness.seen.len(), 6_250);
    assert_eq!(feed_grid(&mut witness, None), (50_000, 51_200_000));
    let receipt = witness.finish(End::Exhausted);
    assert_eq!(receipt.matched, 50_000);
    assert!(receipt.verified());

    let mut witness = Witness::new();
    feed_grid(&mut witness, None);
    let receipt = witness.finish(End::Unfinished);
    assert_eq!(receipt.missing, 0);
    assert!(!receipt.verified());
}

#[test]
fn equal_size_and_extension_in_same_directory_do_not_establish_coverage() {
    const SLOT: usize = 311 * 100 + 42;
    let expected_name = "g311/item-042.bin";
    let mut witness = Witness::new();
    let unexpected_name = "g311/item-142.bin";
    assert_eq!(
        expected_name.rsplit_once('/').unwrap().0,
        unexpected_name.rsplit_once('/').unwrap().0
    );
    assert_eq!(
        expected_name.rsplit_once('.').unwrap().1,
        unexpected_name.rsplit_once('.').unwrap().1
    );
    assert_eq!(
        feed_grid(&mut witness, Some((SLOT, unexpected_name))),
        (50_000, 51_200_000)
    );
    let receipt = witness.finish(End::Exhausted);
    assert_eq!((receipt.missing, receipt.unexpected), (1, 1));
    assert!(!receipt.verified());

    let mut witness = Witness::new();
    assert_eq!(
        feed_grid(&mut witness, Some((SLOT, "g311/item-043.bin"))),
        (50_000, 51_200_000)
    );
    let receipt = witness.finish(End::Exhausted);
    assert_eq!((receipt.missing, receipt.duplicates), (1, 1));
    assert!(!receipt.verified());
}

#[test]
fn wrong_length_and_input_error_cannot_be_hidden_by_subsequent_valid_rows() {
    let mut witness = Witness::new();
    witness.observe(Ok(("g000/item-000.bin", 1023)));
    witness.observe(Err(()));
    feed_grid(&mut witness, None);
    let receipt = witness.finish(End::Exhausted);
    assert_eq!(receipt.missing, 0);
    assert_eq!((receipt.wrong_length, receipt.input_errors), (1, 1));
    assert!(!receipt.verified());
}

#[test]
fn only_exact_bounded_relative_fixture_spelling_is_accepted() {
    assert_eq!(grid_index("g000/item-000.bin"), Some(0));
    assert_eq!(grid_index("g499/item-099.bin"), Some(EXPECTED - 1));
    for path in [
        "g500/item-000.bin",
        "g000/item-100.bin",
        "g000/item-00A.bin",
        "g00é/item-000.bin",
        "g000/item-000.BIN",
        "g000\\item-000.bin",
        "g000/./item-000.bin",
        "g000/../item-000.bin",
        "X:/g000/item-000.bin",
        "/g000/item-000.bin",
        "g000/hardlink-parity.bin",
    ] {
        assert_eq!(grid_index(path), None);
    }
}
