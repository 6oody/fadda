//! Isolated computation-only benchmark; no scan or filesystem/device access.
use fadda_core::{DirAggregate, FxHashMap};
use fadda_index::PersistentIndex;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Lane {
    Queue,
    CycleFallback,
    KeyFallback,
}

// Candidate is integration-test private. Production and serialization are unchanged.
// A parent can receive a node only after all of that node's known children
// have contributed. Saturating nonnegative sums are order-independent in a forest.
fn leaf_queue(index: &mut PersistentIndex) -> Lane {
    let nodes = &mut index.nodes;
    if nodes.iter().any(|(&key, n)| key != n.frn) {
        index.recompute_subtrees();
        return Lane::KeyFallback;
    }

    let mut pending: FxHashMap<u64, usize> =
        FxHashMap::with_capacity_and_hasher(nodes.len() / 2 + 1, Default::default());
    for (&key, n) in nodes.iter() {
        if n.parent_frn != key && nodes.contains_key(&n.parent_frn) {
            *pending.entry(n.parent_frn).or_default() += 1;
        }
    }
    let mut ready = Vec::new();
    for (&key, n) in nodes.iter_mut() {
        n.subtree_bytes = n.own_bytes;
        n.subtree_files = n.own_files;
        if !pending.contains_key(&key) {
            ready.push(key);
        }
    }

    let mut processed = 0;
    while let Some(key) = ready.pop() {
        processed += 1;
        let n = &nodes[&key];
        let (parent, bytes, files) = (n.parent_frn, n.subtree_bytes, n.subtree_files);
        if parent != key {
            if let Some(remaining) = pending.get_mut(&parent) {
                let p = nodes.get_mut(&parent).expect("counted existing parent");
                p.subtree_bytes = p.subtree_bytes.saturating_add(bytes);
                p.subtree_files = p.subtree_files.saturating_add(files);
                *remaining -= 1;
                if *remaining == 0 {
                    ready.push(parent);
                }
            }
        }
    }
    if processed != nodes.len() {
        // The existing method resets every aggregate before accumulation,
        // including any acyclic component already processed by the candidate.
        index.recompute_subtrees();
        Lane::CycleFallback
    } else {
        Lane::Queue
    }
}

fn node(key: u64, parent_frn: u64, bytes: u64, files: u32) -> DirAggregate {
    DirAggregate {
        frn: key,
        parent_frn,
        name: String::from("synthetic"),
        full_path: PathBuf::new(),
        own_bytes: bytes,
        own_files: files,
        subtree_bytes: u64::MAX - 7,
        subtree_files: u32::MAX - 9,
        newest_mtime_secs: key,
        oldest_mtime_secs: key / 2,
        ext_hist: [0; 16],
        has_cache_tag: key % 3 == 0,
        has_executables: key % 5 == 0,
        dirty: key % 7 == 0,
        cached_ai: None,
    }
}

fn fixture(rows: &[(u64, u64, u64, u32)]) -> PersistentIndex {
    let mut index = PersistentIndex::new(0, 0, 0);
    for &(key, parent, bytes, files) in rows {
        assert!(index
            .nodes
            .insert(key, node(key, parent, bytes, files))
            .is_none());
    }
    index
}

fn assert_nodes(before: &PersistentIndex, legacy: &PersistentIndex, candidate: &PersistentIndex) {
    assert_eq!(before.nodes.len(), legacy.nodes.len());
    assert_eq!(legacy.nodes.len(), candidate.nodes.len());
    for (&key, a) in &legacy.nodes {
        let b = &candidate.nodes[&key];
        let orig = &before.nodes[&key];
        assert_eq!((a.subtree_bytes, a.subtree_files), (b.subtree_bytes, b.subtree_files), "key={key}");
        for n in [a, b] {
            assert_eq!((n.frn, n.parent_frn, n.own_bytes, n.own_files), (orig.frn, orig.parent_frn, orig.own_bytes, orig.own_files));
            assert_eq!((&n.name, &n.full_path), (&orig.name, &orig.full_path));
            assert_eq!((n.newest_mtime_secs, n.oldest_mtime_secs), (orig.newest_mtime_secs, orig.oldest_mtime_secs));
            assert_eq!(n.ext_hist, orig.ext_hist);
            assert_eq!((n.has_cache_tag, n.has_executables, n.dirty), (orig.has_cache_tag, orig.has_executables, orig.dirty));
            assert!(n.cached_ai.is_none());
        }
    }
}

fn parity(index: &PersistentIndex, expected_lane: Lane) {
    let mut a = index.clone();
    let mut b = index.clone();
    a.recompute_subtrees();
    assert_eq!(leaf_queue(&mut b), expected_lane);
    assert_nodes(index, &a, &b);
    // Re-running on already aggregated counters must not accumulate twice.
    assert_eq!(leaf_queue(&mut b), expected_lane);
    assert_nodes(index, &a, &b);
}

#[test]
fn exact_subtree_parity() {
    let mut cases = 0;
    let basic = [
        (fixture(&[]), Lane::Queue),
        (fixture(&[(1, 1, 11, 1)]), Lane::Queue),
        (fixture(&[(1, 99, 12, 2)]), Lane::Queue),
        (fixture(&[(1, 1, 0, 0), (2, 1, 0, 0)]), Lane::Queue),
        (fixture(&[(1, 1, 11, 1), (2, 1, 21, 2), (3, 2, 31, 3)]), Lane::Queue),
        (fixture(&[(1, 99, 11, 1), (2, 1, 21, 2), (3, 3, 31, 3), (4, 3, 41, 4)]), Lane::Queue),
        (fixture(&[(1, 1, u64::MAX - 1, u32::MAX - 1), (2, 1, 2, 2), (3, 2, u64::MAX, u32::MAX)]), Lane::Queue),
        (fixture(&[(1, 2, 11, 1), (2, 1, 21, 2)]), Lane::CycleFallback),
        (fixture(&[(1, 2, 11, 1), (2, 3, 21, 2), (3, 1, 31, 3), (4, 2, 41, 4), (5, 5, 51, 5), (6, 5, 61, 6)]), Lane::CycleFallback),
    ];
    for (input, lane) in basic {
        parity(&input, lane);
        cases += 1;
    }

    // Known-answer checks independent of the legacy parity oracle.
    let mut exact = fixture(&[(1, 99, 10, 1), (2, 1, 20, 2), (3, 2, 30, 3), (4, 4, 40, 4)]);
    assert_eq!(leaf_queue(&mut exact), Lane::Queue);
    assert_eq!((exact.nodes[&1].subtree_bytes, exact.nodes[&1].subtree_files), (60, 6));
    assert_eq!((exact.nodes[&2].subtree_bytes, exact.nodes[&2].subtree_files), (50, 5));
    assert_eq!((exact.nodes[&3].subtree_bytes, exact.nodes[&3].subtree_files), (30, 3));
    assert_eq!((exact.nodes[&4].subtree_bytes, exact.nodes[&4].subtree_files), (40, 4));
    let mut sat = fixture(&[(1, 1, u64::MAX - 1, u32::MAX - 1), (2, 1, 2, 2)]);
    assert_eq!(leaf_queue(&mut sat), Lane::Queue);
    assert_eq!((sat.nodes[&1].subtree_bytes, sat.nodes[&1].subtree_files), (u64::MAX, u32::MAX));

    let mut mismatch = fixture(&[(1, 1, 11, 1), (2, 1, 21, 2)]);
    mismatch.nodes.get_mut(&2).unwrap().frn = 500;
    parity(&mismatch, Lane::KeyFallback);
    cases += 1;

    // Deterministically varied tree shapes, insertion orders, sizes and
    // saturating sums. Cycles and key inconsistencies are introduced separately.
    for seed in 0..48_u64 {
        let mut state = seed + 1;
        let mut rows = Vec::new();
        for key in 1..=128_u64 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let parent = match key % 11 {
                0 => key,
                1 => 999,
                _ => state % (key - 1) + 1,
            };
            let bytes = if key % 37 == 0 { u64::MAX - key } else { state };
            let files = if key % 19 == 0 { u32::MAX } else { (state >> 32) as u32 };
            rows.push((key, parent, bytes, files));
        }
        if seed % 2 == 0 {
            rows.reverse();
        }
        let mut input = fixture(&rows);
        parity(&input, Lane::Queue);
        cases += 1;
        input.nodes.get_mut(&1).unwrap().parent_frn = 2;
        input.nodes.get_mut(&2).unwrap().parent_frn = 1;
        parity(&input, Lane::CycleFallback);
        cases += 1;
    }
    println!("SUBTREE_PARITY cases={cases} known_answer=true repeat=true no_real_io=true");
}

fn large_fixture(shape: &str, n: u64) -> PersistentIndex {
    let mut index = PersistentIndex::new(0, 0, 0);
    for key in (1..=n).rev() {
        let parent = match shape {
            "star" => 1,
            "chain" => if key == 1 { 1 } else { key - 1 },
            "balanced" => if key == 1 { 1 } else { (key - 2) / 8 + 1 },
            "forest" => if key % 9 == 0 { n + 1 } else if key % 7 == 0 || key <= 2 { key } else { key / 2 },
            "roots" => key,
            "cycle" => if key == 1 { 2 } else { key - 1 },
            _ => unreachable!(),
        };
        let bytes = key.wrapping_mul(1234567);
        let files = (key % 257) as u32;
        index.nodes.insert(key, node(key, parent, bytes, files));
    }
    index
}

fn timed_pair(
    input: &PersistentIndex,
    candidate_first: bool,
    lane: Lane,
) -> (Duration, Duration) {
    // Both input clones are constructed before either clock starts.
    let mut legacy = input.clone();
    let mut candidate = input.clone();
    let mut run_legacy = || {
        let start = Instant::now();
        black_box(&mut legacy).recompute_subtrees();
        let elapsed = start.elapsed();
        black_box(&legacy);
        elapsed
    };
    let mut run_candidate = || {
        let start = Instant::now();
        let actual = leaf_queue(black_box(&mut candidate));
        let elapsed = start.elapsed();
        assert_eq!(actual, lane);
        black_box(&candidate);
        elapsed
    };
    let times = if candidate_first {
        let alt = run_candidate();
        (run_legacy(), alt)
    } else {
        (run_legacy(), run_candidate())
    };
    // Full parity checks and output destruction are outside the timed operation.
    assert_nodes(input, &legacy, &candidate);
    times
}

fn summarize(mut values: Vec<u128>) -> (u128, u128, u128) {
    values.sort_unstable();
    (values[0], values[values.len() / 2], values[values.len() - 1])
}

#[test]
#[ignore = "release-mode computation benchmark"]
fn release_subtree_measurement() {
    assert!(!cfg!(debug_assertions), "release build required");
    const N: u64 = 100_000;
    const ROUNDS: usize = 11;
    for shape in ["star", "chain", "balanced", "forest", "roots", "cycle"] {
        let lane = if shape == "cycle" {
            Lane::CycleFallback
        } else {
            Lane::Queue
        };
        let input = large_fixture(shape, N);
        parity(&input, lane);
        for warm in 0..2 {
            timed_pair(&input, warm % 2 == 0, lane);
        }
        let mut old = Vec::with_capacity(ROUNDS);
        let mut new = Vec::with_capacity(ROUNDS);
        for r in 0..ROUNDS {
            let (a, b) = timed_pair(&input, r % 2 == 0, lane);
            old.push(a.as_nanos());
            new.push(b.as_nanos());
        }
        let a = summarize(old);
        let b = summarize(new);
        println!("SUBTREE_TIMING case={shape} nodes={N} lane={lane:?} rounds={ROUNDS} legacy_min_ns={} legacy_median_ns={} legacy_max_ns={} candidate_min_ns={} candidate_median_ns={} candidate_max_ns={} all_nodes_exact=true", a.0,a.1,a.2,b.0,b.1,b.2);
    }
    println!("SUBTREE_BENCH scenarios=6 rounds=11 setup_outside=true checks_outside=true no_real_io=true production_baseline=true candidate_test_only=true");
}
