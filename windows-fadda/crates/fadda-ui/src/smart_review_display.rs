//! Display-only descriptions of the evidence actually carried by Smart findings.
//! These fields have no verified retention, rebuild, current activation or match
//! provenance. Never interpret a category label, age, or size as action authority.
//! The producer's existing order/cap and all action gates remain unchanged.

use crate::state::format_bytes_human;
use fadda_core::{SmartFileCategory, SmartFinding, SmartReviewOrigin};

pub(crate) const SMART_REVIEW_ORDER_AR: &str =
    "الترتيب حسب الحجم المنطقي المسجّل، مش أولوية حذف أو مساحة مستردّة. الاحتفاظ والحاجة للنت غير مقاسين.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewSize {
    RecordedLogical(u64),
    ZeroUnconfirmed,
    SaturationBoundary,
}

impl ReviewSize {
    fn from_recorded(value: u64) -> Self {
        match value {
            0 => Self::ZeroUnconfirmed,
            u64::MAX => Self::SaturationBoundary,
            value => Self::RecordedLogical(value),
        }
    }

    pub(crate) fn label_ar(self) -> String {
        match self {
            Self::RecordedLogical(bytes) => format_bytes_human(bytes),
            Self::ZeroUnconfirmed | Self::SaturationBoundary => "غير مؤكد".into(),
        }
    }

    pub(crate) const fn caption_ar(self) -> &'static str {
        match self {
            Self::RecordedLogical(_) => "منطقي مسجّل",
            Self::ZeroUnconfirmed => "صفر مسجّل",
            Self::SaturationBoundary => "عند الحد",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewHint {
    InstallerCandidate,
    ArchiveCandidate,
    LargeCandidate,
    DuplicateUnconfirmed,
    LeftoverCandidate,
    DiagnosticCandidate,
    SystemCategoryCandidate,
    TempCacheCandidate,
    ObservationOnly,
}

impl ReviewHint {
    fn from_category(category: SmartFileCategory) -> Self {
        match category {
            SmartFileCategory::OldInstaller => Self::InstallerCandidate,
            SmartFileCategory::ArchiveOrBackup => Self::ArchiveCandidate,
            SmartFileCategory::LargeForgotten => Self::LargeCandidate,
            SmartFileCategory::DuplicateCopy => Self::DuplicateUnconfirmed,
            SmartFileCategory::DeadLeftover => Self::LeftoverCandidate,
            SmartFileCategory::LogOrDump => Self::DiagnosticCandidate,
            SmartFileCategory::SystemReview => Self::SystemCategoryCandidate,
            SmartFileCategory::TempOrCache => Self::TempCacheCandidate,
            SmartFileCategory::ObservationOnly => Self::ObservationOnly,
        }
    }

    pub(crate) const fn label_ar(self) -> &'static str {
        match self {
            Self::InstallerCandidate => "تثبيت محتمل",
            Self::ArchiveCandidate => "أرشيف محتمل",
            Self::LargeCandidate => "ملف كبير محتمل",
            Self::DuplicateUnconfirmed => "تطابق غير مؤكد",
            Self::LeftoverCandidate => "بقايا محتملة",
            Self::DiagnosticCandidate => "تشخيص محتمل",
            Self::SystemCategoryCandidate => "فئة نظام محتملة",
            Self::TempCacheCandidate => "كاش / مؤقت محتمل",
            Self::ObservationOnly => "ملاحظة فقط",
        }
    }
}

/// This projection deliberately cannot consume a path, an age, a free-form
/// reason, or selected-state evidence to assert ownership or verified contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReviewDisplay {
    pub(crate) hint: ReviewHint,
    pub(crate) size: ReviewSize,
}

impl ReviewDisplay {
    pub(crate) fn of(finding: &SmartFinding) -> Self {
        Self {
            hint: ReviewHint::from_category(finding.category),
            size: ReviewSize::from_recorded(finding.size_bytes),
        }
    }
}

/// The two small captions identify a recorded origin and one missing
/// prerequisite, not independently verified ownership or rebuild evidence.
/// Exact rule IDs are used only to select display copy; no path rematch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReviewOriginCaption {
    pub(crate) basis: &'static str,
    pub(crate) missing: &'static str,
}

impl ReviewOriginCaption {
    pub(crate) fn of(origin: &SmartReviewOrigin) -> Self {
        let (basis, missing) = match origin {
            SmartReviewOrigin::RecordedReviewRule { rule_id } => match rule_id.as_str() {
                "cargo_cache" => ("قاعدة Cargo", "ناقص: نسخة محلية"),
                "pip_cache" => ("قاعدة pip", "ناقص: نسخة محلية"),
                "firefox_cache2" => ("قاعدة Firefox", "ناقص: مصدر المحتوى"),
                "chromium_cache_data" => ("قاعدة HTTP", "ناقص: مصدر المحتوى"),
                "cloud_app_cachestorage" => ("قاعدة تخزين ويب", "ناقص: الاحتفاظ"),
                "win_rdp_bitmap_cache" => ("قاعدة RDP", "ناقص: الاحتفاظ"),
                "chromium_component_crx_cache" => ("قاعدة CRX", "ناقص: حالة التحديث"),
                "chromium_grshadercache" => ("قاعدة رسم", "ناقص: مدخلات البناء"),
                "chromium_gpucache" => ("قاعدة GPU", "ناقص: مدخلات البناء"),
                "electron_cacheddata" => ("قاعدة IDE", "ناقص: مصدر متوافق"),
                "win_temp" | "user_temp" => ("قاعدة مؤقت", "ناقص: الاستخدام"),
                "sys_review_windows_old" => ("تقرير نظام", "خيار الرجوع؟"),
                "sys_review_recycle_bin" => ("تقرير نظام", "احتياج الاسترجاع؟"),
                "sys_review_hiberfil" | "sys_review_pagefile" | "sys_review_restore_points" => {
                    ("تقرير نظام", "الحجم للعرض")
                }
                "sys_review_winsxs" | "sys_review_patchcache" => ("تقرير نظام", "مراجعة النظام"),
                "sys_review_prefetch" => ("تقرير نظام", "الأثر غير مقاس"),
                _ => ("قاعدة مسجّلة", "لا إثبات مستقل"),
            },
            SmartReviewOrigin::AnalyzedObservation => ("ملاحظة تحليل", "لا إثبات مستقل"),
            SmartReviewOrigin::IndexedFileMetadata => ("فهرس فقط", "الحجم مش دليل"),
            SmartReviewOrigin::Unavailable => ("دليل غير متاح", "لا إثبات مستقل"),
        };
        Self { basis, missing }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn finding(category: SmartFileCategory, size_bytes: u64, age_days: u32) -> SmartFinding {
        SmartFinding {
            id: "synthetic".into(),
            path: PathBuf::from(r"G:\Fixture\App\Cache"),
            name: "Cache".into(),
            size_bytes,
            file_count: 1,
            age_days,
            category,
            reason_ar: "سبب غير مثبت مستقلًا".into(),
            is_dir: false,
            review_origin: fadda_core::SmartReviewOrigin::Unavailable,
            selected: false,
        }
    }

    #[test]
    fn smart_review_hints_do_not_infer_retention_age_or_match_from_lexical_inputs() {
        use SmartFileCategory::*;
        let choices = [
            (OldInstaller, "تثبيت محتمل"),
            (ArchiveOrBackup, "أرشيف محتمل"),
            (LargeForgotten, "ملف كبير محتمل"),
            (DuplicateCopy, "تطابق غير مؤكد"),
            (DeadLeftover, "بقايا محتملة"),
            (LogOrDump, "تشخيص محتمل"),
            (SystemReview, "فئة نظام محتملة"),
            (TempOrCache, "كاش / مؤقت محتمل"),
            (ObservationOnly, "ملاحظة فقط"),
        ];
        for (category, label) in choices {
            let original = finding(category, 8 * 1024 * 1024, 0);
            let projection = ReviewDisplay::of(&original);
            assert_eq!(projection.hint.label_ar(), label);
            assert_eq!(
                projection.size,
                ReviewSize::RecordedLogical(8 * 1024 * 1024)
            );
            // Same lexical record can describe both retained and disposable data.
            // Independent true facts are NOT available to this presentation.
            for (path, age, reason) in [
                (r"G:\Fixture\App\Cache", 0, "retained material, synthetic"),
                (r"G:\Fixture\App\Cache", 0, "rebuildable output, synthetic"),
                (
                    r"G:\Fixture\Downloads\Windows.old",
                    180,
                    "personal, synthetic",
                ),
                (r"G:\Fixture\Photos\Temp", 1, "activity unknown, synthetic"),
            ] {
                let mut hypothetical = original.clone();
                hypothetical.path = PathBuf::from(path);
                hypothetical.name = "different-name".into();
                hypothetical.age_days = age;
                hypothetical.reason_ar = reason.into();
                hypothetical.selected = true;
                assert_eq!(ReviewDisplay::of(&hypothetical), projection);
                assert_eq!(
                    hypothetical.offers_manual_quarantine(),
                    original.offers_manual_quarantine()
                );
            }
            assert_eq!(ReviewDisplay::of(&original), projection);
            assert_eq!(
                original.offers_manual_quarantine(),
                !matches!(category, DuplicateCopy | ObservationOnly)
            );
        }
        assert!(SMART_REVIEW_ORDER_AR.contains("مش أولوية حذف"));
        assert!(SMART_REVIEW_ORDER_AR.contains("مساحة مستردّة"));
        assert!(SMART_REVIEW_ORDER_AR.contains("الاحتفاظ والحاجة للنت غير مقاسين"));
        println!("SMART_REVIEW_HINTS all_nine_categories=true matched_lexical_contradictions=36 unknown_age_not_old=true duplicate_category_not_verified=true retention_offline_unmeasured=true action_gate_unchanged=true");
    }

    #[test]
    fn smart_review_size_keeps_recorded_values_distinct_from_unproved_zero_and_saturation() {
        use SmartFileCategory::ObservationOnly;
        for (bytes, expected) in [
            (0, ReviewSize::ZeroUnconfirmed),
            (1, ReviewSize::RecordedLogical(1)),
            (1024 * 1024, ReviewSize::RecordedLogical(1024 * 1024)),
            (u64::MAX - 1, ReviewSize::RecordedLogical(u64::MAX - 1)),
            (u64::MAX, ReviewSize::SaturationBoundary),
        ] {
            let record = finding(ObservationOnly, bytes, 0);
            let projected = ReviewDisplay::of(&record).size;
            assert_eq!(projected, expected);
            if let ReviewSize::RecordedLogical(_) = expected {
                assert_eq!(projected.label_ar(), format_bytes_human(bytes));
                assert_eq!(projected.caption_ar(), "منطقي مسجّل");
            } else {
                assert_eq!(projected.label_ar(), "غير مؤكد");
            }
            assert!(!record.offers_manual_quarantine());
            assert_eq!(record.size_bytes, bytes);
        }
        assert_eq!(ReviewSize::ZeroUnconfirmed.caption_ar(), "صفر مسجّل");
        assert_eq!(ReviewSize::SaturationBoundary.caption_ar(), "عند الحد");
        println!("SMART_REVIEW_SIZE five_boundaries=true positive_recorded_logical=true zero_and_max_exactness_unproved=true bytes_unchanged=true no_reclaim=true no_issuer=true");
    }
}
