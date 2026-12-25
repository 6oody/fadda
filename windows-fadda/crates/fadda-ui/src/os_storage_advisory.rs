//! General Windows storage guidance, not a finding, ownership check, or action.
//! Deliberately no path, setting, profile, byte count, or cleanup inputs.
//! Microsoft Support (Windows 10/11), consulted 2026-12-25:
//! https://support.microsoft.com/en-us/windows/experience/storage-filemanagement/manage-drive-space-with-storage-sense
//! https://support.microsoft.com/en-gb/windows/experience/storage-filemanagement/free-up-drive-space-in-windows

pub(crate) const HEADING_AR: &str = "دليل عام لمراجعة تخزين ويندوز";
pub(crate) const SCOPE_AR: &str =
    "مش نتيجة فحص ولا توصية بحذف ملف. إعدادات ويندوز على جهازك مش مقاسة.";
pub(crate) const SYSTEM_SCOPE_AR: &str =
    "ميزة إدارة التخزين (Storage Sense) تخص قرص النظام وإعدادات كل مستخدم.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StorageAdvisoryTopic {
    PersonalDownloads,
    PreviousWindowsInstallation,
    CloudOnDemand,
    TemporaryFiles,
    RecycleBin,
}

impl StorageAdvisoryTopic {
    pub(crate) const ALL: [Self; 5] = [
        Self::PersonalDownloads,
        Self::PreviousWindowsInstallation,
        Self::CloudOnDemand,
        Self::TemporaryFiles,
        Self::RecycleBin,
    ];

    pub(crate) const fn heading_ar(self) -> &'static str {
        match self {
            Self::PersonalDownloads => "التنزيلات الشخصية",
            Self::PreviousWindowsInstallation => "نسخة ويندوز السابقة",
            Self::CloudOnDemand => "الملفات السحابية",
            Self::TemporaryFiles => "الملفات المؤقتة",
            Self::RecycleBin => "سلة المحذوفات",
        }
    }

    pub(crate) const fn details_ar(self) -> &'static str {
        match self {
            Self::PersonalDownloads =>
                "قد تكون ملفات مهمة. إدارة التخزين لا تزيل التنزيلات افتراضيًا؛ راجع اختيارك الشخصي.",
            Self::PreviousWindowsInstallation =>
                "إزالة Windows.old الخاصة بالترقية تلغي الرجوع لإصدار ويندوز السابق، ومش ممكن التراجع عن ده.",
            Self::CloudOnDemand =>
                "الملفات المتاحة أونلاين فقط تحتاج نت ومساحة عند تنزيلها. مع النت الضعيف راجع الاحتفاظ بنسخة محلية؛ الملفات المحددة للاحتفاظ على الجهاز مستثناة من إدارة التخزين.",
            Self::TemporaryFiles =>
                "الاسم Temp مش دليل إن الملف غير مهم. راجع فئات ويندوز وحالة استخدام التطبيق.",
            Self::RecycleBin =>
                "مدة الاحتفاظ حسب إعداداتك. راجع الملفات اللي ممكن تحتاج ترجعها قبل أي قرار؛ التفريغ يزيلها من السلة.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_education_keeps_unmeasured_policy_and_consequences_distinct() {
        use StorageAdvisoryTopic::*;
        assert_eq!(StorageAdvisoryTopic::ALL,
            [PersonalDownloads, PreviousWindowsInstallation, CloudOnDemand, TemporaryFiles, RecycleBin]);
        assert!(SCOPE_AR.contains("مش نتيجة فحص"));
        assert!(SCOPE_AR.contains("مش مقاسة"));
        assert!(SYSTEM_SCOPE_AR.contains("قرص النظام"));
        assert!(SYSTEM_SCOPE_AR.contains("كل مستخدم"));
        assert!(!SYSTEM_SCOPE_AR.contains("C:"));
        let downloads = PersonalDownloads.details_ar();
        assert!(downloads.contains("ملفات مهمة") && downloads.contains("افتراضيًا"));
        let rollback = PreviousWindowsInstallation.details_ar();
        assert!(rollback.contains("الخاصة بالترقية") && rollback.contains("الرجوع")
            && rollback.contains("مش ممكن التراجع"));
        let cloud = CloudOnDemand.details_ar();
        assert!(cloud.contains("نت ومساحة") && cloud.contains("النت الضعيف")
            && cloud.contains("نسخة محلية") && cloud.contains("مستثناة"));
        assert!(TemporaryFiles.details_ar().contains("الاسم Temp مش دليل"));
        assert!(TemporaryFiles.details_ar().contains("حالة استخدام التطبيق"));
        assert!(RecycleBin.details_ar().contains("مدة الاحتفاظ"));
        assert!(RecycleBin.details_ar().contains("ترجعها"));
        for (i, topic) in StorageAdvisoryTopic::ALL.into_iter().enumerate() {
            assert!(!topic.heading_ar().is_empty());
            assert!(!topic.details_ar().is_empty());
            assert!(!StorageAdvisoryTopic::ALL[..i].contains(&topic));
        }
        println!("OS_STORAGE_EDUCATION five_topics=true unknown_settings=true system_scope_not_letter=true personal_retention=true rollback_irreversible=true weak_internet_and_local_retention=true no_issuer=true");
    }
}
