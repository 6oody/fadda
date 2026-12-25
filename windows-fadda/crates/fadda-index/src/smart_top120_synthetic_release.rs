//! Isolated synthetic computation benchmark; not a production ranking implementation.

use super::{is_system_protected_path_lower, largest_non_system_files, PersistentIndex};
use fadda_core::{IndexedFileEntry, SmartFileCategory};
use std::cmp::Reverse;
use std::hint::black_box;
use std::mem::size_of;
use std::path::PathBuf;
use std::time::Instant;

const K: usize = 120;
const ROUNDS: usize = 9;
const REPEATS: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lane {
    FullClone,
    UniqueTop,
    TieFallback,
}

#[derive(Debug, Default)]
struct CapacityReceipt {
    eligible: usize,
    cloned: usize,
    peak_vec_payload_bytes: usize,
    returned_vec_payload_bytes: usize,
}

fn owned_bytes(rows: &Vec<IndexedFileEntry>) -> usize {
    rows.capacity() * size_of::<IndexedFileEntry>()
        + rows
            .iter()
            .map(|f| f.name.capacity() + f.path.capacity())
            .sum::<usize>()
}

// Exact production largest_files projection, including its original unstable tie order.
fn baseline<const AUDIT: bool>(
    rows: &[IndexedFileEntry],
) -> (Vec<IndexedFileEntry>, Lane, CapacityReceipt) {
    let mut largest_files: Vec<IndexedFileEntry> = rows
        .iter()
        .filter(|f| {
            let pl = f.path.to_string_lossy().to_ascii_lowercase();
            !is_system_protected_path_lower(&pl)
        })
        .cloned()
        .collect();
    let mut receipt = CapacityReceipt::default();
    if AUDIT {
        receipt.eligible = largest_files.len();
        receipt.cloned = largest_files.len();
        receipt.peak_vec_payload_bytes = owned_bytes(&largest_files);
    }
    largest_files.sort_unstable_by_key(|a| Reverse(a.size_bytes));
    largest_files.truncate(K);
    if AUDIT {
        receipt.returned_vec_payload_bytes = owned_bytes(&largest_files);
    }
    (largest_files, Lane::FullClone, receipt)
}

// Borrow input identities, partition + sort only the selected prefix.
// Any selected/boundary tie uses original filtered order and the exact full-owned sort.
fn borrowed<const AUDIT: bool>(
    rows: &[IndexedFileEntry],
) -> (Vec<IndexedFileEntry>, Lane, CapacityReceipt) {
    if rows.len() <= K {
        return baseline::<AUDIT>(rows);
    }
    let original: Vec<&IndexedFileEntry> = rows
        .iter()
        .filter(|f| {
            let pl = f.path.to_string_lossy().to_ascii_lowercase();
            !is_system_protected_path_lower(&pl)
        })
        .collect();
    if original.len() <= K {
        let mut result: Vec<IndexedFileEntry> = original.iter().copied().cloned().collect();
        let mut receipt = CapacityReceipt::default();
        if AUDIT {
            receipt.eligible = result.len();
            receipt.cloned = result.len();
            receipt.peak_vec_payload_bytes =
                original.capacity() * size_of::<&IndexedFileEntry>() + owned_bytes(&result);
        }
        result.sort_unstable_by_key(|a| Reverse(a.size_bytes));
        if AUDIT {
            receipt.returned_vec_payload_bytes = owned_bytes(&result);
        }
        return (result, Lane::FullClone, receipt);
    }
    let mut work = original.clone();
    let k = K;
    let mut receipt = CapacityReceipt::default();
    let original_bytes = original.capacity() * size_of::<&IndexedFileEntry>();
    let work_bytes = work.capacity() * size_of::<&IndexedFileEntry>();
    if AUDIT {
        receipt.eligible = original.len();
        receipt.peak_vec_payload_bytes = original_bytes + work_bytes;
    }
    let (_, pivot, _) = work.select_nth_unstable_by_key(k, |f| Reverse(f.size_bytes));
    let boundary = pivot.size_bytes;
    work.truncate(k);
    work.sort_unstable_by_key(|f| Reverse(f.size_bytes));
    let unique = work.windows(2).all(|w| w[0].size_bytes > w[1].size_bytes)
        && work.last().is_some_and(|last| last.size_bytes > boundary);

    if unique {
        let result: Vec<IndexedFileEntry> = work.iter().copied().cloned().collect();
        if AUDIT {
            receipt.cloned = result.len();
            receipt.returned_vec_payload_bytes = owned_bytes(&result);
            receipt.peak_vec_payload_bytes =
                original_bytes + work_bytes + receipt.returned_vec_payload_bytes;
        }
        (result, Lane::UniqueTop, receipt)
    } else {
        drop(work);
        let mut result: Vec<IndexedFileEntry> = original.iter().copied().cloned().collect();
        if AUDIT {
            receipt.cloned = result.len();
            receipt.peak_vec_payload_bytes = receipt
                .peak_vec_payload_bytes
                .max(original_bytes + owned_bytes(&result));
        }
        result.sort_unstable_by_key(|a| Reverse(a.size_bytes));
        result.truncate(K);
        if AUDIT {
            receipt.returned_vec_payload_bytes = owned_bytes(&result);
        }
        (result, Lane::TieFallback, receipt)
    }
}

#[derive(Clone, Copy)]
enum Sizes {
    Unique,
    BelowTie,
    SelectedTie,
    BoundaryTie,
    AllTie,
}

#[derive(Clone, Copy)]
enum Order {
    Increasing,
    Decreasing,
    Shuffled(u64),
}

fn rows(
    n: usize,
    sizes: Sizes,
    order: Order,
    protected_every: Option<usize>,
) -> Vec<IndexedFileEntry> {
    const MIB: u64 = 1024 * 1024;
    let mut out: Vec<_> = (0..n)
        .map(|i| {
            let rank = i as u64;
            let last = (n - 1) as u64;
            let value = match sizes {
                Sizes::BelowTie if i < n.saturating_sub(K + 2) => 1,
                Sizes::SelectedTie if i + 2 >= n => last,
                Sizes::BoundaryTie if i == n.saturating_sub(K + 1) => (n - K) as u64,
                Sizes::AllTie => 42,
                _ => rank,
            };
            let name = format!("file-{i:05}-بيانات-synthetic-{}.bin", "x".repeat(i % 19));
            let folder = if protected_every.is_some_and(|step| i.is_multiple_of(step)) {
                r"G:\Windows\System32\synthetic"
            } else {
                r"G:\Users\synthetic\مجلد\project"
            };
            IndexedFileEntry {
                path: PathBuf::from(folder).join(&name),
                name,
                size_bytes: value * MIB,
                mtime_secs: i as u64 * 17,
                parent_frn: (i % 211) as u64,
                category: SmartFileCategory::LargeForgotten,
            }
        })
        .collect();
    match order {
        Order::Increasing => {}
        Order::Decreasing => out.reverse(),
        Order::Shuffled(mut seed) => {
            for i in (1..out.len()).rev() {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let j = ((seed >> 32) as usize) % (i + 1);
                out.swap(i, j);
            }
        }
    }
    out
}

struct Case {
    label: &'static str,
    rows: Vec<IndexedFileEntry>,
    expected: Lane,
    measured: bool,
}

fn case(
    label: &'static str,
    n: usize,
    sizes: Sizes,
    order: Order,
    protected_every: Option<usize>,
    expected: Lane,
) -> Case {
    Case {
        label,
        rows: rows(n, sizes, order, protected_every),
        expected,
        measured: n == 6000,
    }
}

fn time_batch(input: &[IndexedFileEntry], candidate: bool) -> u128 {
    let start = Instant::now();
    for _ in 0..REPEATS {
        if candidate {
            drop(black_box(largest_non_system_files(black_box(input))));
        } else {
            drop(black_box(baseline::<false>(black_box(input)).0));
        }
    }
    start.elapsed().as_nanos()
}

#[test]
#[ignore = "release microbenchmark; run explicitly in release mode"]
fn top120_exact_identity_and_synthetic_release_measurement() {
    assert!(
        !black_box(cfg!(debug_assertions)),
        "release-mode measurement required"
    );
    use Lane::{FullClone, TieFallback, UniqueTop};
    use Order::{Decreasing, Increasing, Shuffled};
    use Sizes::{AllTie, BelowTie, BoundaryTie, SelectedTie, Unique};

    let mut cases = vec![
        case("empty", 0, Unique, Increasing, None, FullClone),
        case("single_zero", 1, Unique, Increasing, None, FullClone),
        case("all_protected", 121, Unique, Decreasing, Some(1), FullClone),
        case("n119", 119, Unique, Shuffled(1), None, FullClone),
        case("n120", 120, Unique, Shuffled(2), None, FullClone),
        case("n121", 121, Unique, Shuffled(3), None, UniqueTop),
        case("n120_ties", 120, AllTie, Shuffled(4), None, FullClone),
        case(
            "n121_boundary",
            121,
            BoundaryTie,
            Shuffled(5),
            None,
            TieFallback,
        ),
        case(
            "unique_shuffled",
            6000,
            Unique,
            Shuffled(11),
            None,
            UniqueTop,
        ),
        case(
            "unique_ascending",
            6000,
            Unique,
            Increasing,
            None,
            UniqueTop,
        ),
        case(
            "unique_descending",
            6000,
            Unique,
            Decreasing,
            None,
            UniqueTop,
        ),
        case("below_ties", 6000, BelowTie, Shuffled(23), None, UniqueTop),
        case(
            "selected_ties",
            6000,
            SelectedTie,
            Shuffled(29),
            None,
            TieFallback,
        ),
        case(
            "boundary_ties",
            6000,
            BoundaryTie,
            Shuffled(31),
            None,
            TieFallback,
        ),
        case("all_ties", 6000, AllTie, Shuffled(37), None, TieFallback),
        case(
            "protected_mix",
            6000,
            Unique,
            Shuffled(41),
            Some(7),
            UniqueTop,
        ),
    ];
    let mut repeat = case(
        "repeated_path_u64max",
        6000,
        Unique,
        Increasing,
        None,
        UniqueTop,
    );
    repeat.rows[5998].path = repeat.rows[5999].path.clone();
    repeat.rows[5998].name = repeat.rows[5999].name.clone();
    repeat.rows[5999].size_bytes = u64::MAX;
    cases.push(repeat);

    let mut measured = 0;
    for c in &cases {
        let (base, _, bm) = baseline::<true>(&c.rows);
        let (candidate, lane, cm) = borrowed::<true>(&c.rows);
        let production = largest_non_system_files(&c.rows);
        assert_eq!(lane, c.expected, "lane for {}", c.label);
        assert_eq!(
            candidate, base,
            "audit model identity/order for {}",
            c.label
        );
        assert_eq!(
            production, base,
            "production identity/order for {}",
            c.label
        );
        assert_eq!(
            owned_bytes(&production),
            cm.returned_vec_payload_bytes,
            "actual production returned capacity for {}",
            c.label
        );
        let mut index = PersistentIndex::new(1, 0, 0);
        index.record_file_candidates(c.rows.clone());
        assert_eq!(
            base,
            index.build_inventory_report("G", 0, 0, &[]).largest_files,
            "actual current report identity/order for {}",
            c.label
        );
        assert_eq!(bm.eligible, cm.eligible);
        assert_eq!(bm.cloned, bm.eligible);
        assert_eq!(
            cm.cloned,
            if lane == UniqueTop {
                base.len()
            } else {
                bm.eligible
            }
        );
        println!(
            "TOP120_EQ case={} input={} eligible={} output={} lane={:?} exact_all_fields=true baseline_clones={} candidate_clones={} baseline_peak_buffer_payload={} candidate_peak_buffer_payload={} baseline_returned_buffer_payload={} candidate_returned_buffer_payload={}",
            c.label,
            c.rows.len(),
            bm.eligible,
            base.len(),
            lane,
            bm.cloned,
            cm.cloned,
            bm.peak_vec_payload_bytes,
            cm.peak_vec_payload_bytes,
            bm.returned_vec_payload_bytes,
            cm.returned_vec_payload_bytes
        );
        if !c.measured {
            continue;
        }
        // Untimed warm-up, then alternate which lane runs first each round.
        drop(black_box(baseline::<false>(&c.rows).0));
        drop(black_box(largest_non_system_files(&c.rows)));
        let mut b = Vec::new();
        let mut a = Vec::new();
        for round in 0..ROUNDS {
            if round.is_multiple_of(2) {
                b.push(time_batch(&c.rows, false));
                a.push(time_batch(&c.rows, true));
            } else {
                a.push(time_batch(&c.rows, true));
                b.push(time_batch(&c.rows, false));
            }
        }
        b.sort_unstable();
        a.sort_unstable();
        let n = REPEATS as u128;
        assert_eq!(
            baseline::<false>(&c.rows).0,
            largest_non_system_files(&c.rows)
        );
        println!(
            "TOP120_TIMING case={} lane={:?} repeats={} rounds={} baseline_min_ns={} baseline_median_ns={} baseline_max_ns={} candidate_min_ns={} candidate_median_ns={} candidate_max_ns={}",
            c.label,
            lane,
            REPEATS,
            ROUNDS,
            b[0] / n,
            b[ROUNDS / 2] / n,
            b[ROUNDS - 1] / n,
            a[0] / n,
            a[ROUNDS / 2] / n,
            a[ROUNDS - 1] / n
        );
        measured += 1;
    }
    println!(
        "TOP120_CENSUS exact_cases={} measured_cases={} release_only=true no_real_io=true current_report_parity=true production_path_timed=true capacity_not_rss=true timed_compute_return_drop=true",
        cases.len(),
        measured
    );
    assert_eq!((cases.len(), measured), (17, 9));
}

#[test]
fn top120_production_matches_legacy_across_mixed_corpus() {
    let mut validated = 0;
    for n in [0, 1, 119, 120, 121, 257, 2048, 6000] {
        for mode in 0..6 {
            for seed in [101, 103] {
                let mut input = rows(
                    n,
                    Sizes::Unique,
                    Order::Shuffled(seed),
                    (mode % 2 == 1).then_some(7),
                );
                for (i, entry) in input.iter_mut().enumerate() {
                    entry.size_bytes = match mode {
                        // Distinct, quantized, heavy-tailed, all-zero, repeated
                        // maximum, and broad mixed byte sizes with many ties.
                        0 => entry.size_bytes,
                        1 => (entry.size_bytes / (16 * 1024 * 1024)) * (16 * 1024 * 1024),
                        2 => {
                            if i.is_multiple_of(10) {
                                entry.size_bytes.saturating_mul(1024)
                            } else {
                                (1_u64 << (20 + (i % 7))) + (i % 4) as u64
                            }
                        }
                        3 => 0,
                        4 => {
                            if i.is_multiple_of(9) {
                                u64::MAX
                            } else {
                                entry.size_bytes
                            }
                        }
                        _ => match i % 5 {
                            0 => 0,
                            1 => 1024 * 1024,
                            2 => 16 * 1024 * 1024,
                            3 => entry.size_bytes,
                            _ => entry.size_bytes / 13,
                        },
                    };
                }
                let expected = baseline::<false>(&input).0;
                assert_eq!(
                    largest_non_system_files(&input),
                    expected,
                    "mixed n={n} mode={mode} seed={seed}"
                );
                let mut index = PersistentIndex::new(1, 0, 0);
                index.record_file_candidates(input);
                assert_eq!(
                    index.build_inventory_report("G", 0, 0, &[]).largest_files,
                    expected,
                    "actual report n={n} mode={mode} seed={seed}"
                );
                validated += 1;
            }
        }
    }
    assert_eq!(validated, 96);
    println!("TOP120_PRODUCTION_MIXED exact_cases=96 all_fields_order=true no_real_io=true");
}
