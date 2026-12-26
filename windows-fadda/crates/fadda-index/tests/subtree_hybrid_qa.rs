//! QA-only computation hypothesis. No scans, files, or devices are opened.
use fadda_core::{DirAggregate, FxHashMap};
use fadda_index::PersistentIndex;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Lane {
    Roots,
    OneParent,
    Queue,
    SparseFallback,
    CycleFallback,
    KeyFallback,
}

enum Plan {
    Roots,
    OneParent { parent: u64, bytes: u64, files: u32 },
    Queue(FxHashMap<u64, usize>),
    Fallback(Lane),
}

// Predeclared policy: verify identities and count known non-self parent
// edges in one pass. Zero and one distinct parent are exact direct lanes.
// If there are multiple parents but < len/4 known edges, legacy is
// preferred. Otherwise attempt bottom-up queue; cycles revert to legacy.
// All planning, including selected-parent counts, is part of total timing.
fn choose(index: &PersistentIndex) -> Plan {
    let nodes = &index.nodes;
    let mut pending: FxHashMap<u64, usize> = FxHashMap::default();
    let mut first: Option<(u64, usize, u64, u32)> = None;
    let mut edges = 0;
    for (&key, n) in nodes {
        if key != n.frn {
            return Plan::Fallback(Lane::KeyFallback);
        }
        let parent = n.parent_frn;
        if parent == key || !nodes.contains_key(&parent) {
            continue;
        }
        edges += 1;
        if !pending.is_empty() {
            *pending.entry(parent).or_default() += 1;
        } else if let Some((p, count, bytes, files)) = &mut first {
            if *p == parent {
                *count += 1;
                *bytes = bytes.saturating_add(n.own_bytes);
                *files = files.saturating_add(n.own_files);
            } else {
                pending.reserve(nodes.len() / 2 + 1);
                pending.insert(*p, *count);
                pending.insert(parent, 1);
            }
        } else {
            first = Some((parent, 1, n.own_bytes, n.own_files));
        }
    }

    if pending.is_empty() {
        match first {
            None => Plan::Roots,
            Some((parent, _, bytes, files)) => Plan::OneParent { parent, bytes, files },
        }
    } else if edges < nodes.len() / 4 {
        Plan::Fallback(Lane::SparseFallback)
    } else {
        Plan::Queue(pending)
    }
}

fn reset(index: &mut PersistentIndex) {
    for n in index.nodes.values_mut() {
        n.subtree_bytes = n.own_bytes;
        n.subtree_files = n.own_files;
    }
}

fn execute(index: &mut PersistentIndex, plan: Plan) -> Lane {
    let mut pending = match plan {
        Plan::Roots => {
            reset(index);
            return Lane::Roots;
        }
        Plan::OneParent { parent, bytes, files } => {
            // A single known parent key means none of its own children
            // can have a distinct known child. No cycle can exist, and
            // nonnegative saturated sums are order-independent.
            reset(index);
            let p = index.nodes.get_mut(&parent).expect("known parent");
            p.subtree_bytes = p.own_bytes.saturating_add(bytes);
            p.subtree_files = p.own_files.saturating_add(files);
            return Lane::OneParent;
        }
        Plan::Fallback(lane) => {
            index.recompute_subtrees();
            return lane;
        }
        Plan::Queue(pending) => pending,
    };

    let nodes = &mut index.nodes;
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
        // Release scratch allocations before recomputing the unchanged
        // baseline on all nodes. Legacy resets all partial aggregates.
        drop(pending);
        drop(ready);
        index.recompute_subtrees();
        Lane::CycleFallback
    } else {
        Lane::Queue
    }
}

fn hybrid(index: &mut PersistentIndex) -> Lane {
    let plan = choose(index);
    execute(index, plan)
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
    assert_eq!(hybrid(&mut b), expected_lane);
    assert_nodes(index, &a, &b);
    assert_eq!(hybrid(&mut b), expected_lane);
    assert_nodes(index, &a, &b);
}

#[test]
fn exact_hybrid_parity() {
    let mut cases = 0;
    let basic = [
        (fixture(&[]), Lane::Roots),
        (fixture(&[(1, 1, 11, 1)]), Lane::Roots),
        (fixture(&[(1, 99, 12, 2)]), Lane::Roots),
        (fixture(&[(1, 1, 0, 0), (2, 1, 0, 0)]), Lane::OneParent),
        (fixture(&[(1, 99, u64::MAX - 1, u32::MAX - 1), (2, 1, 2, 2), (3, 1, u64::MAX, u32::MAX), (4, 4, 7, 1)]), Lane::OneParent),
        (fixture(&[(1, 1, 11, 1), (2, 1, 21, 2), (3, 2, 31, 3)]), Lane::Queue),
        (fixture(&[(1, 99, 11, 1), (2, 1, 21, 2), (3, 3, 31, 3), (4, 3, 41, 4)]), Lane::Queue),
        (fixture(&[(1, 2, 11, 1), (2, 1, 21, 2)]), Lane::CycleFallback),
        (fixture(&[(1, 2, 11, 1), (2, 3, 21, 2), (3, 1, 31, 3), (4, 2, 41, 4), (5, 5, 51, 5), (6, 5, 61, 6)]), Lane::CycleFallback),
    ];
    for (input, lane) in basic {
        parity(&input, lane);
        cases += 1;
    }

    // Independent known answers, including saturation in the direct lane.
    let mut direct = fixture(&[(1, 99, 10, 1), (2, 1, 20, 2), (3, 1, 30, 3), (4, 4, 40, 4)]);
    assert_eq!(hybrid(&mut direct), Lane::OneParent);
    assert_eq!((direct.nodes[&1].subtree_bytes, direct.nodes[&1].subtree_files), (60, 6));
    assert_eq!((direct.nodes[&4].subtree_bytes, direct.nodes[&4].subtree_files), (40, 4));
    let mut sat = fixture(&[(1, 1, u64::MAX - 1, u32::MAX - 1), (2, 1, 2, 2)]);
    assert_eq!(hybrid(&mut sat), Lane::OneParent);
    assert_eq!((sat.nodes[&1].subtree_bytes, sat.nodes[&1].subtree_files), (u64::MAX, u32::MAX));

    let mut mismatch = fixture(&[(1, 1, 11, 1), (2, 1, 21, 2)]);
    mismatch.nodes.get_mut(&2).unwrap().frn = 500;
    parity(&mismatch, Lane::KeyFallback);
    cases += 1;

    // Pin the sparse gate immediately before/at/after its integer threshold.
    for edges in [3_u64, 4, 5] {
        let rows: Vec<_> = (1..=16_u64)
            .map(|key| (key, if key <= edges + 1 && key > 1 { key - 1 } else { key }, key, 1))
            .collect();
        parity(&fixture(&rows), if edges < 4 { Lane::SparseFallback } else { Lane::Queue });
        cases += 1;
    }
    // Cycles in a sparse input must be handled by the legacy lane, not
    // misclassified as a forest.
    let mut sparse_cycle: Vec<_> = (1..=64).map(|key| (key, key, key, 1)).collect();
    sparse_cycle[0].1 = 2;
    sparse_cycle[1].1 = 1;
    parity(&fixture(&sparse_cycle), Lane::SparseFallback);
    cases += 1;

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
    println!("HYBRID_PARITY cases={cases} known_answer=true sparse_boundary=true repeat=true no_real_io=true");
}

fn large_fixture(shape: &str, n: u64) -> PersistentIndex {
    let mut index = PersistentIndex::new(0, 0, 0);
    for key in (1..=n).rev() {
        let parent = match shape {
            "star" => 1,
            "chain" | "small_chain" | "late_mismatch" => if key == 1 { 1 } else { key - 1 },
            "balanced" => if key == 1 { 1 } else { (key - 2) / 8 + 1 },
            "forest" => if key % 9 == 0 { n + 1 } else if key % 7 == 0 || key <= 2 { key } else { key / 2 },
            "roots" => key,
            "cycle" => if key == 1 { 2 } else { key - 1 },
            "near_star" => if key == 2 { 2 } else if key == n { 2 } else { 1 },
            "many_shallow" => (key - 1) / 16 * 16 + 1,
            "deep_branch" => if key == 1 { 1 } else if key % 3 == 0 { key - 2 } else { key - 1 },
            "sparse_many" => if key % 13 == 0 { key - 1 } else { key },
            "missing_roots" => if key % 2 == 0 { key } else { n + 10 },
            "single_mixed" => if key % 3 == 0 { 1 } else if key % 2 == 0 { key } else { n + 10 },
            "mixed_cycle" => if key == 1 { 2 } else if key % 3 == 0 { key } else { key - 1 },
            _ => unreachable!(),
        };
        let bytes = if key % 313 == 0 { u64::MAX - key } else { key.wrapping_mul(1234567) };
        let files = if key % 397 == 0 { u32::MAX - 2 } else { (key % 257) as u32 };
        index.nodes.insert(key, node(key, parent, bytes, files));
    }
    // Force the mismatch decision at the final key of this map's actual
    // iteration order, so all preceding planning cost is charged.
    if shape == "late_mismatch" {
        let key = *index.nodes.keys().last().unwrap();
        index.nodes.get_mut(&key).unwrap().frn = n + 100;
    }
    index
}

fn timed_pair(
    input: &PersistentIndex,
    candidate_first: bool,
    lane: Lane,
) -> (Duration, Duration, Duration) {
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
        let plan = choose(black_box(&candidate));
        let decision = start.elapsed();
        let actual = execute(black_box(&mut candidate), plan);
        let elapsed = start.elapsed();
        assert_eq!(actual, lane);
        black_box(&candidate);
        (elapsed, decision)
    };
    let times = if candidate_first {
        let (alt, decision) = run_candidate();
        (run_legacy(), alt, decision)
    } else {
        let old = run_legacy();
        let (alt, decision) = run_candidate();
        (old, alt, decision)
    };
    assert_nodes(input, &legacy, &candidate);
    times
}

fn summarize(mut values: Vec<u128>) -> (u128, u128, u128) {
    values.sort_unstable();
    (values[0], values[values.len() / 2], values[values.len() - 1])
}

#[test]
#[ignore = "release-mode computation benchmark"]
fn release_hybrid_measurement() {
    assert!(!cfg!(debug_assertions), "release build required");
    const ROUNDS: usize = 9;
    // Same six original training scenarios, plus nine held-out patterns and
    // sizes. No policy tuning based on the held-out results.
    let cases = [
        ("star", 100_000, Lane::OneParent, false),
        ("chain", 100_000, Lane::Queue, false),
        ("balanced", 100_000, Lane::Queue, false),
        ("forest", 100_000, Lane::Queue, false),
        ("roots", 100_000, Lane::Roots, false),
        ("cycle", 100_000, Lane::CycleFallback, false),
        ("small_chain", 1_021, Lane::Queue, true),
        ("near_star", 8_009, Lane::Queue, true),
        ("many_shallow", 65_537, Lane::Queue, true),
        ("deep_branch", 114_689, Lane::Queue, true),
        ("sparse_many", 8_193, Lane::SparseFallback, true),
        ("missing_roots", 30_001, Lane::Roots, true),
        ("single_mixed", 45_001, Lane::OneParent, true),
        ("mixed_cycle", 25_001, Lane::CycleFallback, true),
        ("late_mismatch", 45_001, Lane::KeyFallback, true),
    ];
    // Predeclared robust gate: no median slowdown >5% on any direct/queue
    // case or >15% on any fallback; >=10% faster on >=3 non-small cases.
    // Negative benchmark outcomes still pass the correctness/test gate.
    let mut worst_regressions = 0;
    let mut wins = 0;
    for (shape, n, lane, held_out) in cases {
        let input = large_fixture(shape, n);
        parity(&input, lane);
        for warm in 0..2 {
            timed_pair(&input, warm % 2 == 0, lane);
        }
        let mut old = Vec::with_capacity(ROUNDS);
        let mut new = Vec::with_capacity(ROUNDS);
        let mut decisions = Vec::with_capacity(ROUNDS);
        for r in 0..ROUNDS {
            let (a, b, decision) = timed_pair(&input, r % 2 == 0, lane);
            old.push(a.as_nanos());
            new.push(b.as_nanos());
            decisions.push(decision.as_nanos());
        }
        let a = summarize(old);
        let b = summarize(new);
        let d = summarize(decisions);
        let fallback = matches!(lane, Lane::SparseFallback | Lane::CycleFallback | Lane::KeyFallback);
        let allowed = if fallback { 115 } else { 105 };
        if b.1 * 100 > a.1 * allowed {
            worst_regressions += 1;
        }
        if n >= 8_193 && b.1 * 100 <= a.1 * 90 {
            wins += 1;
        }
        println!("HYBRID_TIMING case={shape} nodes={n} lane={lane:?} held_out={held_out} rounds={ROUNDS} legacy_min_ns={} legacy_median_ns={} legacy_max_ns={} candidate_min_ns={} candidate_median_ns={} candidate_max_ns={} decision_min_ns={} decision_median_ns={} decision_max_ns={} all_nodes_exact=true", a.0,a.1,a.2,b.0,b.1,b.2,d.0,d.1,d.2);
    }
    let gate = worst_regressions == 0 && wins >= 3;
    println!("HYBRID_PERF_GATE excess_regression_cases={worst_regressions} substantial_wins={wins} evaluate_for_integration={gate}");
    println!("HYBRID_BENCH scenarios=15 held_out=9 rounds=9 setup_outside=true checks_outside=true decision_included=true no_real_io=true production_baseline=true candidate_test_only=true");
}
