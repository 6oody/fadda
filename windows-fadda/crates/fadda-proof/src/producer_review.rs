//! Test-only private projection of two independently retained owned-producer
//! observations. No issuer/ingestion or production caller exists. The private
//! retained capture is a prerequisite, not an authentication primitive.
//! Nothing here is a cleanup verdict, token, path authority, or filesystem API.

use std::num::NonZeroU64;

const MAX_RECEIPT_BYTES: usize = 16 * 1024;
const MAX_ARTIFACT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Digest([u8; 32]);

fn digest(bytes: &[u8]) -> Digest {
    Digest(fadda_core::sha256(bytes))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Epoch(NonZeroU64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ScopeId(NonZeroU64);

/// Opaque slot of an exact observed artifact, never a path or file capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ArtifactSlot(NonZeroU64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProducerKind {
    OwnedCargoSyntheticLibrary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KnownInputs {
    manifest: Digest,
    source_manifest: Digest,
    toolchain: Digest,
    configuration: Digest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ObservedInputs {
    manifest: Option<Digest>,
    source_manifest: Option<Digest>,
    toolchain: Option<Digest>,
    configuration: Option<Digest>,
}

impl ObservedInputs {
    fn known(self) -> Option<KnownInputs> {
        Some(KnownInputs {
            manifest: self.manifest?,
            source_manifest: self.source_manifest?,
            toolchain: self.toolchain?,
            configuration: self.configuration?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KnownBinding {
    producer: ProducerKind,
    epoch: Epoch,
    artifact: ArtifactSlot,
    inputs: KnownInputs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ObservedBinding {
    producer: Option<ProducerKind>,
    epoch: Option<Epoch>,
    artifact: Option<ArtifactSlot>,
    inputs: ObservedInputs,
}

impl ObservedBinding {
    fn known(self) -> Option<KnownBinding> {
        Some(KnownBinding {
            producer: self.producer?,
            epoch: self.epoch?,
            artifact: self.artifact?,
            inputs: self.inputs.known()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunRole {
    Original,
    IndependentRebuild,
}

/// A retained observation from a separately trusted future capture boundary.
/// No deserializer, public constructor, or production issuer is provided.
/// The projection cannot authenticate a caller who fabricates both sides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RunSeal {
    binding: KnownBinding,
    role: RunRole,
    scope: ScopeId,
    receipt_digest: Digest,
    artifact_digest: Digest,
    logical_bytes: u64,
    observed_compile_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RetainedCapture {
    binding: KnownBinding,
    original: RunSeal,
    rebuilt: RunSeal,
}

/// Raw producer receipt bytes and exact locally parsed fields are both bound
/// to the matching retained seal. Paths, producer invocation, and parsing
/// untrusted logs are intentionally outside this projection.
#[derive(Clone, Copy)]
struct ObservedRun<'a> {
    binding: ObservedBinding,
    role: Option<RunRole>,
    scope: Option<ScopeId>,
    /// Cargo's raw fresh flag is true on reused output, false on actual compilation.
    cargo_fresh: Option<bool>,
    complete: Option<bool>,
    receipt: Option<&'a [u8]>,
    artifact: Option<&'a [u8]>,
    claimed_artifact_digest: Option<Digest>,
    claimed_logical_bytes: Option<u64>,
    observed_compile_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExternalQuiescence {
    Unproved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReviewScope {
    ExactArtifactOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReviewOnly {
    artifact: ArtifactSlot,
    /// Observed logical content length, not allocated/reclaimable bytes.
    observed_logical_bytes: u64,
    /// Historical measured compile durations of these two observations.
    /// They are not a future rebuild-cost estimate.
    original_compile_ms: u64,
    rebuilt_compile_ms: u64,
    external_quiescence: ExternalQuiescence,
    scope: ReviewScope,
}

fn match_run<'a>(
    binding: KnownBinding,
    seal: RunSeal,
    observed: ObservedRun<'a>,
) -> Option<&'a [u8]> {
    if seal.binding != binding
        || observed.binding.known()? != binding
        || observed.role? != seal.role
        || observed.scope? != seal.scope
        || observed.cargo_fresh != Some(false)
        || observed.complete != Some(true)
        || observed.claimed_artifact_digest? != seal.artifact_digest
        || observed.claimed_logical_bytes? != seal.logical_bytes
        || observed.observed_compile_ms? != seal.observed_compile_ms
    {
        return None;
    }
    let receipt = observed.receipt?;
    let artifact = observed.artifact?;
    if receipt.is_empty()
        || receipt.len() > MAX_RECEIPT_BYTES
        || artifact.is_empty()
        || artifact.len() > MAX_ARTIFACT_BYTES
        || artifact.len() as u64 != seal.logical_bytes
        || digest(receipt) != seal.receipt_digest
        || digest(artifact) != seal.artifact_digest
    {
        return None;
    }
    Some(artifact)
}

fn project_review(
    current: ObservedBinding,
    retained: RetainedCapture,
    original: ObservedRun<'_>,
    rebuilt: ObservedRun<'_>,
) -> Option<ReviewOnly> {
    if current.known()? != retained.binding
        || retained.original.role != RunRole::Original
        || retained.rebuilt.role != RunRole::IndependentRebuild
        || retained.original.scope == retained.rebuilt.scope
        || retained.original.receipt_digest == retained.rebuilt.receipt_digest
    {
        return None;
    }
    let a = match_run(retained.binding, retained.original, original)?;
    let b = match_run(retained.binding, retained.rebuilt, rebuilt)?;
    // Independently observed actual bytes, not two matching path names or
    // caller-supplied digest claims. The slices are only in-memory evidence;
    // no current physical file identity or external activity is established.
    if a != b {
        return None;
    }
    Some(ReviewOnly {
        artifact: retained.binding.artifact,
        observed_logical_bytes: a.len() as u64,
        original_compile_ms: retained.original.observed_compile_ms,
        rebuilt_compile_ms: retained.rebuilt.observed_compile_ms,
        external_quiescence: ExternalQuiescence::Unproved,
        scope: ReviewScope::ExactArtifactOnly,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECEIPT_A: &[u8] = b"owned synthetic producer receipt A";
    const RECEIPT_B: &[u8] = b"owned synthetic producer receipt B";
    const ARTIFACT: &[u8] = b"independently observed synthetic artifact bytes";
    const DIFFERENT: &[u8] = b"independently observed synthetic artifact BYTEs";

    fn id(n: u64) -> NonZeroU64 {
        NonZeroU64::new(n).unwrap()
    }

    fn fixture() -> (
        ObservedBinding,
        RetainedCapture,
        ObservedRun<'static>,
        ObservedRun<'static>,
    ) {
        // Own synthetic bytes and the hosted Cargo witness's typed shape,
        // not the actual hosted rlib bytes (which were not exported).
        let inputs = KnownInputs {
            manifest: digest(b"synthetic exact manifest"),
            source_manifest: digest(b"synthetic retained source and lock manifest"),
            toolchain: digest(b"synthetic pinned compiler/sysroot census"),
            configuration: digest(b"synthetic frozen controlled configuration"),
        };
        let binding = KnownBinding {
            producer: ProducerKind::OwnedCargoSyntheticLibrary,
            epoch: Epoch(id(7)),
            artifact: ArtifactSlot(id(11)),
            inputs,
        };
        let current = ObservedBinding {
            producer: Some(binding.producer),
            epoch: Some(binding.epoch),
            artifact: Some(binding.artifact),
            inputs: ObservedInputs {
                manifest: Some(inputs.manifest),
                source_manifest: Some(inputs.source_manifest),
                toolchain: Some(inputs.toolchain),
                configuration: Some(inputs.configuration),
            },
        };
        let make = |role, scope, receipt: &'static [u8], observed_compile_ms| {
            let seal = RunSeal {
                binding,
                role,
                scope,
                receipt_digest: digest(receipt),
                artifact_digest: digest(ARTIFACT),
                logical_bytes: ARTIFACT.len() as u64,
                observed_compile_ms,
            };
            let observed = ObservedRun {
                binding: current,
                role: Some(role),
                scope: Some(scope),
                cargo_fresh: Some(false),
                complete: Some(true),
                receipt: Some(receipt),
                artifact: Some(ARTIFACT),
                claimed_artifact_digest: Some(seal.artifact_digest),
                claimed_logical_bytes: Some(seal.logical_bytes),
                observed_compile_ms: Some(observed_compile_ms),
            };
            (seal, observed)
        };
        let (original, a) = make(RunRole::Original, ScopeId(id(1)), RECEIPT_A, 4);
        let (rebuilt, b) = make(RunRole::IndependentRebuild, ScopeId(id(2)), RECEIPT_B, 5);
        (
            current,
            RetainedCapture {
                binding,
                original,
                rebuilt,
            },
            a,
            b,
        )
    }

    #[test]
    fn producer_review_exact_current_pair_is_review_only() {
        let (current, capture, a, b) = fixture();
        assert_eq!(
            project_review(current, capture, a, b),
            Some(ReviewOnly {
                artifact: capture.binding.artifact,
                observed_logical_bytes: ARTIFACT.len() as u64,
                original_compile_ms: 4,
                rebuilt_compile_ms: 5,
                external_quiescence: ExternalQuiescence::Unproved,
                scope: ReviewScope::ExactArtifactOnly,
            })
        );
    }

    #[test]
    fn producer_review_missing_or_stale_current_binding_refuses() {
        let (current, capture, a, b) = fixture();
        let mut stale = current;
        stale.epoch = Some(Epoch(id(8)));
        assert!(project_review(stale, capture, a, b).is_none());
        stale = current;
        stale.epoch = None;
        assert!(project_review(stale, capture, a, b).is_none());
        stale = current;
        stale.artifact = Some(ArtifactSlot(id(12)));
        assert!(project_review(stale, capture, a, b).is_none());
        stale = current;
        stale.artifact = None;
        assert!(project_review(stale, capture, a, b).is_none());
        stale = current;
        stale.producer = None;
        assert!(project_review(stale, capture, a, b).is_none());
    }

    #[test]
    fn producer_review_each_missing_or_changed_identity_refuses() {
        let (current, capture, a, b) = fixture();
        let bad = Some(digest(b"different identity"));
        for wrong in [None, bad] {
            for field in 0..4 {
                let mut value = current.inputs;
                match field {
                    0 => value.manifest = wrong,
                    1 => value.source_manifest = wrong,
                    2 => value.toolchain = wrong,
                    _ => value.configuration = wrong,
                }
                let mut current_wrong = current;
                current_wrong.inputs = value;
                assert!(project_review(current_wrong, capture, a, b).is_none());
                let mut a_wrong = a;
                a_wrong.binding.inputs = value;
                assert!(project_review(current, capture, a_wrong, b).is_none());
                let mut b_wrong = b;
                b_wrong.binding.inputs = value;
                assert!(project_review(current, capture, a, b_wrong).is_none());
            }
        }
    }

    #[test]
    fn producer_review_fresh_complete_roles_and_scope_are_exact() {
        let (current, capture, a, b) = fixture();
        for wrong in [Some(true), None] {
            let mut changed = a;
            changed.cargo_fresh = wrong;
            assert!(project_review(current, capture, changed, b).is_none());
        }
        for wrong in [Some(false), None] {
            let mut changed = b;
            changed.complete = wrong;
            assert!(project_review(current, capture, a, changed).is_none());
        }
        let mut changed = a;
        changed.role = Some(RunRole::IndependentRebuild);
        assert!(project_review(current, capture, changed, b).is_none());
        changed = a;
        changed.role = None;
        assert!(project_review(current, capture, changed, b).is_none());
        changed = b;
        changed.scope = Some(capture.original.scope);
        assert!(project_review(current, capture, a, changed).is_none());
        changed = b;
        changed.scope = None;
        assert!(project_review(current, capture, a, changed).is_none());
        // Even internally matching seals cannot reuse one run scope.
        let mut shared = capture;
        shared.rebuilt.scope = shared.original.scope;
        changed = b;
        changed.scope = Some(shared.original.scope);
        assert!(project_review(current, shared, a, changed).is_none());
        assert!(project_review(current, capture, b, a).is_none());
    }

    #[test]
    fn producer_review_other_file_or_stale_observation_refuses() {
        let (current, capture, a, b) = fixture();
        let mut wrong = a;
        wrong.binding.artifact = Some(ArtifactSlot(id(12)));
        assert!(project_review(current, capture, wrong, b).is_none());
        wrong = b;
        wrong.binding.epoch = Some(Epoch(id(8)));
        assert!(project_review(current, capture, a, wrong).is_none());
        wrong = a;
        wrong.binding.artifact = None;
        assert!(project_review(current, capture, wrong, b).is_none());
    }

    #[test]
    fn producer_review_raw_receipt_and_independent_ledger_are_bound() {
        let (current, capture, a, b) = fixture();
        for bad in [None, Some(&b""[..]), Some(&b"forged record"[..])] {
            let mut changed = a;
            changed.receipt = bad;
            assert!(project_review(current, capture, changed, b).is_none());
        }
        let mut copied = capture;
        copied.rebuilt.receipt_digest = copied.original.receipt_digest;
        let mut changed = b;
        changed.receipt = a.receipt;
        assert!(project_review(current, copied, a, changed).is_none());
        let mut forged_ledger = capture;
        forged_ledger.original.binding.epoch = Epoch(id(8));
        assert!(project_review(current, forged_ledger, a, b).is_none());
        let too_long = vec![b'x'; MAX_RECEIPT_BYTES + 1];
        let mut oversized = capture;
        oversized.original.receipt_digest = digest(&too_long);
        let mut changed = a;
        changed.receipt = Some(&too_long);
        assert!(project_review(current, oversized, changed, b).is_none());
    }

    #[test]
    fn producer_review_exact_bytes_not_merely_supplied_hashes() {
        let (current, capture, a, b) = fixture();
        assert_eq!(ARTIFACT.len(), DIFFERENT.len());
        let mut changed = b;
        changed.artifact = Some(DIFFERENT);
        assert!(project_review(current, capture, a, changed).is_none());
        changed.claimed_artifact_digest = Some(digest(DIFFERENT));
        assert!(project_review(current, capture, a, changed).is_none());
        // Even a separately sealed but different peer output cannot prove a
        // successful byte-exact rebuild of the original artifact.
        let mut different_peer = capture;
        different_peer.rebuilt.artifact_digest = digest(DIFFERENT);
        assert!(project_review(current, different_peer, a, changed).is_none());
        let mut changed = a;
        changed.claimed_logical_bytes = Some(ARTIFACT.len() as u64 + 1);
        assert!(project_review(current, capture, changed, b).is_none());
        changed = a;
        changed.claimed_artifact_digest = None;
        assert!(project_review(current, capture, changed, b).is_none());
        changed = a;
        changed.claimed_logical_bytes = None;
        assert!(project_review(current, capture, changed, b).is_none());
        changed = a;
        changed.artifact = None;
        assert!(project_review(current, capture, changed, b).is_none());
    }

    #[test]
    fn producer_review_tiny_bound_and_nonempty_artifact_are_required() {
        let (current, capture, a, b) = fixture();
        let oversized = vec![b'x'; MAX_ARTIFACT_BYTES + 1];
        for invalid in [&b""[..], oversized.as_slice()] {
            let mut ledger = capture;
            ledger.original.logical_bytes = invalid.len() as u64;
            ledger.original.artifact_digest = digest(invalid);
            let mut changed = a;
            changed.artifact = Some(invalid);
            changed.claimed_logical_bytes = Some(ledger.original.logical_bytes);
            changed.claimed_artifact_digest = Some(ledger.original.artifact_digest);
            assert!(project_review(current, ledger, changed, b).is_none());
        }
    }

    #[test]
    fn producer_review_unknown_cost_is_not_measured_zero() {
        let (current, capture, a, b) = fixture();
        let mut changed = b;
        changed.observed_compile_ms = None;
        assert!(project_review(current, capture, a, changed).is_none());
        changed.observed_compile_ms = Some(0);
        assert!(project_review(current, capture, a, changed).is_none());
        let mut zero = capture;
        zero.rebuilt.observed_compile_ms = 0;
        let receipt = project_review(current, zero, a, changed).unwrap();
        assert_eq!(receipt.rebuilt_compile_ms, 0);
        assert_eq!(receipt.external_quiescence, ExternalQuiescence::Unproved);
    }
}
