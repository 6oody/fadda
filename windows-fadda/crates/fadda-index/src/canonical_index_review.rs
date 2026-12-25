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

/// Private synthetic producer-generation state. An intentionally bounded model,
/// not an actual scanner, persistence path, cache-file identity, lease or runtime issuer.
mod generation_snapshot {
    use super::*;

    const RECIPE: u32 = 1;
    const MAX_TEXT: usize = 128;
    const MAX_COMPONENTS: usize = 8;
    const MAX_IMAGE: usize = 64 * 1024;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Origin { IndependentFixture, CandidateDerived, Unknown }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum EndOfInput { Complete { observed: usize }, Partial, Failed, Unverified }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Expiry { WarmMutation, ScopeOrModelChanged, Crash, SourceRevoked, InvalidCapture, SourceChanged, CandidateChanged, StartRefused }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Gate {
        EpochExhausted, SourceNotIndependent, InvalidCapture, Incomplete, WrongPhase,
        ForeignProducer, StaleGeneration, Expired, SourceChanged, CandidateChanged,
        Projection(Blocker),
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Generation {
        producer: u64,
        epoch: u64,
        scope: &'static str,
        recipe: u32,
        schema: u32,
        model: [u8; 8],
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct SourceReceipt { generation: Generation, digest: [u8; 32], rows: usize }
    #[derive(Debug, PartialEq, Eq)]
    struct DerivedImage {
        generation: Generation,
        input_digest: [u8; 32],
        bytes: Vec<u8>,
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct ReviewObservation {
        generation: Generation,
        source_digest: [u8; 32],
        canonical_digest: [u8; 32],
        bytes: usize,
        rows: usize,
        no_action_authority: bool,
    }
    struct Capture {
        generation: Generation,
        expected_rows: usize,
        input: Manifest,
    }
    struct Retained {
        receipt: SourceReceipt,
        input: Manifest,
    }
    struct Derived {
        retained: Retained,
        digest: [u8; 32],
        bytes: usize,
    }
    enum Stage {
        Idle,
        Capturing(Capture),
        Sealed(Retained),
        Derived(Derived),
        Verified(Derived, ReviewObservation),
        Expired(Expiry),
    }
    struct Producer {
        // Fixture labels only; no real process identity or persistence semantics.
        instance: u64,
        epoch: u64,
        stage: Stage,
    }

    impl Producer {
        fn new(instance: u64) -> Self {
            Self { instance, epoch: 0, stage: Stage::Idle }
        }

        fn expire(&mut self, reason: Expiry) {
            // Drop all retained input, derivation and observation state.
            self.stage = Stage::Expired(reason);
        }

        fn begin(&mut self, origin: Origin, header: &Manifest, expected_rows: usize) -> Result<Generation, Gate> {
            // Invalidate before any new acquisition, including a refused start.
            self.expire(Expiry::StartRefused);
            self.epoch = self.epoch.checked_add(1).ok_or(Gate::EpochExhausted)?;
            if origin != Origin::IndependentFixture {
                return Err(Gate::SourceNotIndependent);
            }
            if expected_rows == 0 || expected_rows > MAX_NODES ||
                header.scope.is_empty() || header.scope.len() > MAX_TEXT ||
                header.root.is_empty() || header.root.len() > MAX_TEXT {
                return Err(Gate::InvalidCapture);
            }
            let generation = Generation {
                producer: self.instance, epoch: self.epoch, scope: header.scope,
                recipe: RECIPE, schema: INDEX_SCHEMA_VERSION, model: header.model_prefix,
            };
            // Copy only the independently supplied header, never its row vector or a candidate.
            let input = Manifest {
                scope: header.scope, root: header.root, volume_serial: header.volume_serial,
                journal_id: header.journal_id, last_usn: header.last_usn,
                model_prefix: header.model_prefix, mft_total_records: header.mft_total_records,
                nodes: Vec::with_capacity(expected_rows),
            };
            self.stage = Stage::Capturing(Capture { generation, expected_rows, input });
            Ok(generation)
        }

        fn check_generation(&self, generation: Generation) -> Result<(), Gate> {
            if generation.producer != self.instance { return Err(Gate::ForeignProducer); }
            if generation.epoch != self.epoch { return Err(Gate::StaleGeneration); }
            let current = match &self.stage {
                Stage::Capturing(c) => c.generation,
                Stage::Sealed(s) => s.receipt.generation,
                Stage::Derived(d) | Stage::Verified(d, _) => d.retained.receipt.generation,
                Stage::Expired(_) => return Err(Gate::Expired),
                Stage::Idle => return Err(Gate::WrongPhase),
            };
            if current != generation { return Err(Gate::StaleGeneration); }
            Ok(())
        }

        fn append(&mut self, generation: Generation, row: NodeSpec) -> Result<(), Gate> {
            self.check_generation(generation)?;
            let capture = match &mut self.stage {
                Stage::Capturing(c) => c,
                _ => return Err(Gate::WrongPhase),
            };
            if capture.input.nodes.len() >= capture.expected_rows ||
                row.name.is_empty() || row.name.len() > MAX_TEXT ||
                row.path_components.len() > MAX_COMPONENTS ||
                row.path_components.iter().any(|s| s.is_empty() || s.len() > MAX_TEXT) ||
                capture.input.nodes.iter().any(|r| r.frn == row.frn) {
                self.expire(Expiry::InvalidCapture);
                return Err(Gate::InvalidCapture);
            }
            capture.input.nodes.push(row);
            Ok(())
        }

        fn seal(&mut self, generation: Generation, terminal: EndOfInput) -> Result<SourceReceipt, Gate> {
            self.check_generation(generation)?;
            let capture = match &self.stage {
                Stage::Capturing(c) => c,
                _ => return Err(Gate::WrongPhase),
            };
            if terminal != (EndOfInput::Complete { observed: capture.expected_rows }) ||
                capture.input.nodes.len() != capture.expected_rows {
                self.expire(Expiry::InvalidCapture);
                return Err(Gate::Incomplete);
            }
            // Validate representable retained projection without candidate bytes.
            let order: Vec<_> = (0..capture.expected_rows).collect();
            let validate = materialize(&capture.input, &order, 0).and_then(|i| canonical_order(&i));
            if let Err(error) = validate {
                self.expire(Expiry::InvalidCapture);
                return Err(Gate::Projection(error));
            }
            let receipt = SourceReceipt {
                generation, digest: source_digest(&capture.input), rows: capture.expected_rows,
            };
            let prior = std::mem::replace(&mut self.stage, Stage::Expired(Expiry::InvalidCapture));
            let Stage::Capturing(capture) = prior else { unreachable!("checked phase"); };
            self.stage = Stage::Sealed(Retained { receipt, input: capture.input });
            Ok(receipt)
        }

        fn derive(&mut self, receipt: SourceReceipt) -> Result<DerivedImage, Gate> {
            self.check_generation(receipt.generation)?;
            let retained = match &self.stage {
                Stage::Sealed(s) => s,
                _ => return Err(Gate::WrongPhase),
            };
            if receipt != retained.receipt || source_digest(&retained.input) != receipt.digest {
                self.expire(Expiry::SourceChanged);
                return Err(Gate::SourceChanged);
            }
            let order: Vec<_> = (0..receipt.rows).collect();
            let output = materialize(&retained.input, &order, 8).and_then(|index| canonical_bytes(&index));
            let bytes = match output {
                Ok(bytes) if bytes.len() <= MAX_IMAGE => bytes,
                Ok(_) => { self.expire(Expiry::InvalidCapture); return Err(Gate::InvalidCapture); }
                Err(error) => { self.expire(Expiry::InvalidCapture); return Err(Gate::Projection(error)); }
            };
            let digest = fadda_core::sha256(&bytes);
            let prior = std::mem::replace(&mut self.stage, Stage::Expired(Expiry::InvalidCapture));
            let Stage::Sealed(retained) = prior else { unreachable!("checked phase"); };
            self.stage = Stage::Derived(Derived { retained, digest, bytes: bytes.len() });
            Ok(DerivedImage { generation: receipt.generation, input_digest: receipt.digest, bytes })
        }

        fn verify(&mut self, receipt: SourceReceipt, image: &DerivedImage) -> Result<ReviewObservation, Gate> {
            // A stale completion may be rejected without damaging the newer generation.
            self.check_generation(receipt.generation)?;
            self.check_generation(image.generation)?;
            let d = match &self.stage {
                Stage::Derived(d) => d,
                _ => return Err(Gate::WrongPhase),
            };
            if receipt != d.retained.receipt || image.input_digest != receipt.digest ||
                source_digest(&d.retained.input) != receipt.digest ||
                d.retained.input.nodes.len() != receipt.rows {
                self.expire(Expiry::SourceChanged);
                return Err(Gate::SourceChanged);
            }
            // Independently rematerialize the still-retained captured rows, not image bytes.
            let order: Vec<_> = (0..receipt.rows).rev().collect();
            let rebuilt = materialize(&d.retained.input, &order, 16).and_then(|i| canonical_bytes(&i));
            let regenerated = match rebuilt {
                Ok(b) if b.len() <= MAX_IMAGE => b,
                Ok(_) => { self.expire(Expiry::InvalidCapture); return Err(Gate::InvalidCapture); }
                Err(error) => { self.expire(Expiry::InvalidCapture); return Err(Gate::Projection(error)); }
            };
            if regenerated != image.bytes || image.bytes.len() != d.bytes ||
                fadda_core::sha256(&regenerated) != d.digest {
                self.expire(Expiry::CandidateChanged);
                return Err(Gate::CandidateChanged);
            }
            let observation = ReviewObservation {
                generation: receipt.generation, source_digest: receipt.digest,
                canonical_digest: d.digest, bytes: d.bytes, rows: receipt.rows,
                no_action_authority: true,
            };
            let prior = std::mem::replace(&mut self.stage, Stage::Expired(Expiry::InvalidCapture));
            let Stage::Derived(d) = prior else { unreachable!("checked phase"); };
            self.stage = Stage::Verified(d, observation);
            Ok(observation)
        }

        fn current_review(&self, observation: &ReviewObservation) -> Result<(), Gate> {
            self.check_generation(observation.generation)?;
            let (d, current) = match &self.stage {
                Stage::Verified(d, current) => (d, current),
                _ => return Err(Gate::WrongPhase),
            };
            if observation != current || source_digest(&d.retained.input) != current.source_digest ||
                d.retained.receipt.digest != current.source_digest {
                return Err(Gate::SourceChanged);
            }
            Ok(())
        }
    }

    fn capture(producer: &mut Producer, source: &Manifest) -> (Generation, SourceReceipt) {
        let generation = producer.begin(Origin::IndependentFixture, source, source.nodes.len()).unwrap();
        for row in &source.nodes { producer.append(generation, row.clone()).unwrap(); }
        let receipt = producer.seal(generation, EndOfInput::Complete { observed: source.nodes.len() }).unwrap();
        (generation, receipt)
    }

    fn complete(producer: &mut Producer, source: &Manifest) -> (SourceReceipt, DerivedImage, ReviewObservation) {
        let (_, retained) = capture(producer, source);
        let output = producer.derive(retained).unwrap();
        let observation = producer.verify(retained, &output).unwrap();
        (retained, output, observation)
    }

    #[test]
    fn complete_capture_independently_verifies_current_review_only() {
        let source = fixed_manifest();
        let mut producer = Producer::new(1);
        let (generation, retained) = capture(&mut producer, &source);
        assert_eq!(retained.rows, 5);
        assert_eq!(retained.digest, source_digest(&source));
        assert_eq!(generation.epoch, 1);
        let output = producer.derive(retained).unwrap();
        assert_eq!(output.bytes.len(), 530);
        assert_ne!(retained.digest, fadda_core::sha256(&output.bytes));
        let premature = ReviewObservation {
            generation, source_digest: retained.digest, canonical_digest: fadda_core::sha256(&output.bytes),
            rows: 5, bytes: output.bytes.len(), no_action_authority: true,
        };
        assert_eq!(producer.current_review(&premature), Err(Gate::WrongPhase));
        let mut changed_recipe = generation;
        changed_recipe.recipe += 1;
        assert_eq!(producer.check_generation(changed_recipe), Err(Gate::StaleGeneration));
        let mut changed_model = generation;
        changed_model.model[0] ^= 1;
        assert_eq!(producer.check_generation(changed_model), Err(Gate::StaleGeneration));
        let mut changed_scope = generation;
        changed_scope.scope = "other-synthetic-scope";
        assert_eq!(producer.check_generation(changed_scope), Err(Gate::StaleGeneration));
        let observation = producer.verify(retained, &output).unwrap();
        assert!(observation.no_action_authority);
        assert_eq!(observation.canonical_digest, fadda_core::sha256(&output.bytes));
        assert_eq!(observation.source_digest, retained.digest);
        assert_eq!(producer.current_review(&observation), Ok(()));
        // Independent reordering of source events still yields the same bytes,
        // but never the same generation or an old current observation.
        let mut reversed = source.clone();
        reversed.nodes.reverse();
        let (second, rederived, review) = complete(&mut producer, &reversed);
        assert_eq!(second.digest, retained.digest);
        assert_eq!(rederived.bytes, output.bytes);
        assert_ne!(review.generation, observation.generation);
        assert_eq!(producer.current_review(&observation), Err(Gate::StaleGeneration));
        assert_eq!(producer.current_review(&review), Ok(()));
        println!("GENERATION_POSITIVE complete_rows=5 bytes=530 independent_orders=2 source_digest_separate=true derived_not_verified_refused=true scope_model_recipe_bound=true current_generation=true action_authority=false");
    }

    #[test]
    fn incomplete_unverified_and_candidate_derived_capture_never_verifies() {
        let source = fixed_manifest();
        let mut producer = Producer::new(2);
        let (_, _, previous) = complete(&mut producer, &source);
        for terminal in [EndOfInput::Partial, EndOfInput::Failed, EndOfInput::Unverified, EndOfInput::Complete { observed: 4 }] {
            let id = producer.begin(Origin::IndependentFixture, &source, 5).unwrap();
            for row in &source.nodes { producer.append(id, row.clone()).unwrap(); }
            assert_eq!(producer.seal(id, terminal), Err(Gate::Incomplete));
            assert_eq!(producer.check_generation(id), Err(Gate::Expired));
        }
        let id = producer.begin(Origin::IndependentFixture, &source, 5).unwrap();
        producer.append(id, source.nodes[0].clone()).unwrap();
        assert_eq!(producer.seal(id, EndOfInput::Complete { observed: 5 }), Err(Gate::Incomplete));
        let id = producer.begin(Origin::IndependentFixture, &source, 5).unwrap();
        // No sealed receipt exists; even a simulated premature receipt cannot derive.
        let premature = SourceReceipt { generation: id, digest: source_digest(&source), rows: 5 };
        assert_eq!(producer.derive(premature), Err(Gate::WrongPhase));
        producer.expire(Expiry::Crash);
        assert_eq!(producer.derive(premature), Err(Gate::Expired));
        assert_eq!(producer.current_review(&previous), Err(Gate::StaleGeneration));
        for origin in [Origin::CandidateDerived, Origin::Unknown] {
            assert_eq!(producer.begin(origin, &source, 5), Err(Gate::SourceNotIndependent));
        }
        println!("GENERATION_INCOMPLETE partial_failed_unverified_wrong_count=4 short_rows=1 premature_derive_refused=true crash_before_completion_refused=true candidate_or_unknown_origin=2");
    }

    #[test]
    fn generation_expiry_and_warm_mutation_retire_old_observations() {
        let source = fixed_manifest();
        let mut producer = Producer::new(3);
        for reason in [Expiry::WarmMutation, Expiry::ScopeOrModelChanged, Expiry::Crash, Expiry::SourceRevoked] {
            let (retained, image, observation) = complete(&mut producer, &source);
            producer.expire(reason);
            assert_eq!(producer.current_review(&observation), Err(Gate::Expired));
            assert_eq!(producer.verify(retained, &image), Err(Gate::Expired));
            assert!(matches!(producer.stage, Stage::Expired(r) if r == reason));
        }
        let (old, old_image, old_review) = complete(&mut producer, &source);
        let (_, fresh) = capture(&mut producer, &source);
        let fresh_image = producer.derive(fresh).unwrap();
        assert_eq!(old.digest, fresh.digest);
        assert_eq!(old_image.bytes, fresh_image.bytes);
        assert_eq!(producer.verify(old, &old_image), Err(Gate::StaleGeneration));
        assert_eq!(producer.verify(fresh, &old_image), Err(Gate::StaleGeneration));
        let fresh_review = producer.verify(fresh, &fresh_image).unwrap();
        assert_eq!(producer.current_review(&fresh_review), Ok(()));
        assert_eq!(producer.current_review(&old_review), Err(Gate::StaleGeneration));
        let mut restarted = Producer::new(4);
        let (_, _, restarted_review) = complete(&mut restarted, &source);
        assert_eq!(restarted.current_review(&fresh_review), Err(Gate::ForeignProducer));
        assert_eq!(restarted.current_review(&restarted_review), Ok(()));
        println!("GENERATION_EXPIRY warm_scope_model_crash_revoked=4 stale_identical_candidate_refused=true stale_callback_preserves_new=true new_instance_old_review_refused=true");
    }

    #[test]
    fn replaced_or_changed_retained_input_and_candidate_are_withheld() {
        let source = fixed_manifest();
        let mut producer = Producer::new(5);
        let mut other = Producer::new(6);
        let (_, retained) = capture(&mut producer, &source);
        let (_, replacement) = capture(&mut other, &source);
        assert_eq!(replacement.digest, retained.digest);
        assert_eq!(producer.derive(replacement), Err(Gate::ForeignProducer));
        let output = producer.derive(retained).unwrap();
        // Test-only internal corruption of retained input, not a caller mutator.
        if let Stage::Derived(d) = &mut producer.stage { d.retained.input.nodes[2].own_bytes += 1; }
        assert_eq!(producer.verify(retained, &output), Err(Gate::SourceChanged));
        assert_eq!(producer.check_generation(retained.generation), Err(Gate::Expired));

        let (_, retained) = capture(&mut producer, &source);
        let mut image = producer.derive(retained).unwrap();
        image.bytes[0] ^= 1; // Only synthetic Vec bytes.
        assert_eq!(producer.verify(retained, &image), Err(Gate::CandidateChanged));
        assert_eq!(producer.check_generation(retained.generation), Err(Gate::Expired));

        let (_, retained) = capture(&mut producer, &source);
        let mut image = producer.derive(retained).unwrap();
        image.input_digest = [0; 32];
        assert_eq!(producer.verify(retained, &image), Err(Gate::SourceChanged));
        assert_eq!(producer.check_generation(retained.generation), Err(Gate::Expired));

        let (_, retained) = capture(&mut producer, &source);
        let image = producer.derive(retained).unwrap();
        let mut wrong = retained;
        wrong.digest[0] ^= 1;
        assert_eq!(producer.verify(wrong, &image), Err(Gate::SourceChanged));

        println!("GENERATION_REPLACED foreign_identical_source_refused=true changed_retained_source_refused=true changed_candidate_refused=true candidate_wrong_source_binding_refused=true wrong_receipt_refused=true");
    }

    #[test]
    fn bounded_capture_and_epoch_overflow_fail_closed() {
        let source = fixed_manifest();
        let mut producer = Producer::new(7);
        for expected in [0, MAX_NODES + 1] {
            assert_eq!(producer.begin(Origin::IndependentFixture, &source, expected), Err(Gate::InvalidCapture));
        }
        let id = producer.begin(Origin::IndependentFixture, &source, 5).unwrap();
        producer.append(id, source.nodes[0].clone()).unwrap();
        assert_eq!(producer.append(id, source.nodes[0].clone()), Err(Gate::InvalidCapture));
        let id = producer.begin(Origin::IndependentFixture, &source, 1).unwrap();
        producer.append(id, source.nodes[0].clone()).unwrap();
        assert_eq!(producer.append(id, source.nodes[1].clone()), Err(Gate::InvalidCapture));
        let id = producer.begin(Origin::IndependentFixture, &source, 5).unwrap();
        let mut too_deep = source.nodes[0].clone();
        too_deep.path_components = vec!["fixture"; MAX_COMPONENTS + 1];
        assert_eq!(producer.append(id, too_deep), Err(Gate::InvalidCapture));
        let id = producer.begin(Origin::IndependentFixture, &source, 5).unwrap();
        let mut bad = source.clone();
        bad.nodes[2].parent_frn = 123456;
        for row in bad.nodes { producer.append(id, row).unwrap(); }
        assert_eq!(producer.seal(id, EndOfInput::Complete { observed: 5 }), Err(Gate::Projection(Blocker::InvalidGraph)));
        producer.epoch = u64::MAX;
        assert_eq!(producer.begin(Origin::IndependentFixture, &source, 5), Err(Gate::EpochExhausted));
        assert!(matches!(producer.stage, Stage::Expired(Expiry::StartRefused)));
        println!("GENERATION_BOUNDS row_count_limits=2 duplicate_refused=true excess_row_refused=true depth_refused=true projection_refused=true epoch_overflow_refused=true");
    }
}
