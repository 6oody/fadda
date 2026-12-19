//! Test-only, untimed exact-name witness for the ordinary scale50k grid in
//! scripts/assert_recommendations_scale_ci.ps1. Input is a fabricated stream of
//! accepted entries relative to the owned grid, with '/' as the separator.
//! Profile labels and the separate A/B hardlink fixture are not grid input.
//! The paired adapter also replays absolute Windows paths and opaque mocked
//! volume bindings. A live caller would need independently verified bindings,
//! actual accepted rows from each grid, and real end-of-enumeration signals.
//! No files are opened here, and seed verification is not walker coverage.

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
        self.observe_index(grid_index(relative), logical_len);
    }

    fn observe_index(&mut self, index: Option<usize>, logical_len: u64) {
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
    grid_index_components(group, file)
}

fn grid_index_components(group: &str, file: &str) -> Option<usize> {
    let group = decimal3(group.strip_prefix('g')?)?;
    let file = decimal3(file.strip_prefix("item-")?.strip_suffix(".bin")?)?;
    (group < GROUPS && file < FILES_PER_GROUP).then_some(group * FILES_PER_GROUP + file)
}

/// A fixture fact supplied by the test, never inferred from a path or a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FixtureVolume(u128);

const GRID_BINDINGS: [(FixtureVolume, &str); 2] = [
    (
        FixtureVolume(0x23c00ff411),
        r"X:\Users\fadda-recs-a\documents\fadda-scale-noise\",
    ),
    (
        FixtureVolume(0x77500dd834),
        r"Y:\Users\fadda-recs-b\documents\fadda-scale-noise\",
    ),
];

/// The receiving lane is part of the job, not chosen by the observed row.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lane {
    X,
    Y,
}

impl Lane {
    fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
        }
    }
}

struct ScopedWitness {
    coverage: Witness,
    wrong_binding: usize,
}

struct ScopedReceipt {
    coverage: Receipt,
    wrong_binding: usize,
}

impl ScopedReceipt {
    fn verified(&self) -> bool {
        self.wrong_binding == 0 && self.coverage.verified()
    }
}

struct TwoVolumeWitness([ScopedWitness; 2]);

impl TwoVolumeWitness {
    fn new() -> Self {
        Self(std::array::from_fn(|_| ScopedWitness {
            coverage: Witness::new(),
            wrong_binding: 0,
        }))
    }

    fn observe(&mut self, lane: Lane, volume: FixtureVolume, path: &str, logical_len: u64) {
        let (required_volume, prefix) = GRID_BINDINGS[lane.index()];
        let witness = &mut self.0[lane.index()];
        // This is the ordinary hardlink-free grid only, not the entire profile.
        // The trailing separator makes the root comparison component-exact.
        let Some(relative) = path
            .strip_prefix(prefix)
            .filter(|_| volume == required_volume)
        else {
            witness.wrong_binding = witness.wrong_binding.saturating_add(1);
            return;
        };
        let slot = relative
            .split_once('\\')
            .and_then(|(group, file)| grid_index_components(group, file));
        witness.coverage.observe_index(slot, logical_len);
    }

    fn finish(self, ends: [End; 2]) -> [ScopedReceipt; 2] {
        let [x, y] = self.0;
        let [x_end, y_end] = ends;
        let finish = |row: ScopedWitness, end| ScopedReceipt {
            coverage: row.coverage.finish(end),
            wrong_binding: row.wrong_binding,
        };
        [finish(x, x_end), finish(y, y_end)]
    }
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

fn replay_two_grids(
    mut edit: impl FnMut(Lane, usize, &mut FixtureVolume, &mut String),
) -> [ScopedReceipt; 2] {
    let mut witness = TwoVolumeWitness::new();
    let mut totals = [(0usize, 0u64); 2];
    for slot in (0..EXPECTED).rev() {
        for lane in [Lane::Y, Lane::X] {
            let (mut volume, prefix) = GRID_BINDINGS[lane.index()];
            let mut path = format!(r"{prefix}g{:03}\item-{:03}.bin", slot / 100, slot % 100);
            edit(lane, slot, &mut volume, &mut path);
            witness.observe(lane, volume, &path, 1024);
            totals[lane.index()].0 += 1;
            totals[lane.index()].1 += 1024;
        }
    }
    // All replay variants preserve the same independent aggregate counts.
    assert_eq!(totals, [(50_000, 51_200_000); 2]);
    witness.finish([End::Exhausted; 2])
}

#[test]
fn identical_grid_names_are_credited_to_their_intended_volume_only() {
    let reports = replay_two_grids(|_, _, _, _| {});
    for report in reports {
        assert_eq!(report.coverage.matched, 50_000);
        assert!(report.verified());
    }
}

#[test]
fn same_relative_name_with_wrong_volume_or_grid_root_cannot_fill_a_slot() {
    let [x, y] = replay_two_grids(|lane, slot, volume, path| {
        if slot != 31_142 {
            return;
        }
        match lane {
            Lane::X => *volume = GRID_BINDINGS[Lane::Y.index()].0,
            Lane::Y => {
                // Same expected volume and suffix, but a sibling of the required root.
                *path = path.replacen("fadda-scale-noise\\", "fadda-scale-noise-backup\\", 1);
            }
        }
    });
    for report in [x, y] {
        assert_eq!(report.wrong_binding, 1);
        assert_eq!(report.coverage.matched, 49_999);
        assert_eq!(report.coverage.missing, 1);
        assert_eq!(report.coverage.unexpected, 0);
        assert!(!report.verified());
    }
}

#[test]
fn correctly_bound_equal_size_wrong_leaf_does_not_pass_the_pair() {
    let [x, y] = replay_two_grids(|lane, slot, _, path| {
        if lane == Lane::Y && slot == 31_142 {
            *path = path.replacen("item-042.bin", "item-142.bin", 1);
        }
    });
    assert!(x.verified());
    assert_eq!(y.wrong_binding, 0);
    assert_eq!((y.coverage.missing, y.coverage.unexpected), (1, 1));
    assert!(!y.verified());
}
