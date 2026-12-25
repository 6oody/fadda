//! Review explanations for separately supplied evidence.
//!
//! This module is presentation-only. It neither classifies SAFE nor mints or
//! validates a cleanup capability, and it does not open files. Documented app
//! categories are not proof of current ownership or reproducibility.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewMaterial {
    Personal,
    Installed,
    OsManaged,
    Mixed,
    Unknown,
    Downloaded,
    Generated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerProvenance {
    Unknown,
    DocumentedCategory,
    Confirmed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RebuildAvailability {
    Unknown,
    OfflineNeeded,
    VerifiedAvailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewActivity {
    Unknown,
    Active,
    Inactive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReviewEvidence {
    pub material: ReviewMaterial,
    pub owner: OwnerProvenance,
    pub rebuild: RebuildAvailability,
    pub activity: ReviewActivity,
    pub indexed_newest_mtime_secs: Option<u64>,
    pub indexed_now_secs: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewReason {
    PersonalMaterial,
    InstalledDependency,
    SystemManaged,
    MixedContents,
    ContentsUnconfirmed,
    RetainOffline,
    OwnerUnconfirmed,
    ActiveUse,
    ActivityUnconfirmed,
    RebuildUnconfirmed,
    AgeMissing,
    AgeFuture,
    GeneratedReview,
    DownloadReview,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewDisposition {
    Retain,
    Abstain,
    ReviewOnly,
}

impl ReviewReason {
    pub fn disposition(self) -> ReviewDisposition {
        match self {
            Self::PersonalMaterial | Self::InstalledDependency | Self::SystemManaged
            | Self::RetainOffline => ReviewDisposition::Retain,
            Self::GeneratedReview | Self::DownloadReview => ReviewDisposition::ReviewOnly,
            _ => ReviewDisposition::Abstain,
        }
    }

    pub fn copy_ar(self) -> &'static str {
        match self {
            Self::PersonalMaterial => "البيانات تشير لملفات شخصية؛ احتفظ بيها.",
            Self::InstalledDependency => "ملفات ممكن يعتمد عليها برنامج مثبت.",
            Self::SystemManaged => "ملفات بيديرها ويندوز؛ احتفظ بيها.",
            Self::MixedContents => "المجلد ممكن يضم أنواع ملفات مختلفة.",
            Self::ContentsUnconfirmed => "نوع محتوى المجلد مش مؤكد.",
            Self::RetainOffline => "ممكن تحتاج الملفات للشغل من غير إنترنت.",
            Self::OwnerUnconfirmed => "ملكية المجلد للبرنامج مش مؤكدة.",
            Self::ActiveUse => "البيانات تشير لاستخدام حالي.",
            Self::ActivityUnconfirmed => "مش معروف لو المجلد قيد الاستخدام.",
            Self::RebuildUnconfirmed => "إمكانية إعادة تكوين الملفات مش مؤكدة.",
            Self::AgeMissing => "وقت آخر تعديل في الفهرس مش متاح.",
            Self::AgeFuture => "تاريخ التعديل بعد وقت الفحص.",
            Self::GeneratedReview => "ملفات مولدة؛ للمراجعة فقط.",
            Self::DownloadReview => "نسخ تنزيل؛ للمراجعة فقط.",
        }
    }

    pub fn copy_en(self) -> &'static str {
        match self {
            Self::PersonalMaterial => "Evidence indicates personal material; retain it.",
            Self::InstalledDependency => "An installed program may need these files.",
            Self::SystemManaged => "Windows-managed material; retain it.",
            Self::MixedContents => "This folder may contain mixed material.",
            Self::ContentsUnconfirmed => "The contents are unconfirmed.",
            Self::RetainOffline => "These files may be needed for offline work.",
            Self::OwnerUnconfirmed => "Application ownership is unconfirmed.",
            Self::ActiveUse => "Evidence indicates current activity.",
            Self::ActivityUnconfirmed => "Current activity is unknown.",
            Self::RebuildUnconfirmed => "Rebuild availability is unconfirmed.",
            Self::AgeMissing => "Indexed modification time is unavailable.",
            Self::AgeFuture => "Modification time is later than the index clock.",
            Self::GeneratedReview => "Generated material; review only.",
            Self::DownloadReview => "Downloaded copies; review only.",
        }
    }
}

pub const REVIEW_AUTHORITY_NOTE_AR: &str = "الشرح للمراجعة بس، مش إذن بالحذف.";
pub const REVIEW_AUTHORITY_NOTE_EN: &str = "Explanation only; no cleanup authorization.";

pub fn explain_review(evidence: ReviewEvidence) -> ReviewReason {
    match evidence.material {
        ReviewMaterial::Personal => return ReviewReason::PersonalMaterial,
        ReviewMaterial::Installed => return ReviewReason::InstalledDependency,
        ReviewMaterial::OsManaged => return ReviewReason::SystemManaged,
        ReviewMaterial::Mixed => return ReviewReason::MixedContents,
        ReviewMaterial::Unknown => return ReviewReason::ContentsUnconfirmed,
        ReviewMaterial::Downloaded | ReviewMaterial::Generated => {}
    }
    if evidence.rebuild == RebuildAvailability::OfflineNeeded {
        return ReviewReason::RetainOffline;
    }
    if evidence.owner != OwnerProvenance::Confirmed {
        return ReviewReason::OwnerUnconfirmed;
    }
    match evidence.activity {
        ReviewActivity::Active => return ReviewReason::ActiveUse,
        ReviewActivity::Unknown => return ReviewReason::ActivityUnconfirmed,
        ReviewActivity::Inactive => {}
    }
    if evidence.rebuild != RebuildAvailability::VerifiedAvailable {
        return ReviewReason::RebuildUnconfirmed;
    }
    let (Some(newest), Some(now)) = (
        evidence.indexed_newest_mtime_secs.filter(|n| *n > 0),
        evidence.indexed_now_secs.filter(|n| *n > 0),
    ) else {
        return ReviewReason::AgeMissing;
    };
    if newest > now {
        return ReviewReason::AgeFuture;
    }
    // Timestamp existence is not permission or a reliable activity check.
    match evidence.material {
        ReviewMaterial::Generated => ReviewReason::GeneratedReview,
        ReviewMaterial::Downloaded => ReviewReason::DownloadReview,
        _ => ReviewReason::ContentsUnconfirmed,
    }
}

/// Projection of facts already available in the ordinary index. A matched
/// rule documents a category only; it cannot create Confirmed ownership,
/// known session state, or verified availability. Unmapped material stays
/// Unknown. Older timestamps do not elevate these observations to ReviewOnly.
pub fn indexed_review_evidence(
    rule_id: Option<&str>,
    newest_mtime_secs: u64,
    now_secs: u64,
) -> ReviewEvidence {
    let material = match rule_id {
        Some("win_temp" | "user_temp" | "win_crashdumps") => ReviewMaterial::Mixed,
        Some("win_wer") => ReviewMaterial::OsManaged,
        Some("pip_cache" | "cargo_cache" | "chromium_component_crx_cache") => ReviewMaterial::Downloaded,
        Some("win_rdp_bitmap_cache" | "electron_cacheddata") => ReviewMaterial::Generated,
        Some(id) if id.starts_with("sys_review_") => ReviewMaterial::OsManaged,
        _ => ReviewMaterial::Unknown,
    };
    ReviewEvidence {
        material,
        owner: if rule_id.is_some() {
            OwnerProvenance::DocumentedCategory
        } else {
            OwnerProvenance::Unknown
        },
        rebuild: RebuildAvailability::Unknown,
        activity: ReviewActivity::Unknown,
        indexed_newest_mtime_secs: (newest_mtime_secs > 0).then_some(newest_mtime_secs),
        indexed_now_secs: (now_secs > 0).then_some(now_secs),
    }
}

/// Short user-facing explanation for existing indexed observations. The
/// descriptive rule identifier is not independently verified ownership, so
/// the previous automatic-rebuild wording is not appropriate for these rows.
pub fn indexed_reason_copy(
    rule_id: Option<&str>,
    newest_mtime_secs: u64,
    now_secs: u64,
) -> (&'static str, &'static str) {
    let reason = explain_review(indexed_review_evidence(rule_id, newest_mtime_secs, now_secs));
    match rule_id {
        Some("win_temp" | "user_temp") =>
            ("ملفات مؤقتة؛ ممكن تشمل شغل لسه ما خلصش.", "Temporary material may include unfinished work."),
        Some("pip_cache") =>
            ("كاش pip؛ ممكن تحتاجه من غير إنترنت.", "pip cache may be needed offline."),
        Some("win_wer" | "win_crashdumps") =>
            ("ملفات تشخيص؛ ممكن تحتاجها للمراجعة.", "Diagnostics may still be needed for review."),
        Some("cargo_cache") =>
            ("كاش Cargo محتمل؛ إتاحته من غير إنترنت مش مؤكدة.", "Possible Cargo cache; offline rebuild availability is unconfirmed."),
        Some("win_rdp_bitmap_cache") =>
            ("كاش جلسة بعيدة محتمل؛ حالة الاتصال مش مؤكدة.", "Possible remote-session cache; reconnect availability is unconfirmed."),
        Some("chromium_component_crx_cache") =>
            ("أرشيف مكونات محتمل؛ إعادة التنزيل مش مؤكدة.", "Possible component archives; download availability is unconfirmed."),
        Some("electron_cacheddata") =>
            ("بيانات مولدة محتملة؛ استخدام البرنامج مش مؤكد.", "Possibly generated data; current app activity is unconfirmed."),
        Some(id) if id.starts_with("sys_review_") =>
            ("فئة بيديرها ويندوز؛ للعرض فقط.", "Windows-managed category; observation only."),
        Some(_) =>
            ("فئة محتملة؛ المالك وإعادة التكوين مش مؤكدين.", "Potential category; owner and rebuild availability are unconfirmed."),
        None => (reason.copy_ar(), reason.copy_en()),
    }
}

/// Available classifier signals, never independently established ownership.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexedReviewBasis {
    PathCategory,
    ModelSignal,
    ReferenceSignal,
    OtherObservation,
}

pub fn indexed_review_basis(
    rule_id: Option<&str>,
    has_model_signal: bool,
    has_cache_reference: bool,
) -> IndexedReviewBasis {
    if rule_id.is_some() {
        IndexedReviewBasis::PathCategory
    } else if has_model_signal {
        IndexedReviewBasis::ModelSignal
    } else if has_cache_reference {
        IndexedReviewBasis::ReferenceSignal
    } else {
        IndexedReviewBasis::OtherObservation
    }
}

impl IndexedReviewBasis {
    pub fn copy_ar(self) -> &'static str {
        match self {
            Self::PathCategory => "فئة متوقعة من القاعدة",
            Self::ModelSignal => "إشارة من النموذج",
            Self::ReferenceSignal => "إشارة من مرجع التصنيف",
            Self::OtherObservation => "ملاحظة من التحليل",
        }
    }
}

pub const INDEXED_PROVENANCE_UNCONFIRMED_AR: &str = "الملكية المستقلة: غير مثبتة";
pub const INDEXED_PROOF_NEEDED_AR: &str = "مطلوب: إثبات المصدر وعدم الاستخدام وإمكانية إعادة التكوين.";
pub const INDEXED_PROVENANCE_UNCONFIRMED_EN: &str = "Independent provenance: unverified.";
pub const INDEXED_PROOF_NEEDED_EN: &str = "Need verified source, inactive use and rebuild availability.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_review_copy_preserves_uncertainty_and_signal_basis() {
        for (rule, expected) in [
            (Some("cargo_cache"), "offline rebuild"),
            (Some("win_rdp_bitmap_cache"), "reconnect"),
            (Some("chromium_component_crx_cache"), "download"),
            (Some("electron_cacheddata"), "activity"),
            (Some("firefox_cache2"), "unconfirmed"),
            (Some("pip_cache"), "needed offline"),
            (Some("sys_review_hiberfil"), "observation only"),
            (None, "unconfirmed"),
        ] {
            for (newest, now) in [(0, 100), (80, 100), (110, 100), (80, 0)] {
                let facts = indexed_review_evidence(rule, newest, now);
                assert_ne!(facts.owner, OwnerProvenance::Confirmed);
                assert_eq!(facts.activity, ReviewActivity::Unknown);
                assert_eq!(facts.rebuild, RebuildAvailability::Unknown);
                assert_ne!(explain_review(facts).disposition(), ReviewDisposition::ReviewOnly);
                let (ar, en) = indexed_reason_copy(rule, newest, now);
                assert!(!ar.is_empty());
                assert!(en.contains(expected), "{en}");
                assert!(!en.contains("automatically") && !en.contains("safe to delete"));
            }
        }
        assert_eq!(indexed_review_basis(Some("rule"), true, true), IndexedReviewBasis::PathCategory);
        assert_eq!(indexed_review_basis(None, true, true), IndexedReviewBasis::ModelSignal);
        assert_eq!(indexed_review_basis(None, false, true), IndexedReviewBasis::ReferenceSignal);
        assert_eq!(indexed_review_basis(None, false, false), IndexedReviewBasis::OtherObservation);
        assert!(INDEXED_PROVENANCE_UNCONFIRMED_AR.contains("غير مثبتة"));
        assert!(INDEXED_PROVENANCE_UNCONFIRMED_EN.contains("unverified"));
        assert!(REVIEW_AUTHORITY_NOTE_EN.contains("no cleanup authorization"));
    }
}
