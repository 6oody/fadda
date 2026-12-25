//! Synthetic-only canonical V6 review-evidence proof.
//! No filesystem calls, writer route, production issuer or cleanup authority.
//! Fixed retained input manifest is independent of the candidate bytes.

use super::{PersistentIndex, INDEX_SCHEMA_VERSION};
use fadda_core::{CachedAiVerdict, DirAggregate, FolderClass, IndexedFileEntry, ScanMode, SmartFileCategory};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

const MAX_NODES: usize = 16;

#[derive(Clone)]
struct NodeSpec {
    frn: u64,
    parent_frn: u64,
    name: &'static str,
    path_components: Vec<&'static str>,
    own_bytes: u64,
    own_files: u32,
    newest: u64,
    oldest: u64,
    hist: [u32; 16],
    cache_tag: bool,
    executable: bool,
    cached_ai: bool,
}

#[derive(Clone)]
struct Manifest {
    scope: &'static str,
    root: &'static str,
    volume_serial: u64,
    journal_id: u64,
    last_usn: i64,
    model_prefix: [u8; 8],
    mft_total_records: u64,
    nodes: Vec<NodeSpec>,
}

fn fixed_manifest() -> Manifest {
    let spec = |frn, parent_frn, name, path_components, own_bytes, own_files: u32, cache_tag, executable, cached_ai| {
        let mut hist = [0; 16];
        hist[2] = own_files.min(1);
        hist[5] = own_files.saturating_sub(1);
        NodeSpec {
            frn, parent_frn, name, path_components, own_bytes, own_files,
            newest: 20 + frn, oldest: 10 + frn, hist,
            cache_tag, executable, cached_ai,
        }
    };
    Manifest {
        scope: "owned-in-memory-fixture",
        root: "synthetic-index-root",
        volume_serial: 0x1234,
        journal_id: 0x5678,
        last_usn: 37,
        model_prefix: [1, 2, 3, 4, 5, 6, 7, 8],
        mft_total_records: 52, // Synthetic metadata, not an actual MFT observation.
        nodes: vec![
            spec(100, 100, "fixture-root", vec![], 0, 0, false, false, false),
            spec(20, 100, "تقارير", vec!["تقارير"], 100, 1, false, false, false),
            spec(7, 20, "أرشيف", vec!["تقارير", "أرشيف"], 256, 2, true, false, true),
            spec(50, 100, "generated", vec!["generated"], 1024, 3, false, true, false),
            spec(5, 50, "preview", vec!["generated", "preview"], 512, 1, true, false, true),
        ],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Blocker {
    SourceNotIndependent,
    ProducerMismatch,
    StaleEpoch,
    SourceChanged,
    CandidateChanged,
    RebuildMismatch,
    NoncanonicalBytes,
    InvalidManifest,
    InvalidGraph,
    UnsupportedProjection,
    AggregateMismatch,
}

fn ordinary_component(name: &str) -> bool {
    if name.is_empty() || name.len() > u16::MAX as usize {
        return false;
    }
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(Component::Normal(_))) && parts.next().is_none()
}

fn materialize(manifest: &Manifest, order: &[usize], reserve: usize) -> Result<PersistentIndex, Blocker> {
    let n = manifest.nodes.len();
    if n == 0 || n > MAX_NODES || order.len() != n || reserve > 64 {
        return Err(Blocker::InvalidManifest);
    }
    let mut seen = HashSet::new();
    if order.iter().any(|i| *i >= n || !seen.insert(*i)) {
        return Err(Blocker::InvalidManifest);
    }
    let mut index = PersistentIndex::new(manifest.volume_serial, manifest.journal_id, manifest.last_usn);
    index.model_sha_prefix = manifest.model_prefix;
    index.base_scan_mode = ScanMode::MftDirect;
    index.mft_total_records = manifest.mft_total_records;
    index.nodes.reserve(reserve);
    for &i in order {
        let s = &manifest.nodes[i];
        let mut path = PathBuf::from(manifest.root);
        for component in &s.path_components {
            if !ordinary_component(component) { return Err(Blocker::InvalidManifest); }
            path.push(component);
        }
        let cached_ai = if s.cached_ai {
            Some(CachedAiVerdict {
                mtime_secs: s.newest,
                subtree_bytes: s.own_bytes, // Fixed fixture marks only leaves.
                top_class: FolderClass::Cache as u8,
                flags: CachedAiVerdict::FLAG_VALID,
                junk_conf_bp: 9970,
                veto_conf_bp: 20,
                top_conf_bp: 9900,
            })
        } else { None };
        if index.nodes.insert(s.frn, DirAggregate {
            frn: s.frn,
            parent_frn: s.parent_frn,
            name: s.name.into(),
            full_path: path,
            own_bytes: s.own_bytes,
            own_files: s.own_files,
            subtree_bytes: s.own_bytes,
            subtree_files: s.own_files,
            newest_mtime_secs: s.newest,
            oldest_mtime_secs: s.oldest,
            ext_hist: s.hist,
            has_cache_tag: s.cache_tag,
            has_executables: s.executable,
            dirty: false,
            cached_ai,
        }).is_some() {
            return Err(Blocker::InvalidManifest);
        }
    }
    index.recompute_subtrees();
    Ok(index)
}

fn source_digest(manifest: &Manifest) -> [u8; 32] {
    fn put(buf: &mut Vec<u8>, s: &str) {
        buf.extend_from_slice(&(s.len() as u32).to_le_bytes());
        buf.extend_from_slice(s.as_bytes());
    }
    // Distinct source-manifest domain: not a hash of encoded candidate bytes.
    let mut buf = b"FADDA-SYNTHETIC-SOURCE-MANIFEST-V1".to_vec();
    put(&mut buf, manifest.scope);
    put(&mut buf, manifest.root);
    buf.extend_from_slice(&manifest.volume_serial.to_le_bytes());
    buf.extend_from_slice(&manifest.journal_id.to_le_bytes());
    buf.extend_from_slice(&manifest.last_usn.to_le_bytes());
    buf.extend_from_slice(&manifest.model_prefix);
    buf.extend_from_slice(&manifest.mft_total_records.to_le_bytes());
    let mut sorted: Vec<_> = manifest.nodes.iter().collect();
    sorted.sort_by_key(|s| s.frn);
    buf.extend_from_slice(&(sorted.len() as u32).to_le_bytes());
    for s in sorted {
        buf.extend_from_slice(&s.frn.to_le_bytes());
        buf.extend_from_slice(&s.parent_frn.to_le_bytes());
        put(&mut buf, s.name);
        buf.extend_from_slice(&(s.path_components.len() as u32).to_le_bytes());
        for component in &s.path_components { put(&mut buf, component); }
        buf.extend_from_slice(&s.own_bytes.to_le_bytes());
        buf.extend_from_slice(&s.own_files.to_le_bytes());
        buf.extend_from_slice(&s.newest.to_le_bytes());
        buf.extend_from_slice(&s.oldest.to_le_bytes());
        for h in s.hist { buf.extend_from_slice(&h.to_le_bytes()); }
        buf.extend_from_slice(&[s.cache_tag as u8, s.executable as u8, s.cached_ai as u8]);
    }
    fadda_core::sha256(&buf)
}

/// Strict fixture scope: one self-parent root, complete parent graph and
/// exactly representable serialized projection. No claim for a real index
/// with orphan/cycle/incomplete entries or unserialized inventory data.
fn canonical_order(index: &PersistentIndex) -> Result<Vec<u64>, Blocker> {
    if index.schema_version != INDEX_SCHEMA_VERSION || !index.indexed_files.is_empty()
        || index.nodes.is_empty() || index.nodes.len() > MAX_NODES
    {
        return Err(Blocker::UnsupportedProjection);
    }
    let mut roots = Vec::new();
    let mut children: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for (&key, node) in &index.nodes {
        if key != node.frn || node.dirty || !ordinary_component(&node.name) {
            return Err(Blocker::UnsupportedProjection);
        }
        if let Some(ai) = node.cached_ai {
            if ai.flags & CachedAiVerdict::FLAG_VALID == 0
                || ai.flags & !(CachedAiVerdict::FLAG_VALID | CachedAiVerdict::FLAG_ABSTAINED) != 0
                || ai.mtime_secs != node.newest_mtime_secs
                || ai.subtree_bytes != node.subtree_bytes
                || ai.top_class >= 10
                || [ai.junk_conf_bp, ai.veto_conf_bp, ai.top_conf_bp].iter().any(|p| *p > 10_000)
            {
                return Err(Blocker::UnsupportedProjection);
            }
        }
        if node.parent_frn == node.frn {
            let path = node.full_path.to_str().ok_or(Blocker::UnsupportedProjection)?;
            if path.is_empty() || path.len() > u16::MAX as usize {
                return Err(Blocker::UnsupportedProjection);
            }
            roots.push(key);
        } else {
            let parent = index.nodes.get(&node.parent_frn).ok_or(Blocker::InvalidGraph)?;
            if node.full_path != parent.full_path.join(&node.name) {
                return Err(Blocker::InvalidGraph);
            }
            children.entry(node.parent_frn).or_default().push(key);
        }
    }
    if roots.len() != 1 {
        return Err(Blocker::InvalidGraph);
    }
    for c in children.values_mut() { c.sort_unstable(); }
    let mut stack = roots;
    let mut visited = HashSet::new();
    let mut order = Vec::new();
    while let Some(id) = stack.pop() {
        if !visited.insert(id) { return Err(Blocker::InvalidGraph); }
        order.push(id);
        if let Some(c) = children.get(&id) {
            stack.extend(c.iter().rev().copied());
        }
    }
    if order.len() != index.nodes.len() {
        return Err(Blocker::InvalidGraph);
    }
    let mut totals: HashMap<u64, (u64, u32)> = index.nodes.iter()
        .map(|(&frn, n)| (frn, (n.own_bytes, n.own_files)))
        .collect();
    for &frn in order.iter().rev() {
        let current = totals[&frn];
        let parent = index.nodes[&frn].parent_frn;
        if parent != frn {
            let p = totals.get_mut(&parent).ok_or(Blocker::InvalidGraph)?;
            p.0 = p.0.saturating_add(current.0);
            p.1 = p.1.saturating_add(current.1);
        }
    }
    if index.nodes.iter().any(|(&frn, n)| totals[&frn] != (n.subtree_bytes, n.subtree_files)) {
        return Err(Blocker::AggregateMismatch);
    }
    Ok(order)
}

fn canonical_bytes(index: &PersistentIndex) -> Result<Vec<u8>, Blocker> {
    Ok(index.encode_v6_ordered(&canonical_order(index)?))
}

#[derive(Clone, Debug)]
struct FixtureRecord {
    producer: u64,
    epoch: u64,
    retained_source_digest: [u8; 32],
    canonical_rebuild_digest: [u8; 32],
    recorded_candidate_digest: [u8; 32],
}

enum SourceWitness<'a> {
    // Actual proof in this module is only synthetic; no production issuer.
    IndependentFixture { producer: u64, epoch: u64, manifest: &'a Manifest, order: &'a [usize], reserve: usize },
    CandidateDerived(&'a PersistentIndex),
    Unknown,
}

#[derive(Debug, PartialEq, Eq)]
struct ReviewOnlyProof {
    node_count: usize,
    observed_v6_bytes: usize,
    source_digest: [u8; 32],
    canonical_digest: [u8; 32],
    epoch: u64,
    no_action_authority: bool,
}

fn produce_fixture(
    manifest: &Manifest, order: &[usize], reserve: usize, producer: u64, epoch: u64,
) -> Result<(FixtureRecord, Vec<u8>), Blocker> {
    let index = materialize(manifest, order, reserve)?;
    let bytes = canonical_bytes(&index)?;
    let digest = fadda_core::sha256(&bytes);
    Ok((FixtureRecord {
        producer, epoch,
        retained_source_digest: source_digest(manifest),
        canonical_rebuild_digest: digest,
        recorded_candidate_digest: digest,
    }, bytes))
}

fn review_only(
    record: &FixtureRecord, candidate: &[u8], witness: SourceWitness<'_>,
) -> Result<ReviewOnlyProof, Blocker> {
    let (producer, epoch, manifest, order, reserve) = match witness {
        SourceWitness::IndependentFixture { producer, epoch, manifest, order, reserve } =>
            (producer, epoch, manifest, order, reserve),
        SourceWitness::CandidateDerived(parsed) => {
            // A valid decoded candidate cannot itself become independent input.
            let _ = parsed.schema_version;
            return Err(Blocker::SourceNotIndependent);
        }
        SourceWitness::Unknown => return Err(Blocker::SourceNotIndependent),
    };
    if producer != record.producer { return Err(Blocker::ProducerMismatch); }
    if epoch != record.epoch { return Err(Blocker::StaleEpoch); }
    let input_digest = source_digest(manifest);
    if input_digest != record.retained_source_digest { return Err(Blocker::SourceChanged); }
    let independently_materialized = materialize(manifest, order, reserve)?;
    let regenerated = canonical_bytes(&independently_materialized)?;
    let digest = fadda_core::sha256(&regenerated);
    if digest != record.canonical_rebuild_digest { return Err(Blocker::RebuildMismatch); }
    if fadda_core::sha256(candidate) != record.recorded_candidate_digest {
        return Err(Blocker::CandidateChanged);
    }
    if candidate != regenerated.as_slice() { return Err(Blocker::NoncanonicalBytes); }
    // Test-only, no OS identities, issuer, lease or filesystem action.
    Ok(ReviewOnlyProof {
        node_count: independently_materialized.nodes.len(),
        observed_v6_bytes: candidate.len(),
        source_digest: input_digest,
        canonical_digest: digest,
        epoch,
        no_action_authority: true,
    })
}

fn equal_projection(actual: &PersistentIndex, expect: &PersistentIndex) {
    assert_eq!(actual.schema_version, expect.schema_version);
    assert_eq!(actual.volume_serial, expect.volume_serial);
    assert_eq!(actual.usn_journal_id, expect.usn_journal_id);
    assert_eq!(actual.last_usn, expect.last_usn);
    assert_eq!(actual.model_sha_prefix, expect.model_sha_prefix);
    assert_eq!(actual.base_scan_mode, expect.base_scan_mode);
    assert_eq!(actual.mft_total_records, expect.mft_total_records);
    assert_eq!(actual.nodes.len(), expect.nodes.len());
    for (&id, n) in &expect.nodes {
        let a = &actual.nodes[&id];
        assert_eq!(a.frn, n.frn);
        assert_eq!(a.parent_frn, n.parent_frn);
        assert_eq!(a.name, n.name);
        assert_eq!(a.full_path, n.full_path);
        assert_eq!((a.own_bytes, a.own_files, a.subtree_bytes, a.subtree_files),
            (n.own_bytes, n.own_files, n.subtree_bytes, n.subtree_files));
        assert_eq!((a.newest_mtime_secs,a.oldest_mtime_secs), (n.newest_mtime_secs,n.oldest_mtime_secs));
        assert_eq!(a.ext_hist, n.ext_hist);
        assert_eq!((a.has_cache_tag, a.has_executables), (n.has_cache_tag, n.has_executables));
        match (a.cached_ai, n.cached_ai) {
            (None, None) => {},
            (Some(x), Some(y)) => {
                assert_eq!((x.mtime_secs, x.subtree_bytes, x.top_class, x.flags, x.junk_conf_bp, x.veto_conf_bp, x.top_conf_bp),
                    (y.mtime_secs, y.subtree_bytes, y.top_class, y.flags, y.junk_conf_bp, y.veto_conf_bp, y.top_conf_bp));
            },
            _ => panic!("cached AI projected state differs"),
        }
    }
    assert!(actual.indexed_files.is_empty());
}

#[test]
fn canonical_v6_independent_retained_manifest_regenerates_exact_bytes() {
    let source = fixed_manifest();
    // Candidate production and independent regeneration each materialize a
    // fixed source manifest, never parsed candidate bytes. Insertion order
    // and allocation history deliberately differ.
    let (record, bytes) = produce_fixture(&source, &[4, 3, 2, 1, 0], 32, 1, 10).unwrap();
    let independent = fixed_manifest();
    let variants = [
        ([0, 1, 2, 3, 4], 0),
        ([2, 4, 0, 3, 1], 8),
        ([4, 1, 3, 0, 2], 16),
        ([1, 0, 4, 2, 3], 64),
    ];
    for (order, reserve) in variants {
        let fresh = materialize(&independent, &order, reserve).unwrap();
        assert_eq!(canonical_order(&fresh).unwrap(), vec![100, 20, 7, 50, 5]);
        assert_eq!(canonical_bytes(&fresh).unwrap(), bytes);
        let proof = review_only(&record, &bytes, SourceWitness::IndependentFixture {
            producer: 1, epoch: 10, manifest: &independent, order: &order, reserve,
        }).unwrap();
        assert_eq!(proof.node_count, 5);
        assert_eq!(proof.observed_v6_bytes, bytes.len());
        assert!(proof.no_action_authority);
        assert_eq!(proof.source_digest, source_digest(&source));
        assert_eq!(proof.canonical_digest, fadda_core::sha256(&bytes));
        let decoded = PersistentIndex::parse_verified_slice(&bytes).unwrap();
        equal_projection(&decoded, &fresh);
        assert_eq!(canonical_bytes(&decoded).unwrap(), bytes);
    }
    // Reorder the independently authored manifest itself; its fingerprint
    // commits to the source fields, not their insertion order.
    let mut reordered = fixed_manifest();
    reordered.nodes.reverse();
    assert_eq!(source_digest(&reordered), source_digest(&source));
    assert_eq!(canonical_bytes(&materialize(&reordered, &[0,1,2,3,4], 4).unwrap()).unwrap(), bytes);
    assert_ne!(source_digest(&source), fadda_core::sha256(&bytes));
    println!("CANONICAL_V6_POSITIVE independently_materialized_variants=5 nodes=5 bytes={} byte_exact=true source_digest_separate=true parsed_projection_equal=true action_authority=false", bytes.len());
}

#[test]
fn canonical_v6_provenance_epoch_and_noncanonical_controls_withhold() {
    let source = fixed_manifest();
    let independent = fixed_manifest();
    let (record, bytes) = produce_fixture(&source, &[0,1,2,3,4], 4, 1, 10).unwrap();
    let parsed_candidate = PersistentIndex::parse_verified_slice(&bytes).unwrap();
    assert_eq!(review_only(&record, &bytes, SourceWitness::CandidateDerived(&parsed_candidate)), Err(Blocker::SourceNotIndependent));
    assert_eq!(review_only(&record, &bytes, SourceWitness::Unknown), Err(Blocker::SourceNotIndependent));
    fn witness(manifest: &Manifest, producer: u64, epoch: u64) -> SourceWitness<'_> {
        SourceWitness::IndependentFixture {
            manifest, producer, epoch, order: &[4,3,2,1,0], reserve: 8,
        }
    }
    assert_eq!(review_only(&record, &bytes, witness(&independent, 2, 10)), Err(Blocker::ProducerMismatch));
    assert_eq!(review_only(&record, &bytes, witness(&independent, 1, 11)), Err(Blocker::StaleEpoch));

    let mut changed = fixed_manifest();
    changed.nodes[2].own_bytes += 1;
    let changed_bytes = canonical_bytes(&materialize(&changed, &[0,1,2,3,4], 4).unwrap()).unwrap();
    assert_ne!(changed_bytes, bytes);
    assert_eq!(review_only(&record, &bytes, witness(&changed, 1, 10)), Err(Blocker::SourceChanged));

    let mut different_scope = fixed_manifest();
    different_scope.scope = "different-synthetic-scope";
    // Identical byte projection does not establish the retained-source scope.
    assert_eq!(canonical_bytes(&materialize(&different_scope, &[0,1,2,3,4], 4).unwrap()).unwrap(), bytes);
    assert_eq!(review_only(&record, &bytes, witness(&different_scope, 1, 10)), Err(Blocker::SourceChanged));

    let mut candidate_changed = bytes.clone();
    candidate_changed[0] ^= 1; // Synthetic in-memory corruption, no file.
    assert_eq!(review_only(&record, &candidate_changed, witness(&independent, 1, 10)), Err(Blocker::CandidateChanged));
    let mut stale_recipe = record.clone();
    stale_recipe.canonical_rebuild_digest[0] ^= 1;
    assert_eq!(review_only(&stale_recipe, &bytes, witness(&independent, 1, 10)), Err(Blocker::RebuildMismatch));

    // A legitimate different sibling ordering: still parent-before-child,
    // same V6 semantic projection, CRC valid. Not a corrupted legacy cache.
    let same = materialize(&independent, &[1,0,4,3,2], 16).unwrap();
    let alternate = same.encode_v6_ordered(&[100, 50, 5, 20, 7]);
    assert_ne!(alternate, bytes);
    let alternate_parsed = PersistentIndex::parse_verified_slice(&alternate).unwrap();
    equal_projection(&alternate_parsed, &same);
    assert_eq!(canonical_bytes(&alternate_parsed).unwrap(), bytes);
    // Even a record of the exact alternate candidate bytes cannot establish
    // canonical byte equality from independent source.
    let mut recorded_alternate = record.clone();
    recorded_alternate.recorded_candidate_digest = fadda_core::sha256(&alternate);
    assert_eq!(review_only(&recorded_alternate, &alternate, witness(&independent, 1, 10)), Err(Blocker::NoncanonicalBytes));
    println!("CANONICAL_V6_NEGATIVE candidate_derived_refused=true unknown_source_refused=true foreign_producer_refused=true stale_epoch_refused=true mutated_source_refused=true identical_bytes_other_scope_refused=true changed_candidate_refused=true recipe_mismatch_refused=true valid_noncanonical_bytes_refused=true alternate_v6_parser_accepted=true");
}

#[test]
fn canonical_v6_rejects_unserialized_and_incomplete_snapshot_shape() {
    let build = || materialize(&fixed_manifest(), &[0,1,2,3,4], 0).unwrap();
    let mut orphan = build();
    orphan.nodes.get_mut(&7).unwrap().parent_frn = 999;
    assert_eq!(canonical_bytes(&orphan), Err(Blocker::InvalidGraph));

    let mut cycle = build();
    cycle.nodes.get_mut(&20).unwrap().parent_frn = 7;
    assert_eq!(canonical_bytes(&cycle), Err(Blocker::InvalidGraph));

    let mut dirty = build();
    dirty.nodes.get_mut(&5).unwrap().dirty = true;
    assert_eq!(canonical_bytes(&dirty), Err(Blocker::UnsupportedProjection));

    let mut unpersisted = build();
    unpersisted.indexed_files.push(IndexedFileEntry {
        path: PathBuf::from("synthetic-file"), name: "synthetic-file".into(), size_bytes: 3,
        mtime_secs: 1, parent_frn: 20, category: SmartFileCategory::ObservationOnly,
    });
    assert_eq!(canonical_bytes(&unpersisted), Err(Blocker::UnsupportedProjection));

    let mut invalid_ai = build();
    invalid_ai.nodes.get_mut(&5).unwrap().cached_ai.as_mut().unwrap().flags = 0;
    assert_eq!(canonical_bytes(&invalid_ai), Err(Blocker::UnsupportedProjection));

    let mut stale_aggregate = build();
    stale_aggregate.nodes.get_mut(&100).unwrap().subtree_bytes += 1;
    assert_eq!(canonical_bytes(&stale_aggregate), Err(Blocker::AggregateMismatch));
    println!("CANONICAL_V6_SCOPE orphan_refused=true cyclic_graph_refused=true unpersisted_dirty_refused=true unpersisted_indexed_files_refused=true invalid_cached_ai_refused=true aggregate_mismatch_refused=true");
}
