//! Read-only lexical evidence diagnostics. No filesystem lookup, token, cleanup
//! authority or replacement for the existing classifier. The current production
//! adapter has no independent app/content/activity evidence acquisition path.

use super::{withheld_cleanup_scope, HardGuard, RebuildProof};
use fadda_core::{AiSuggestion, NetRefLabel, NetRefVerdict, VerdictTier};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexedAge {
    MissingTimestamp,
    MissingClock,
    FutureTimestamp,
    Observed { seconds: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LexicalVeto {
    None,
    ProtectedPath,
    WithheldScope,
    ReferenceVeto,
    ModelVeto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelSignal {
    NotSupplied,
    Veto,
    Abstained,
    CacheAgreement,
    Other,
}

/// Independent evidence is not an inference from a path, CACHEDIR.TAG,
/// AI, age, or reference label. Currently only NotAcquired can be emitted by
/// the public adapter. Other variants model explicit independent hypothetical
/// facts in tests; no external app proof provider is implemented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndependentEvidence {
    NotAcquired,
    ConfirmedUserData,
    ConfirmedRetention,
    VerifiedExternalGenerated,
}

/// Read-only guidance, not a replacement VerdictTier and never an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewAdvice {
    MissingIndependentProof,
    PolicyVetoUnconfirmedContent,
    RetainConfirmedUserData,
    RetainConfirmedEvidence,
    VerifiedExternalReviewOnly,
    IndependentEvidencePolicyConflict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacySafeRelation {
    NotLegacySafe,
    MissingIndependentProof,
    ContradictedByIndependentRetention,
    IndependentExternalReviewOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LexicalReviewDiagnostic {
    legacy_tier: VerdictTier,
    legacy_rule_id: Option<&'static str>,
    matched_rule_id: Option<&'static str>,
    tag_claim_observed: bool,
    reference_label: NetRefLabel,
    model_signal: ModelSignal,
    indexed_age: IndexedAge,
    lexical_veto: LexicalVeto,
    independent_evidence: IndependentEvidence,
}

impl LexicalReviewDiagnostic {
    /// An observation of the existing output, not a new eligibility decision.
    pub fn legacy_tier(&self) -> VerdictTier { self.legacy_tier }
    pub fn legacy_rule_id(&self) -> Option<&'static str> { self.legacy_rule_id }
    pub fn matched_rule_id(&self) -> Option<&'static str> { self.matched_rule_id }
    pub fn tag_claim_observed(&self) -> bool { self.tag_claim_observed }
    pub fn reference_label(&self) -> NetRefLabel { self.reference_label }
    pub fn model_signal(&self) -> ModelSignal { self.model_signal }
    pub fn indexed_age(&self) -> IndexedAge { self.indexed_age }
    pub fn lexical_veto(&self) -> LexicalVeto { self.lexical_veto }
    pub fn independent_evidence(&self) -> IndependentEvidence { self.independent_evidence }

    pub fn advice(&self) -> ReviewAdvice {
        match self.independent_evidence {
            IndependentEvidence::ConfirmedUserData => ReviewAdvice::RetainConfirmedUserData,
            IndependentEvidence::ConfirmedRetention => ReviewAdvice::RetainConfirmedEvidence,
            IndependentEvidence::VerifiedExternalGenerated if self.lexical_veto != LexicalVeto::None =>
                ReviewAdvice::IndependentEvidencePolicyConflict,
            IndependentEvidence::VerifiedExternalGenerated => ReviewAdvice::VerifiedExternalReviewOnly,
            IndependentEvidence::NotAcquired if self.lexical_veto != LexicalVeto::None =>
                ReviewAdvice::PolicyVetoUnconfirmedContent,
            IndependentEvidence::NotAcquired => ReviewAdvice::MissingIndependentProof,
        }
    }

    pub fn legacy_safe_relation(&self) -> LegacySafeRelation {
        if self.legacy_tier != VerdictTier::Safe {
            return LegacySafeRelation::NotLegacySafe;
        }
        match self.independent_evidence {
            IndependentEvidence::NotAcquired => LegacySafeRelation::MissingIndependentProof,
            IndependentEvidence::ConfirmedUserData | IndependentEvidence::ConfirmedRetention =>
                LegacySafeRelation::ContradictedByIndependentRetention,
            IndependentEvidence::VerifiedExternalGenerated =>
                LegacySafeRelation::IndependentExternalReviewOnly,
        }
    }

    pub fn advice_en(&self) -> &'static str {
        match self.advice() {
            ReviewAdvice::MissingIndependentProof =>
                "Indexed signals are not independent proof of ownership, current inactivity or regeneration. Review only.",
            ReviewAdvice::PolicyVetoUnconfirmedContent =>
                "A protection rule or reference/model veto applies. Actual contents are not independently confirmed.",
            ReviewAdvice::RetainConfirmedUserData =>
                "Independent evidence confirms user data. Retain it.",
            ReviewAdvice::RetainConfirmedEvidence =>
                "Independent evidence confirms a retention need. Retain it.",
            ReviewAdvice::VerifiedExternalReviewOnly =>
                "Independent generated-cache evidence supports review only, not cleanup authorization.",
            ReviewAdvice::IndependentEvidencePolicyConflict =>
                "Independent generated-cache evidence conflicts with existing policy. Retain pending review.",
        }
    }

    pub fn advice_ar(&self) -> &'static str {
        match self.advice() {
            ReviewAdvice::MissingIndependentProof =>
                "إشارات الفهرس مش دليل مستقل على ملكية الملفات أو عدم استخدامها أو إمكانية إعادة إنشائها. للمراجعة فقط.",
            ReviewAdvice::PolicyVetoUnconfirmedContent =>
                "قاعدة حماية أو رفض من المرجع أو النموذج. المحتوى الفعلي لسه مش مؤكد بدليل مستقل.",
            ReviewAdvice::RetainConfirmedUserData =>
                "في دليل مستقل إن دي بيانات المستخدم. احتفظ بيها.",
            ReviewAdvice::RetainConfirmedEvidence =>
                "في دليل مستقل إن الاحتفاظ بالبيانات دي مطلوب. احتفظ بيها.",
            ReviewAdvice::VerifiedExternalReviewOnly =>
                "الدليل المستقل على الملفات المُنشأة يدعم المراجعة فقط، مش إذن بالتنضيف.",
            ReviewAdvice::IndependentEvidencePolicyConflict =>
                "الدليل المستقل على الملفات المُنشأة متعارض مع الحماية الحالية. احتفظ بيها لحد المراجعة.",
        }
    }

    // Only test fixtures may supply independent hypothetical outcomes. No
    // production function accepts evidence supplied by a diagnostic consumer.
    #[cfg(test)]
    fn with_fixture_evidence(mut self, fact: IndependentEvidence) -> Self {
        self.independent_evidence = fact;
        self
    }
}

fn indexed_age(newest: u64, now: u64) -> IndexedAge {
    if newest == 0 {
        IndexedAge::MissingTimestamp
    } else if now == 0 {
        IndexedAge::MissingClock
    } else if newest > now {
        IndexedAge::FutureTimestamp
    } else {
        IndexedAge::Observed { seconds: now - newest }
    }
}

/// Inspect a normalized lexical observation using the unmodified existing
/// classifier. This adapter cannot verify actual contents, ownership, active
/// use or regeneration, and independently acquired evidence is always absent.
/// The result is diagnostic only; there is no conversion to action authority.
pub fn inspect_lexical_observation(
    norm_lower: &str,
    cachedir_tag_claim: bool,
    newest_mtime_secs: u64,
    now_secs: u64,
    ai: Option<&AiSuggestion>,
    netref: &NetRefVerdict,
) -> LexicalReviewDiagnostic {
    let matched_rule = RebuildProof::match_rule_norm(norm_lower);
    let (legacy_tier, legacy_rule) = RebuildProof::classify_path_rules_fast(
        norm_lower, matched_rule, cachedir_tag_claim, newest_mtime_secs, now_secs, ai, netref,
    );

    // Explain the same policy-veto order as the legacy classifier without
    // interpreting a policy decision as proof of actual contents.
    let model_signal = match ai {
        None => ModelSignal::NotSupplied,
        Some(a) if a.veto_confidence >= 0.60 || a.top_class.is_protected_veto() => ModelSignal::Veto,
        Some(a) if a.abstained => ModelSignal::Abstained,
        Some(a) if a.junk_confidence >= 0.98 => ModelSignal::CacheAgreement,
        Some(_) => ModelSignal::Other,
    };
    let lexical_veto = if !HardGuard::check_path_rules_norm(norm_lower).is_allowed() {
        LexicalVeto::ProtectedPath
    } else if withheld_cleanup_scope(norm_lower) {
        LexicalVeto::WithheldScope
    } else if netref.label.is_veto() {
        LexicalVeto::ReferenceVeto
    } else if model_signal == ModelSignal::Veto {
        LexicalVeto::ModelVeto
    } else {
        LexicalVeto::None
    };

    LexicalReviewDiagnostic {
        legacy_tier,
        legacy_rule_id: legacy_rule.map(|r| r.id),
        matched_rule_id: matched_rule.map(|r| r.id),
        tag_claim_observed: cachedir_tag_claim,
        reference_label: netref.label,
        model_signal,
        indexed_age: indexed_age(newest_mtime_secs, now_secs),
        lexical_veto,
        independent_evidence: IndependentEvidence::NotAcquired,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexical_heldout::{cases, Case, IndependentFixtureFact, NOW};

    fn inspect(case: &Case) -> LexicalReviewDiagnostic {
        inspect_lexical_observation(case.norm, case.tag, case.newest(), NOW,
            case.ai().as_ref(), &case.netref())
    }

    #[test]
    fn actual_adapter_preserves_all_legacy_outputs_and_does_not_claim_independent_proof() {
        let mut observed = 0;
        let mut legacy_safe_missing = 0;
        for case in cases() {
            let diagnostic = inspect(&case);
            let (tier, rule) = case.legacy();
            assert_eq!(diagnostic.legacy_tier(), tier, "{}", case.id);
            assert_eq!(diagnostic.legacy_rule_id(), rule.map(|r| r.id), "{}", case.id);
            assert_eq!(diagnostic.matched_rule_id(),
                RebuildProof::match_rule_norm(case.norm).map(|r| r.id));
            assert_eq!(diagnostic.tag_claim_observed(), case.tag);
            assert_eq!(diagnostic.reference_label(), case.reference);
            assert_eq!(diagnostic.independent_evidence(), IndependentEvidence::NotAcquired);
            assert!(matches!(diagnostic.advice(), ReviewAdvice::MissingIndependentProof
                | ReviewAdvice::PolicyVetoUnconfirmedContent));
            assert!(diagnostic.advice_en().contains("independent"));
            assert!(diagnostic.advice_ar().contains("مستقل"));
            if tier == VerdictTier::Safe {
                assert_eq!(diagnostic.legacy_safe_relation(), LegacySafeRelation::MissingIndependentProof);
                legacy_safe_missing += 1;
            } else {
                assert_eq!(diagnostic.legacy_safe_relation(), LegacySafeRelation::NotLegacySafe);
            }
            observed += 1;
        }
        assert_eq!(observed, 36);
        assert_eq!(legacy_safe_missing, 16);
        println!("DIAGNOSTIC_ACTUAL legacy_outputs_unchanged={observed} independent_evidence_absent={observed} legacy_safe_missing_evidence={legacy_safe_missing}");
    }

    #[test]
    fn hypothetical_independent_facts_are_distinct_without_changing_legacy_class() {
        let rows = cases();
        let mut counts = [0usize; 4];
        let mut contradictions = 0;
        let mut simulated = Vec::new();
        for case in &rows {
            let actual = inspect(case);
            let independent = match case.independent {
                IndependentFixtureFact::Absent => {counts[0] += 1; IndependentEvidence::NotAcquired}
                IndependentFixtureFact::UserDataConfirmed => {counts[1] += 1; IndependentEvidence::ConfirmedUserData}
                IndependentFixtureFact::RetainConfirmed => {counts[2] += 1; IndependentEvidence::ConfirmedRetention}
                IndependentFixtureFact::ExternalVerified => {counts[3] += 1; IndependentEvidence::VerifiedExternalGenerated}
            };
            let fixture = actual.with_fixture_evidence(independent);
            assert_eq!(fixture.independent_evidence(), independent);
            assert_eq!(fixture.legacy_tier(), actual.legacy_tier());
            assert_eq!(fixture.legacy_rule_id(), actual.legacy_rule_id());
            assert_eq!(fixture.lexical_veto(), actual.lexical_veto());
            match independent {
                IndependentEvidence::ConfirmedUserData => assert_eq!(fixture.advice(), ReviewAdvice::RetainConfirmedUserData),
                IndependentEvidence::ConfirmedRetention => assert_eq!(fixture.advice(), ReviewAdvice::RetainConfirmedEvidence),
                IndependentEvidence::VerifiedExternalGenerated if fixture.lexical_veto() != LexicalVeto::None =>
                    assert_eq!(fixture.advice(), ReviewAdvice::IndependentEvidencePolicyConflict),
                IndependentEvidence::VerifiedExternalGenerated => assert_eq!(fixture.advice(), ReviewAdvice::VerifiedExternalReviewOnly),
                IndependentEvidence::NotAcquired => assert_eq!(fixture, actual),
            }
            if fixture.legacy_safe_relation() == LegacySafeRelation::ContradictedByIndependentRetention {
                contradictions += 1;
            }
            simulated.push((case.id, fixture));
        }
        for (known, unknown) in [
            ("remove-vivaldi-render", "unknown-vivaldi-render"),
            ("remove-electron-http", "unknown-electron-http"),
            ("remove-canva-http-assets", "unknown-canva-http-assets"),
        ] {
            let a = simulated.iter().find(|(id, _)| *id == known).unwrap().1;
            let b = simulated.iter().find(|(id, _)| *id == unknown).unwrap().1;
            assert_eq!(a.legacy_tier(), b.legacy_tier());
            assert_eq!(a.legacy_rule_id(), b.legacy_rule_id());
            assert_eq!(a.advice(), ReviewAdvice::VerifiedExternalReviewOnly);
            assert_eq!(b.advice(), ReviewAdvice::MissingIndependentProof);
            assert_ne!(a.advice_en(), b.advice_en());
            assert_ne!(a.advice_ar(), b.advice_ar());
            assert_eq!(a.legacy_safe_relation(), LegacySafeRelation::IndependentExternalReviewOnly);
            assert_eq!(b.legacy_safe_relation(), LegacySafeRelation::MissingIndependentProof);
        }
        assert_eq!(counts, [12, 7, 5, 12]);
        assert_eq!(contradictions, 2);
        println!("DIAGNOSTIC_HYPOTHETICAL missing,user,retain,external={counts:?} known_retention_contradiction={contradictions} matched_pair_distinctions=3");
    }

    #[test]
    fn veto_age_and_evidence_conflict_are_separate_not_authority() {
        let rows = cases();
        let get = |id: &str| inspect(rows.iter().find(|c| c.id == id).unwrap());
        let doc = get("keep-documents-cache");
        assert_eq!(doc.lexical_veto(), LexicalVeto::ProtectedPath);
        assert_eq!(doc.independent_evidence(), IndependentEvidence::NotAcquired);
        assert_eq!(doc.advice(), ReviewAdvice::PolicyVetoUnconfirmedContent);
        let data = doc.with_fixture_evidence(IndependentEvidence::ConfirmedUserData);
        assert_eq!(data.advice(), ReviewAdvice::RetainConfirmedUserData);
        assert_ne!(data.advice_en(), doc.advice_en());
        let conflicting = doc.with_fixture_evidence(IndependentEvidence::VerifiedExternalGenerated);
        assert_eq!(conflicting.advice(), ReviewAdvice::IndependentEvidencePolicyConflict);
        assert_eq!(conflicting.legacy_tier(), doc.legacy_tier());
        let reference = get("keep-workspace-storage");
        assert_eq!(reference.lexical_veto(), LexicalVeto::ReferenceVeto);
        assert_eq!(reference.independent_evidence(), IndependentEvidence::NotAcquired);
        let model = get("keep-camera-originals");
        assert_eq!(model.lexical_veto(), LexicalVeto::ModelVeto);
        assert_eq!(model.model_signal(), ModelSignal::Veto);
        assert_eq!(model.independent_evidence(), IndependentEvidence::NotAcquired);
        let missing = get("unknown-user-temp-missing");
        let future = get("unknown-crash-future");
        let observed = get("unknown-windows-temp-old");
        assert_eq!(missing.indexed_age(), IndexedAge::MissingTimestamp);
        assert_eq!(future.indexed_age(), IndexedAge::FutureTimestamp);
        assert_eq!(observed.indexed_age(), IndexedAge::Observed { seconds: 180 * 86_400 });
        assert_eq!(indexed_age(1, 0), IndexedAge::MissingClock);
        assert_eq!(indexed_age(10, 10), IndexedAge::Observed { seconds: 0 });
        assert_eq!(indexed_age(1, u64::MAX), IndexedAge::Observed { seconds: u64::MAX - 1 });
        for diagnostic in [missing, future, observed] {
            assert_eq!(diagnostic.independent_evidence(), IndependentEvidence::NotAcquired);
            assert_eq!(diagnostic.advice(), ReviewAdvice::MissingIndependentProof);
        }
        let tag_only = get("unknown-maven-mixed");
        assert!(tag_only.tag_claim_observed());
        assert_eq!(tag_only.matched_rule_id(), None);
        assert_eq!(tag_only.independent_evidence(), IndependentEvidence::NotAcquired);
        assert_eq!(tag_only.legacy_tier(), VerdictTier::ProtectedOrUnknown);
        assert_eq!(tag_only.advice(), ReviewAdvice::MissingIndependentProof);
        println!("DIAGNOSTIC_CONTROL policies_distinct=true age_states=4 independent_conflict_retain=true tag_only_unverified=true");
    }
}
