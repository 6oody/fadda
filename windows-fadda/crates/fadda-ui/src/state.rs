//! Cross-platform UI state, backend trait, and asynchronous worker protocol for Fadda.
//!
//! All disk, MFT, USN, registry, move, and undelete work runs on a dedicated worker thread
//! so the Win32 + Direct2D UI thread stays 100% responsive and idles at 0% CPU.

pub use crate::archive_path_reader::{ArchivePathCommand, ArchivePathRow};
use crate::archive_source_review::{unresolved_rows, ArchivePathViewer, ArchiveSourcePathReview};
pub use crate::archive_source_review::{
    ArchiveSourcePathIssue, ArchiveSourcePathObservation, ArchiveSourcePaths,
};
use crate::batch_scan::ScanCancel;
use crate::duplicate_review::{DuplicateRequest, DuplicateReview, DuplicateReviewState};
use crate::fast_overview::{self, OverviewEvent, OverviewJob, OverviewState};
#[cfg(test)]
use crate::inventory_progress::InventoryProgressMessage;
use crate::inventory_progress::{
    InventoryObservation, InventoryProgress, InventoryReturnedNotice, InventoryReturnedOnce,
};
use crate::profile_advisory::{
    AdvisoryCompletion, AdvisoryError, AdvisoryJob, AdvisoryReport, AdvisoryState,
};
use crate::recovery_recorded_text::RecoveryTextBinding;
pub use crate::recovery_recorded_text::{RecoveryTextAction, RecoveryTextCommand};
use crate::UiSummary;
use fadda_core::{
    drives::NativeDriveInfo, AnalyzedItem, DriveInventoryReport, FaddaSettings, SmartFinding,
    TreeChildrenProjection, TreeNodeSummary, VerdictTier,
};
use fadda_mover::{
    AppUsageStatus, ArchiveRestoreError, ArchiveRestorePreLeafStopEvidence,
    ArchiveRestorePreLeafStopPhase, ArchiveRestoreStopEvidence, ArchiveRestoreStopPhase,
    ArchiveRestoreWriteFailure, ArchiveRestoreWritePrefix, BackupArchiveSummary,
    BackupHeaderLabelObservation, BackupListObservation, BackupListReport, BackupOutcome,
    DetectedApp, DiscoveredProductKey, LanTransferSummary, MoveOutcome, OfflineProfileEntry,
    PersonalFolderInfo, RescueOutcome,
};
use fadda_undelete::{
    ByteBackupOutcome, DeletedFileEntry, DiskHealthInfo, DiskHealthStatus, PayloadLocation,
    Recoverability, RecoveryOutcome, ScanSource, UndeleteScanReport, VaultSnapshotSummary,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

/// Structured outcome for user-initiated actions so success, neutral info, and errors
/// are visually distinguished instead of rendering every string in green.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionResult {
    Ok(String),
    Info(String),
    Err(String),
}

impl ActionResult {
    pub fn tone(&self) -> StatusTone {
        match self {
            Self::Ok(_) => StatusTone::Success,
            Self::Info(_) => StatusTone::Info,
            Self::Err(_) => StatusTone::Error,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Ok(s) | Self::Info(s) | Self::Err(s) => s,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Success,
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusBanner {
    pub tone: StatusTone,
    pub text: String,
}

impl StatusBanner {
    pub fn from_action(res: &ActionResult) -> Self {
        Self {
            tone: res.tone(),
            text: res.message().to_string(),
        }
    }
}

/// Details belong to one completed Recovery save, not to the current picker.
#[derive(Debug, Clone)]
pub(crate) struct RecoverySaveDetails {
    status: StatusBanner,
    pub(crate) destination: Option<PathBuf>,
    pub(crate) selected_source_letter: Option<char>,
    pub(crate) single_saved_name: Option<String>,
    pub(crate) first_error: Option<String>,
}

/// The latest Vault or raw-image outcome, independent of Recovery saves/scans.
#[derive(Debug, Clone)]
pub(crate) struct ProtectionNotice {
    pub(crate) status: StatusBanner,
    pub(crate) detail: Option<ProtectionNoticeDetail>,
}

#[derive(Debug, Clone)]
pub(crate) enum ProtectionNoticeDetail {
    ImageOutput(PathBuf),
    ImageError(String),
}

pub(crate) const LAN_RECEIVE_PAUSED_AR: &str = "استقبال الملفات عبر الشبكة مش متاح مؤقتًا.";

/// Backend interface connecting the pure-Rust native GUI to the real Rust engines.
pub trait DesktopGuiBackend: Send {
    fn list_drives(&mut self) -> Vec<NativeDriveInfo>;
    fn storage_root_display(&self) -> String;
    fn has_quarantine_items(&self) -> bool;
    fn on_analyze(&mut self, drive_letter: &str) -> (UiSummary, Vec<AnalyzedItem>);
    /// Optional selected-acquisition phase. Default backends do not invent it.
    fn on_analyze_with_inventory_returned(
        &mut self,
        drive_letter: &str,
        _returned: &mut dyn FnMut(),
    ) -> (UiSummary, Vec<AnalyzedItem>) {
        self.on_analyze(drive_letter)
    }
    fn on_delete_safe(&mut self, selection: &CleanupSelection) -> ActionResult;
    fn on_undo(&mut self) -> ActionResult;
    fn settings(&mut self) -> &mut FaddaSettings;
    fn discover_apps(&mut self, drive_filter: Option<&str>) -> Vec<DetectedApp>;
    fn move_app(
        &mut self,
        source_path: &Path,
        app_name: &str,
        target_drive: &str,
    ) -> Result<MoveOutcome, String>;
    fn restore_app(&mut self, app_id: &str) -> Result<MoveOutcome, String>;
    fn undelete_quick_scan(&mut self, drive_letter: &str) -> Result<UndeleteScanReport, String>;
    fn undelete_deep_scan(&mut self, drive_letter: &str) -> Result<UndeleteScanReport, String>;
    fn undelete_recover(
        &mut self,
        entry: &DeletedFileEntry,
        dest_dir: &Path,
    ) -> Result<RecoveryOutcome, String>;

    // Phase 1+ capabilities with safe defaults so existing mock backends keep compiling.
    fn observe_profile_advisory(
        &self,
        _profile: &Path,
        _cancel: &ScanCancel,
    ) -> Result<AdvisoryReport, AdvisoryError> {
        Err(AdvisoryError::Unsupported)
    }
    fn verify_explicit_duplicates(&self, _paths: &[PathBuf]) -> Result<DuplicateReview, String> {
        Err("التحقق من التكرار غير متاح في هذا المحرك".into())
    }
    fn last_drive_inventory(&self) -> Option<DriveInventoryReport> {
        None
    }
    fn tree_children(&self, _parent_frn: u64, _total_bytes: u64) -> TreeChildrenProjection {
        TreeChildrenProjection::default()
    }
    fn quarantine_selected_paths(&mut self, _paths: &[PathBuf], _drive: &str) -> ActionResult {
        ActionResult::Err("خدمة الحجر الذكي غير متوفرة في هذا المحرك".into())
    }
    fn save_settings(&mut self) {}
    fn uninstall_app(&mut self, _app: &DetectedApp) -> Result<String, String> {
        Err("إزالة التثبيت غير مدعومة في هذا المحرك".into())
    }
    fn repair_app(&mut self, _app: &DetectedApp) -> Result<String, String> {
        Err("إصلاح البرنامج غير مدعوم في هذا المحرك".into())
    }
    fn discover_personal_folders(&mut self) -> Vec<PersonalFolderInfo> {
        Vec::new()
    }
    fn move_personal_folder(
        &mut self,
        _folder: &PersonalFolderInfo,
        _target_drive: &str,
    ) -> Result<MoveOutcome, String> {
        Err("نقل المجلدات الشخصية غير مدعوم في هذا المحرك".into())
    }

    // Phase 2: PCTrans Pro capabilities (Backup/Restore, Data Rescue, Product Keys)
    fn list_backups(&mut self) -> Vec<BackupArchiveSummary> {
        Vec::new()
    }
    /// Existing backends can supply rows only; an empty legacy vector is not
    /// evidence of an empty/readable directory.
    fn list_backups_observed(&mut self) -> BackupListReport {
        BackupListReport::legacy(self.list_backups())
    }
    fn create_personal_backup(&mut self, _target_drive: &str) -> Result<BackupOutcome, String> {
        Err("النسخ الاحتياطي غير مدعوم في هذا المحرك".into())
    }
    fn restore_backup(
        &mut self,
        _archive_path: &Path,
        _target_drive: &str,
    ) -> Result<BackupOutcome, String> {
        Err("استعادة النسخة غير مدعومة في هذا المحرك".into())
    }
    /// Backends that only implement the original String API never claim a typed conflict.
    fn restore_backup_reported(
        &mut self,
        archive_path: &Path,
        target_drive: &str,
    ) -> Result<BackupOutcome, ArchiveRestoreError> {
        self.restore_backup(archive_path, target_drive)
            .map_err(ArchiveRestoreError::Other)
    }
    fn restore_backup_with_write_prefix(
        &mut self,
        archive_path: &Path,
        target_drive: &str,
    ) -> Result<BackupOutcome, ArchiveRestoreWriteFailure> {
        self.restore_backup_reported(archive_path, target_drive)
            .map_err(ArchiveRestoreWriteFailure::from)
    }
    fn scan_offline_drive(&mut self, _drive_letter: &str) -> Vec<OfflineProfileEntry> {
        Vec::new()
    }
    fn rescue_offline_profile(
        &mut self,
        _entry: &OfflineProfileEntry,
        _target_drive: &str,
    ) -> Result<RescueOutcome, String> {
        Err("إنقاذ البيانات غير مدعوم في هذا المحرك".into())
    }
    fn discover_product_keys(&mut self) -> Vec<DiscoveredProductKey> {
        Vec::new()
    }
    fn export_product_keys(
        &mut self,
        _keys: &[DiscoveredProductKey],
        _target_drive: &str,
    ) -> Result<PathBuf, String> {
        Err("تصدير المفاتيح غير مدعوم في هذا المحرك".into())
    }

    // Phase 3: Disk Drill Pro extras (S.M.A.R.T., Byte-to-Byte Backup, Recovery Vault)
    fn query_disk_health(&mut self) -> Vec<DiskHealthInfo> {
        fadda_undelete::query_disks_health()
    }
    fn run_recovery_vault_snapshot(&mut self) -> Result<VaultSnapshotSummary, String> {
        Err("خزنة الحماية غير مدعومة في هذا المحرك".into())
    }
    fn run_byte_backup(
        &mut self,
        _source_drive: &str,
        _target_drive: &str,
    ) -> Result<ByteBackupOutcome, String> {
        Err("النسخ الخام غير مدعوم في هذا المحرك".into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndeleteSubTab {
    Recovery,
    DiskHealth,
    Protection,
}

impl UndeleteSubTab {
    pub const ALL: [UndeleteSubTab; 3] = [Self::Recovery, Self::DiskHealth, Self::Protection];
    pub fn label_ar(self) -> &'static str {
        match self {
            Self::Recovery => "استعادة الملفات (55+ صيغة)",
            Self::DiskHealth => "صحة الأقراص (S.M.A.R.T.)",
            Self::Protection => "خزنة الحماية ونسخ القرص",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndeleteCategoryFilter {
    All,
    Images,
    Documents,
    Video,
    Audio,
    Archives,
}

impl UndeleteCategoryFilter {
    pub const ALL: [UndeleteCategoryFilter; 6] = [
        Self::All,
        Self::Images,
        Self::Documents,
        Self::Video,
        Self::Audio,
        Self::Archives,
    ];
    pub fn label_ar(self) -> &'static str {
        match self {
            Self::All => "الكل",
            Self::Images => "صور",
            Self::Documents => "مستندات",
            Self::Video => "فيديو",
            Self::Audio => "صوت",
            Self::Archives => "أرشيف",
        }
    }
    pub fn matches(self, cat: &str) -> bool {
        // NTFS uses singular categories; FAT/exFAT and the demo use their plural aliases.
        match self {
            Self::All => true,
            Self::Images => cat.eq_ignore_ascii_case("image") || cat.eq_ignore_ascii_case("Images"),
            Self::Documents => {
                cat.eq_ignore_ascii_case("document") || cat.eq_ignore_ascii_case("Documents")
            }
            Self::Video => cat.eq_ignore_ascii_case("Video"),
            Self::Audio => cat.eq_ignore_ascii_case("Audio"),
            Self::Archives => {
                cat.eq_ignore_ascii_case("archive") || cat.eq_ignore_ascii_case("Archives")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferSubTab {
    BackupRestore,
    LanTransfer,
    DataRescue,
    ProductKeys,
}

impl TransferSubTab {
    pub const ALL: [TransferSubTab; 4] = [
        Self::BackupRestore,
        Self::LanTransfer,
        Self::DataRescue,
        Self::ProductKeys,
    ];
    pub fn label_ar(self) -> &'static str {
        match self {
            Self::BackupRestore => "نسخ واستعادة",
            Self::LanTransfer => "استقبال ملفات",
            Self::DataRescue => "نسخ من قرص",
            Self::ProductKeys => "مفاتيح التفعيل",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanerSubTab {
    Safe,
    Smart,
    Duplicates,
    Tree,
}

impl CleanerSubTab {
    pub const ALL: [CleanerSubTab; 4] = [Self::Safe, Self::Smart, Self::Duplicates, Self::Tree];
    pub fn label_ar(self) -> &'static str {
        match self {
            Self::Safe => "مرشحات الحجر",
            Self::Smart => "ملفات للمراجعة",
            Self::Duplicates => "التكرار",
            Self::Tree => "شجرة المساحة",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppSubTab {
    Move,
    UnusedAndManage,
    PersonalFolders,
}

impl AppSubTab {
    pub const ALL: [AppSubTab; 3] = [Self::Move, Self::UnusedAndManage, Self::PersonalFolders];
    pub fn label_ar(self) -> &'static str {
        match self {
            Self::Move => "نقل البرامج",
            Self::UnusedAndManage => "برامج غير مستخدمة وإدارة",
            Self::PersonalFolders => "نقل المجلدات الشخصية",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeGoal {
    Clean,
    InspectDrives,
    RecoverDeleted,
    ArchiveFiles,
    MoveApps,
    BrowseIndexedFiles,
    VerifyDuplicates,
    MoveFolders,
    InspectDiskHealth,
    ProtectFiles,
    CopyFromOfflineDisk,
    ProductKeys,
    Settings,
}

impl HomeGoal {
    #[cfg(any(windows, test))]
    fn is_secondary(self) -> bool {
        !matches!(
            self,
            Self::Clean
                | Self::InspectDrives
                | Self::RecoverDeleted
                | Self::ArchiveFiles
                | Self::MoveApps
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Home,
    Cleaner,
    AppMove,
    Transfer,
    Undelete,
    Settings,
    Overview,
}

impl ActiveTab {
    pub const ALL: [ActiveTab; 7] = [
        ActiveTab::Home,
        ActiveTab::Cleaner,
        ActiveTab::AppMove,
        ActiveTab::Transfer,
        ActiveTab::Undelete,
        ActiveTab::Settings,
        ActiveTab::Overview,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Home => 6,
            Self::Cleaner => 0,
            Self::AppMove => 1,
            Self::Transfer => 2,
            Self::Undelete => 3,
            Self::Settings => 4,
            Self::Overview => 5,
        }
    }

    pub fn label_ar(self) -> &'static str {
        match self {
            Self::Home => "الرئيسية",
            Self::Cleaner => "تنظيف القرص",
            Self::AppMove => "البرامج والمجلدات",
            Self::Transfer => "نسخ الملفات",
            Self::Undelete => "استعادة المحذوف",
            Self::Settings => "الإعدادات",
            Self::Overview => "نظرة على الأقراص",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Cleaner => "cleaner",
            Self::AppMove => "appmove",
            Self::Transfer => "transfer",
            Self::Undelete => "undelete",
            Self::Settings => "settings",
            Self::Overview => "volume-overview",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

pub fn format_bytes_human(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
pub(crate) fn archive_test_drive(letter: &str) -> NativeDriveInfo {
    NativeDriveInfo {
        letter: letter.into(),
        label: "Synthetic".into(),
        filesystem: "NTFS".into(),
        drive_type: "SSD".into(),
        total_bytes: 1024,
        free_bytes: 512,
        used_bytes: 512,
        is_system_drive: letter == "C",
    }
}

#[cfg(test)]
pub(crate) fn appmove_test_outcome(junction_created: bool) -> MoveOutcome {
    MoveOutcome {
        app_id: "synthetic-app".into(),
        app_name: "برنامج تجريبي".into(),
        source_path: r"D:\Synthetic\App".into(),
        destination_path: r"G:\Synthetic\App".into(),
        junction_path: r"D:\Synthetic\App".into(),
        moved_bytes: 19,
        elapsed_ms: 4,
        junction_created,
        steps: vec![],
        message_ar: if junction_created {
            "نقل مجلد تجريبي."
        } else {
            "إرجاع مجلد تجريبي."
        }
        .into(),
    }
}

pub fn default_non_c_drive(drives: &[NativeDriveInfo], exclude: &str) -> String {
    for d in drives {
        if !d.letter.eq_ignore_ascii_case(exclude) && !d.letter.eq_ignore_ascii_case("C") {
            return d.letter.clone();
        }
    }
    for d in drives {
        if !d.letter.eq_ignore_ascii_case(exclude) {
            return d.letter.clone();
        }
    }
    if exclude.eq_ignore_ascii_case("G") {
        "D".into()
    } else {
        "G".into()
    }
}

pub const SAFE_PAGE_SIZE: usize = 40;
pub(crate) const UNDELETE_VISIBLE_CAP: usize = 250;

// Keep the review and selected subset inside the existing rendered row cap.
const SMART_RENDERED_CAP: usize = 150;

pub(crate) enum SmartSelectionProjection<'a> {
    Empty,
    Invalid,
    Current {
        rows: Vec<&'a SmartFinding>,
        logical_bytes: u64,
    },
}

/// A frozen, explicit selection from one completed GUI scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupSelection {
    pub scan_id: u64,
    pub drive: String,
    pub paths: Vec<PathBuf>,
    pub estimated_bytes: u64,
}

pub enum WorkerCmd {
    Init,
    RunFastOverview(OverviewJob),
    RunProfileAdvisory(AdvisoryJob),
    RefreshDrives,
    Analyze {
        drive: String,
        scan_id: u64,
    },
    DeleteSafe(CleanupSelection),
    VerifyDuplicates(DuplicateRequest),
    QuarantinePaths {
        paths: Vec<PathBuf>,
        drive: String,
    },
    TreeChildren {
        parent_frn: u64,
        total_bytes: u64,
        request_id: u64,
    },
    Undo,
    DiscoverApps,
    MoveApp {
        source_path: PathBuf,
        app_name: String,
        target_drive: String,
    },
    RestoreApp(String),
    UninstallApp(DetectedApp),
    RepairApp(DetectedApp),
    DiscoverPersonalFolders,
    MovePersonalFolder {
        folder: PersonalFolderInfo,
        target_drive: String,
    },
    UndeleteQuick(String),
    UndeleteDeep(String),
    UndeleteRecover {
        entries: Vec<DeletedFileEntry>,
        dest_dir: PathBuf,
    },
    UpdateSettings {
        refpack_enabled: bool,
        live_query_opt_in: bool,
        dark_mode: bool,
        quarantine_days: u32,
    },
    // Phase 2: Transfer suite commands
    LoadTransferHub,
    ReviewArchiveSourcePaths {
        request_id: u64,
    },
    CreatePersonalBackup(String),
    RestoreBackup {
        archive_path: PathBuf,
        target_drive: String,
    },
    StartLanReceive {
        pin: String,
        target_drive: String,
    },
    ScanOfflineDrive(String),
    RescueOfflineEntry {
        entry: OfflineProfileEntry,
        target_drive: String,
    },
    RefreshProductKeys,
    ExportProductKeys {
        keys: Vec<DiscoveredProductKey>,
        target_drive: String,
    },
    // Phase 3: Disk Drill Pro extras
    RefreshDiskHealth,
    RunVaultSnapshot,
    RunByteBackup {
        source_drive: String,
        target_drive: String,
    },
}

pub enum WorkerEvent {
    FastOverview(OverviewEvent),
    ProfileAdvisory(AdvisoryCompletion),
    Initialized {
        drives: Vec<NativeDriveInfo>,
        has_quarantine: bool,
        settings: FaddaSettings,
    },
    Drives(Vec<NativeDriveInfo>),
    Analyzed {
        drive: String,
        scan_id: u64,
        summary: UiSummary,
        items: Vec<AnalyzedItem>,
        inventory: Option<DriveInventoryReport>,
        has_quarantine: bool,
    },
    TreeChildrenLoaded {
        request_id: u64,
        projection: TreeChildrenProjection,
    },
    DuplicatesVerified {
        id: u64,
        result: Result<DuplicateReview, String>,
    },
    DeletedSafe {
        result: ActionResult,
        drives: Vec<NativeDriveInfo>,
        has_quarantine: bool,
    },
    QuarantinedSmart {
        result: ActionResult,
        drives: Vec<NativeDriveInfo>,
        has_quarantine: bool,
    },
    Undone {
        result: ActionResult,
        drives: Vec<NativeDriveInfo>,
        has_quarantine: bool,
    },
    AppsDiscovered {
        movable_apps: Vec<DetectedApp>,
        all_apps: Vec<DetectedApp>,
        personal_folders: Vec<PersonalFolderInfo>,
    },
    AppMoved {
        result: Result<MoveOutcome, String>,
        movable_apps: Vec<DetectedApp>,
        all_apps: Vec<DetectedApp>,
        drives: Vec<NativeDriveInfo>,
    },
    AppRestored {
        result: Result<MoveOutcome, String>,
        movable_apps: Vec<DetectedApp>,
        all_apps: Vec<DetectedApp>,
        drives: Vec<NativeDriveInfo>,
    },
    AppManaged(Result<String, String>),
    PersonalFolderMoved {
        result: Result<MoveOutcome, String>,
        personal_folders: Vec<PersonalFolderInfo>,
        drives: Vec<NativeDriveInfo>,
    },
    UndeleteScanned(Result<UndeleteScanReport, String>),
    UndeleteRecovered {
        ok_cnt: usize,
        uncertain_cnt: usize,
        fail_cnt: usize,
        first_error: Option<String>,
        single_saved_name: Option<String>,
    },
    TransferHubLoaded {
        backups: Vec<BackupArchiveSummary>,
        keys: Vec<DiscoveredProductKey>,
    },
    ArchiveSourcePathsReviewed {
        request_id: u64,
        rows: ArchiveSourcePaths,
    },
    BackupDone {
        result: Result<BackupOutcome, String>,
        backups: Vec<BackupArchiveSummary>,
    },
    BackupRestored {
        outcome: BackupOutcome,
        backups: Vec<BackupArchiveSummary>,
    },
    BackupRestoreFailed {
        error: ArchiveRestoreError,
        backups: Vec<BackupArchiveSummary>,
    },
    LanReceiveDone(Result<LanTransferSummary, String>),
    OfflineDriveScanned(Vec<OfflineProfileEntry>),
    RescueDone(Result<RescueOutcome, String>),
    ProductKeysLoaded(Vec<DiscoveredProductKey>),
    ProductKeysExported(Result<PathBuf, String>),
    DiskHealthLoaded(Vec<DiskHealthInfo>),
    VaultSnapshotDone(Result<VaultSnapshotSummary, String>),
    ByteBackupDone(Result<ByteBackupOutcome, String>),
}

fn summarize_undelete_saves(
    outcomes: impl IntoIterator<Item = Result<RecoveryOutcome, String>>,
) -> WorkerEvent {
    let mut ok_cnt = 0;
    let mut uncertain_cnt = 0;
    let mut fail_cnt = 0;
    let mut first_error = None;
    let mut single_saved_name = None;
    for outcome in outcomes {
        match outcome {
            Ok(saved) => {
                ok_cnt += 1;
                // Keep at most one basename, only from the writer's reported outcome.
                single_saved_name = if ok_cnt == 1 {
                    saved
                        .output_path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .map(str::to_owned)
                } else {
                    None
                };
                if saved.recoverability != Recoverability::Recoverable {
                    uncertain_cnt += 1;
                }
            }
            Err(error) => {
                fail_cnt += 1;
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
    }
    WorkerEvent::UndeleteRecovered {
        ok_cnt,
        uncertain_cnt,
        fail_cnt,
        first_error,
        single_saved_name,
    }
}

pub fn spawn_worker<F>(
    backend: Box<dyn DesktopGuiBackend>,
    notify_ui: F,
) -> (Sender<WorkerCmd>, Receiver<WorkerEvent>)
where
    F: Fn() + Send + 'static,
{
    spawn_worker_with(
        backend,
        notify_ui,
        false,
        |event, _, _, _, _, _| event,
        None,
        None,
    )
}

// Counted restore details stay coupled to their exact event without changing
// the public WorkerEvent enum or the public spawn_worker's receiver type.
#[cfg(windows)]
pub(crate) enum DesktopWorkerMessage {
    Event {
        event: Box<WorkerEvent>,
        archive_written_prefix: Option<ArchiveRestoreWritePrefix>,
        archive_stop_evidence: Option<ArchiveRestoreStopEvidence>,
        analyze_ready_at: Option<std::time::Instant>,
    },
    // Coupled list evidence, not a detached state update. Keep the original
    // internal Event shape for old fixtures that have no observation.
    ArchiveListEvent {
        event: Box<WorkerEvent>,
        archive_written_prefix: Option<ArchiveRestoreWritePrefix>,
        archive_stop_evidence: Option<ArchiveRestoreStopEvidence>,
        observation: BackupListObservation,
    },
    // Only a native typed pre-leaf reply uses this extra coupled envelope;
    // existing Event and ArchiveListEvent constructors remain unchanged.
    ArchivePreLeafListEvent {
        event: Box<WorkerEvent>,
        archive_written_prefix: Option<ArchiveRestoreWritePrefix>,
        archive_stop_evidence: Option<ArchiveRestoreStopEvidence>,
        evidence: ArchiveRestorePreLeafStopEvidence,
        observation: BackupListObservation,
    },
    // Aggregate label display information from the same list reply only.
    ArchiveLabelListEvent {
        event: Box<WorkerEvent>,
        archive_written_prefix: Option<ArchiveRestoreWritePrefix>,
        archive_stop_evidence: Option<ArchiveRestoreStopEvidence>,
        archive_preleaf_stop_evidence: Option<ArchiveRestorePreLeafStopEvidence>,
        observation: BackupListObservation,
        label_observation: BackupHeaderLabelObservation,
    },
    InventoryReturned(InventoryReturnedNotice),
}

#[cfg(windows)]
pub(crate) fn spawn_desktop_worker<F>(
    backend: Box<dyn DesktopGuiBackend>,
    capture_review_timing: bool,
    notify_ui: F,
) -> (Sender<WorkerCmd>, Receiver<DesktopWorkerMessage>)
where
    F: Fn() + Send + 'static,
{
    spawn_worker_with(
        backend,
        notify_ui,
        true,
        move |event,
              archive_written_prefix,
              archive_stop_evidence,
              archive_preleaf_stop_evidence,
              archive_list_observation,
              archive_label_observation| {
            if let Some(observation) = archive_list_observation {
                if let Some(label_observation) = archive_label_observation {
                    return DesktopWorkerMessage::ArchiveLabelListEvent {
                        event: Box::new(event),
                        archive_written_prefix,
                        archive_stop_evidence,
                        archive_preleaf_stop_evidence,
                        observation,
                        label_observation,
                    };
                }
                if let Some(evidence) = archive_preleaf_stop_evidence {
                    return DesktopWorkerMessage::ArchivePreLeafListEvent {
                        event: Box::new(event),
                        archive_written_prefix,
                        archive_stop_evidence,
                        evidence,
                        observation,
                    };
                }
                return DesktopWorkerMessage::ArchiveListEvent {
                    event: Box::new(event),
                    archive_written_prefix,
                    archive_stop_evidence,
                    observation,
                };
            }
            let analyze_ready_at = (capture_review_timing
                && matches!(&event, WorkerEvent::Analyzed { .. }))
            .then(std::time::Instant::now);
            DesktopWorkerMessage::Event {
                event: Box::new(event),
                archive_written_prefix,
                archive_stop_evidence,
                analyze_ready_at,
            }
        },
        Some(DesktopWorkerMessage::InventoryReturned),
        Some(crate::archive_source_review::observe_native_archive_source_paths),
    )
}

fn spawn_worker_with<F, T, Pack>(
    mut backend: Box<dyn DesktopGuiBackend>,
    notify_ui: F,
    include_write_prefix: bool,
    pack: Pack,
    pack_phase: Option<fn(InventoryReturnedNotice) -> T>,
    archive_source_probe: Option<fn() -> ArchiveSourcePaths>,
) -> (Sender<WorkerCmd>, Receiver<T>)
where
    F: Fn() + Send + 'static,
    T: Send + 'static,
    Pack: Fn(
            WorkerEvent,
            Option<ArchiveRestoreWritePrefix>,
            Option<ArchiveRestoreStopEvidence>,
            Option<ArchiveRestorePreLeafStopEvidence>,
            Option<BackupListObservation>,
            Option<BackupHeaderLabelObservation>,
        ) -> T
        + Send
        + 'static,
{
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
    let (evt_tx, evt_rx) = mpsc::channel::<T>();

    std::thread::spawn(move || {
        let mut last_scan: Option<(u64, String)> = None;
        while let Ok(cmd) = cmd_rx.recv() {
            let mut archive_written_prefix = None;
            let mut archive_stop_evidence = None;
            let mut archive_preleaf_stop_evidence = None;
            let mut archive_list_observation = None;
            let mut archive_label_observation = None;
            let evt = match cmd {
                WorkerCmd::Init => {
                    let drives = backend.list_drives();
                    let has_quarantine = backend.has_quarantine_items();
                    let settings = backend.settings().clone();
                    Some(WorkerEvent::Initialized {
                        drives,
                        has_quarantine,
                        settings,
                    })
                }
                WorkerCmd::RefreshDrives => Some(WorkerEvent::Drives(backend.list_drives())),
                WorkerCmd::RunFastOverview(job) => {
                    fast_overview::run(job, |event| {
                        if evt_tx
                            .send(pack(
                                WorkerEvent::FastOverview(event),
                                None,
                                None,
                                None,
                                None,
                                None,
                            ))
                            .is_ok()
                        {
                            notify_ui();
                        }
                    });
                    None
                }
                WorkerCmd::RunProfileAdvisory(job) => {
                    let result = if job.cancel.is_requested() {
                        Err(AdvisoryError::Cancelled)
                    } else {
                        backend.observe_profile_advisory(&job.profile, &job.cancel)
                    };
                    Some(WorkerEvent::ProfileAdvisory(AdvisoryCompletion {
                        epoch: job.epoch,
                        result,
                    }))
                }
                WorkerCmd::Analyze { drive, scan_id } => {
                    let (summary, mut items) = if let Some(pack_phase) = pack_phase {
                        let mut phase = InventoryReturnedOnce::new(scan_id, &drive);
                        backend.on_analyze_with_inventory_returned(&drive, &mut || {
                            if let Some(notice) = phase.take() {
                                if evt_tx.send(pack_phase(notice)).is_ok() {
                                    notify_ui();
                                }
                            }
                        })
                    } else {
                        backend.on_analyze(&drive)
                    };
                    let inventory = backend.last_drive_inventory();
                    items.retain(|i| matches!(i.tier, VerdictTier::Safe));
                    items.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                    let has_quarantine = backend.has_quarantine_items();
                    last_scan = Some((scan_id, drive.clone()));
                    Some(WorkerEvent::Analyzed {
                        drive,
                        scan_id,
                        summary,
                        items,
                        inventory,
                        has_quarantine,
                    })
                }
                WorkerCmd::VerifyDuplicates(request) => Some(WorkerEvent::DuplicatesVerified {
                    id: request.id,
                    result: backend.verify_explicit_duplicates(&request.paths),
                }),
                WorkerCmd::TreeChildren {
                    parent_frn,
                    total_bytes,
                    request_id,
                } => Some(WorkerEvent::TreeChildrenLoaded {
                    request_id,
                    projection: backend.tree_children(parent_frn, total_bytes),
                }),
                WorkerCmd::DeleteSafe(selection) => {
                    let matches_scan = last_scan.as_ref().is_some_and(|(id, drive)| {
                        *id == selection.scan_id && drive.eq_ignore_ascii_case(&selection.drive)
                    });
                    let result = if matches_scan && !selection.paths.is_empty() {
                        last_scan = None;
                        backend.on_delete_safe(&selection)
                    } else {
                        ActionResult::Err("انتهت صلاحية الاختيار — حلّل القرص مرة أخرى".into())
                    };
                    let drives = backend.list_drives();
                    let has_quarantine = backend.has_quarantine_items();
                    Some(WorkerEvent::DeletedSafe {
                        result,
                        drives,
                        has_quarantine,
                    })
                }
                WorkerCmd::QuarantinePaths { paths, drive } => {
                    last_scan = None;
                    let result = backend.quarantine_selected_paths(&paths, &drive);
                    let drives = backend.list_drives();
                    let has_quarantine = backend.has_quarantine_items();
                    Some(WorkerEvent::QuarantinedSmart {
                        result,
                        drives,
                        has_quarantine,
                    })
                }
                WorkerCmd::Undo => {
                    last_scan = None;
                    let result = backend.on_undo();
                    let drives = backend.list_drives();
                    let has_quarantine = backend.has_quarantine_items();
                    Some(WorkerEvent::Undone {
                        result,
                        drives,
                        has_quarantine,
                    })
                }
                WorkerCmd::DiscoverApps => {
                    let mut all_apps = backend.discover_apps(None);
                    all_apps.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                    let movable_apps: Vec<DetectedApp> = all_apps
                        .iter()
                        .filter(|a| a.is_movable || a.is_moved)
                        .cloned()
                        .collect();
                    let personal_folders = backend.discover_personal_folders();
                    Some(WorkerEvent::AppsDiscovered {
                        movable_apps,
                        all_apps,
                        personal_folders,
                    })
                }
                WorkerCmd::MoveApp {
                    source_path,
                    app_name,
                    target_drive,
                } => {
                    let result = backend.move_app(&source_path, &app_name, &target_drive);
                    let mut all_apps = backend.discover_apps(None);
                    all_apps.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                    let movable_apps = all_apps
                        .iter()
                        .filter(|a| a.is_movable || a.is_moved)
                        .cloned()
                        .collect();
                    let drives = backend.list_drives();
                    Some(WorkerEvent::AppMoved {
                        result,
                        movable_apps,
                        all_apps,
                        drives,
                    })
                }
                WorkerCmd::RestoreApp(id) => {
                    let result = backend.restore_app(&id);
                    let mut all_apps = backend.discover_apps(None);
                    all_apps.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                    let movable_apps = all_apps
                        .iter()
                        .filter(|a| a.is_movable || a.is_moved)
                        .cloned()
                        .collect();
                    let drives = backend.list_drives();
                    Some(WorkerEvent::AppRestored {
                        result,
                        movable_apps,
                        all_apps,
                        drives,
                    })
                }
                WorkerCmd::UninstallApp(app) => {
                    Some(WorkerEvent::AppManaged(backend.uninstall_app(&app)))
                }
                WorkerCmd::RepairApp(app) => {
                    Some(WorkerEvent::AppManaged(backend.repair_app(&app)))
                }
                WorkerCmd::DiscoverPersonalFolders => {
                    let mut all_apps = backend.discover_apps(None);
                    all_apps.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                    let movable_apps = all_apps
                        .iter()
                        .filter(|a| a.is_movable || a.is_moved)
                        .cloned()
                        .collect();
                    let personal_folders = backend.discover_personal_folders();
                    Some(WorkerEvent::AppsDiscovered {
                        movable_apps,
                        all_apps,
                        personal_folders,
                    })
                }
                WorkerCmd::MovePersonalFolder {
                    folder,
                    target_drive,
                } => {
                    let result = backend.move_personal_folder(&folder, &target_drive);
                    let personal_folders = backend.discover_personal_folders();
                    let drives = backend.list_drives();
                    Some(WorkerEvent::PersonalFolderMoved {
                        result,
                        personal_folders,
                        drives,
                    })
                }
                WorkerCmd::UndeleteQuick(drive) => {
                    let res = backend.undelete_quick_scan(&drive).map(|mut r| {
                        r.files
                            .retain(|f| f.recoverability != Recoverability::Unrecoverable);
                        r
                    });
                    Some(WorkerEvent::UndeleteScanned(res))
                }
                WorkerCmd::UndeleteDeep(drive) => {
                    let res = backend.undelete_deep_scan(&drive).map(|mut r| {
                        r.files
                            .retain(|f| f.recoverability != Recoverability::Unrecoverable);
                        r
                    });
                    Some(WorkerEvent::UndeleteScanned(res))
                }
                WorkerCmd::UndeleteRecover { entries, dest_dir } => Some(summarize_undelete_saves(
                    entries
                        .iter()
                        .map(|entry| backend.undelete_recover(entry, &dest_dir)),
                )),
                WorkerCmd::UpdateSettings {
                    refpack_enabled,
                    live_query_opt_in,
                    dark_mode,
                    quarantine_days,
                } => {
                    let s = backend.settings();
                    s.refpack_enabled = refpack_enabled;
                    s.live_query_opt_in = live_query_opt_in;
                    s.dark_mode = dark_mode;
                    s.quarantine_days = quarantine_days;
                    backend.save_settings();
                    None
                }
                WorkerCmd::LoadTransferHub => {
                    let (backups, observation, labels) = backend
                        .list_backups_observed()
                        .into_parts_with_label_observation();
                    archive_list_observation = Some(observation);
                    archive_label_observation = labels;
                    let keys = backend.discover_product_keys();
                    Some(WorkerEvent::TransferHubLoaded { backups, keys })
                }
                WorkerCmd::ReviewArchiveSourcePaths { request_id } => {
                    let rows = match archive_source_probe {
                        Some(probe) => probe(),
                        None => unresolved_rows(ArchiveSourcePathIssue::ProviderUnavailable),
                    };
                    Some(WorkerEvent::ArchiveSourcePathsReviewed { request_id, rows })
                }
                WorkerCmd::CreatePersonalBackup(target_drive) => {
                    let result = backend.create_personal_backup(&target_drive);
                    let (backups, observation, labels) = backend
                        .list_backups_observed()
                        .into_parts_with_label_observation();
                    archive_list_observation = Some(observation);
                    archive_label_observation = labels;
                    Some(WorkerEvent::BackupDone { result, backups })
                }
                WorkerCmd::RestoreBackup {
                    archive_path,
                    target_drive,
                } => {
                    let result = if include_write_prefix {
                        backend.restore_backup_with_write_prefix(&archive_path, &target_drive)
                    } else {
                        backend
                            .restore_backup_reported(&archive_path, &target_drive)
                            .map_err(ArchiveRestoreWriteFailure::from)
                    };
                    let (backups, observation, labels) = backend
                        .list_backups_observed()
                        .into_parts_with_label_observation();
                    archive_list_observation = Some(observation);
                    archive_label_observation = labels;
                    Some(match result {
                        Ok(outcome) => WorkerEvent::BackupRestored { outcome, backups },
                        Err(failure) => {
                            let (error, prefix, stop_evidence, preleaf) =
                                failure.into_native_parts_with_preleaf();
                            archive_written_prefix = prefix;
                            archive_stop_evidence = stop_evidence;
                            archive_preleaf_stop_evidence = preleaf;
                            WorkerEvent::BackupRestoreFailed { error, backups }
                        }
                    })
                }
                // Keep older queued actions fail-closed until the destination and
                // a truthful completion receipt are both verified.
                WorkerCmd::StartLanReceive { .. } => Some(WorkerEvent::LanReceiveDone(Err(
                    LAN_RECEIVE_PAUSED_AR.into(),
                ))),
                WorkerCmd::ScanOfflineDrive(drv) => Some(WorkerEvent::OfflineDriveScanned(
                    backend.scan_offline_drive(&drv),
                )),
                WorkerCmd::RescueOfflineEntry {
                    entry,
                    target_drive,
                } => Some(WorkerEvent::RescueDone(
                    backend.rescue_offline_profile(&entry, &target_drive),
                )),
                WorkerCmd::RefreshProductKeys => Some(WorkerEvent::ProductKeysLoaded(
                    backend.discover_product_keys(),
                )),
                WorkerCmd::ExportProductKeys { keys, target_drive } => {
                    Some(WorkerEvent::ProductKeysExported(
                        backend.export_product_keys(&keys, &target_drive),
                    ))
                }
                WorkerCmd::RefreshDiskHealth => {
                    Some(WorkerEvent::DiskHealthLoaded(backend.query_disk_health()))
                }
                WorkerCmd::RunVaultSnapshot => Some(WorkerEvent::VaultSnapshotDone(
                    backend.run_recovery_vault_snapshot(),
                )),
                WorkerCmd::RunByteBackup {
                    source_drive,
                    target_drive,
                } => Some(WorkerEvent::ByteBackupDone(
                    backend.run_byte_backup(&source_drive, &target_drive),
                )),
            };
            if let Some(ev) = evt {
                let _ = evt_tx.send(pack(
                    ev,
                    archive_written_prefix,
                    archive_stop_evidence,
                    archive_preleaf_stop_evidence,
                    archive_list_observation,
                    archive_label_observation,
                ));
                notify_ui();
            }
        }
    });

    (cmd_tx, evt_rx)
}

/// Presentation context for the one pending Undelete command.
#[cfg_attr(not(windows), allow(dead_code))] // Production dispatch is Windows-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UndeleteActivity {
    Scan {
        source_drive: String,
    },
    Save {
        destination: PathBuf,
        // Selected at accepted request, not a verified physical source.
        selected_source_letter: Option<char>,
    },
    DiskHealth,
    VaultSnapshot,
    ByteBackup {
        source_drive: String,
    },
}

#[cfg(any(windows, test))]
impl UndeleteActivity {
    pub(crate) fn save_request(destination: PathBuf, selected_source: &str) -> Self {
        let selected_source_letter = match selected_source.as_bytes() {
            [letter] if letter.is_ascii_alphabetic() => {
                Some(char::from(letter.to_ascii_uppercase()))
            }
            _ => None,
        };
        Self::Save {
            destination,
            selected_source_letter,
        }
    }
}

/// The last Data Rescue outcome. Only a successful copy has a saved path.
#[derive(Debug, Clone)]
struct DataRescueNotice {
    status: StatusBanner,
    copied_to: Option<PathBuf>,
    error_detail: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct ArchiveRestoreReceipt {
    pub(crate) files_saved: u64,
    pub(crate) destination: PathBuf,
}

#[derive(Clone, Debug)]
enum ArchiveOutcome {
    Banner(StatusBanner),
    Created {
        status: StatusBanner,
        archive_path: PathBuf,
    },
    Restored(ArchiveRestoreReceipt),
    RestoreStopped {
        status: StatusBanner,
        written_prefix: Option<ArchiveRestoreWritePrefix>,
        // Retain the exact backend diagnostic without putting the path in the banner.
        _detail_ar: String,
    },
}

fn counted_archive_other_stop(
    phase: ArchiveRestoreStopPhase,
    prefix: ArchiveRestoreWritePrefix,
    detail_ar: String,
) -> ArchiveOutcome {
    let stop_text = match phase {
        ArchiveRestoreStopPhase::ChecksumMismatchBeforeLeaf => {
            "بصمة الملف التالي ما اتطابقتش؛ ما حاولناش نكتبه."
        }
        ArchiveRestoreStopPhase::WriteFailedAfterLeafOpened => {
            "كتابة الملف الحالي فشلت؛ قد يكون جزء منه اتكتب ومش داخل العدّ."
        }
    };
    ArchiveOutcome::RestoreStopped {
        status: StatusBanner {
            tone: StatusTone::Warning,
            text: stop_text.into(),
        },
        written_prefix: Some(prefix),
        _detail_ar: detail_ar,
    }
}

fn counted_archive_preleaf_stop(
    phase: ArchiveRestorePreLeafStopPhase,
    prefix: ArchiveRestoreWritePrefix,
    detail_ar: String,
) -> ArchiveOutcome {
    let stop_text = match phase {
        ArchiveRestorePreLeafStopPhase::MemberInputRejectedBeforeLeaf => {
            "تجهيز الملف التالي من النسخة ما اكتملش.\nما حاولناش نكتب بياناته."
        }
        ArchiveRestorePreLeafStopPhase::ParentPreparationFailed => {
            "تجهيز مجلدات الملف التالي وقف.\nقد تكون مجلدات اتعملت.\nما حاولناش نكتب بيانات الملف."
        }
        ArchiveRestorePreLeafStopPhase::LeafOpenFailed => {
            "فتح ملف الاستخراج الجديد ما نجحش.\nما بدأناش كتابة بياناته.\nوجود الملف مش متحقق."
        }
    };
    ArchiveOutcome::RestoreStopped {
        status: StatusBanner {
            tone: StatusTone::Warning,
            text: stop_text.into(),
        },
        written_prefix: Some(prefix),
        _detail_ar: detail_ar,
    }
}

/// One bounded copy of a displayed list row. The token and value comparison
/// protect presentation freshness only; they never identify a file on disk.
#[derive(Clone, Debug)]
struct ListedArchiveDetail {
    generation: u64,
    ordinal: usize,
    snapshot: BackupArchiveSummary,
}

/// Presentation-only state of a hub-list request; never grants write authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
enum ArchiveListRequest {
    Idle,
    Pending,
    EnqueueRejected,
    ReplyLost,
}

/// Explanation of a missing displayed Archive candidate, not a disk probe
/// or a verified writable/ordinary-volume destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArchiveDestinationIssue {
    InventoryNotReady,
    InventoryStale,
    NoListedLetter,
    SharedChoiceInvalid,
}

impl ArchiveDestinationIssue {
    pub(crate) fn caption_and_hint(self) -> (&'static str, &'static str) {
        match self {
            Self::InventoryNotReady => ("بيانات الأقراص مش جاهزة", "استنى أو حدّث الأقراص"),
            Self::InventoryStale => ("تحديث الأقراص ما اكتملش", "حدّث الأقراص"),
            Self::NoListedLetter => ("مفيش حرف قرص للاعتماد", "حدّث الأقراص"),
            Self::SharedChoiceInvalid => ("الاختيار الحالي مش صالح", "غيّره في البرامج والمجلدات"),
        }
    }

    fn list_guidance(self, can_refresh: bool) -> &'static str {
        match self {
            Self::InventoryNotReady => "بيانات الأقراص مش جاهزة. استنى القراءة أو حدّث الأقراص.",
            Self::InventoryStale => "تحديث الأقراص ما اكتملش. حدّث الأقراص.",
            Self::NoListedLetter if can_refresh => {
                "مفيش حرف قرص ظاهر للاعتماد من القائمة. حدّث الأقراص."
            }
            Self::NoListedLetter => "مفيش حرف قرص ظاهر للاعتماد من القائمة.",
            Self::SharedChoiceInvalid => {
                "اختيارك الحالي مش صالح. في حرف تاني ظاهر؛ غيّره في البرامج والمجلدات."
            }
        }
    }
}

/// A completed same-computer app relocation is not a launch/license check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocalAppMoveReceipt {
    Moved,
    Restored,
}

/// Complete UI state rendered by the Direct2D layout engine.
#[derive(Debug, Clone)]
pub struct AppState {
    pub tab: ActiveTab,
    pub home_more: bool,
    pub theme: ThemeMode,
    pub is_elevated: bool,
    pub storage_root_display: String,
    pub refpack_enabled: bool,
    pub live_query_opt_in: bool,
    pub quarantine_days: u32,

    pub drives: Vec<NativeDriveInfo>,
    pub drives_loaded: bool,
    pub drives_busy: bool,
    pub fast_overview: OverviewState,
    pub profile_advisory: AdvisoryState,

    // Cleaner (+ WizTree inventory & smart useless findings)
    pub cleaner_drive: String,
    pub cleaner_subtab: CleanerSubTab,
    pub cleaner_busy: bool,
    pub summary: Option<UiSummary>,
    pub analyzed_items: Vec<AnalyzedItem>,
    pub inventory: Option<DriveInventoryReport>,
    pub tree_stack: Vec<(u64, String)>,
    pub tree_nodes: Vec<TreeNodeSummary>,
    pub(crate) tree_tracked_count: Option<usize>,
    pub(crate) tree_loading: bool,
    tree_request_id: u64,
    pub selected_smart_ids: HashSet<String>,
    pub expanded_item_idx: Option<usize>,
    pub clean_scan_id: u64,
    cleaner_analyze_pending: Option<(u64, String)>,
    inventory_progress: InventoryProgress,
    pub completed_clean_scan: Option<u64>,
    pub selected_safe_paths: HashSet<PathBuf>,
    pub pending_clean: Option<CleanupSelection>,
    pub safe_page: usize,
    pub can_undo: bool,
    pub cleaner_status: Option<StatusBanner>,
    pub duplicate_review: DuplicateReviewState,

    // AppMove + Unused Advisor + Personal Folders
    pub app_subtab: AppSubTab,
    pub apps: Vec<DetectedApp>,
    pub all_apps: Vec<DetectedApp>,
    pub personal_folders: Vec<PersonalFolderInfo>,
    pub apps_loaded: bool,
    pub apps_busy: bool,
    pub appmove_target_drive: String,
    pub pending_move_idx: Option<usize>,
    pub appmove_status: Option<StatusBanner>,
    local_appmove_receipt: Option<LocalAppMoveReceipt>,

    // Transfer & Backup Suite (PCTrans Pro replacement)
    pub transfer_subtab: TransferSubTab,
    pub transfer_loaded: bool,
    pub transfer_busy: bool,
    archive_confirmed_target: Option<String>,
    archive_source_path_review: ArchiveSourcePathReview,
    archive_refresh_in_flight: bool,
    archive_refresh_notice: Option<StatusBanner>,
    // A list-bearing reply was received. An empty vector does not prove folder readability.
    archive_list_received: bool,
    archive_list_observation: BackupListObservation,
    archive_label_observation: Option<(usize, usize)>,
    archive_list_request: ArchiveListRequest,
    archive_list_detail_epoch: Option<u64>,
    archive_list_detail: Option<ListedArchiveDetail>,
    transfer_archive_outcome: Option<ArchiveOutcome>,
    transfer_archive_logical_bytes: Option<u64>,
    transfer_lan_status: Option<StatusBanner>,
    data_rescue_notice: Option<DataRescueNotice>,
    transfer_status: Option<StatusBanner>, // Product Keys
    pub backups: Vec<BackupArchiveSummary>,
    pub rescue_source_drive: String,
    pub offline_profiles: Vec<OfflineProfileEntry>,
    pub product_keys: Vec<DiscoveredProductKey>,
    pub revealed_key_ids: HashSet<String>,

    // Undelete (Disk Drill Pro replacement)
    pub undelete_subtab: UndeleteSubTab,
    pub undelete_filter: UndeleteCategoryFilter,
    pub undelete_preview_id: Option<String>,
    pub(crate) undelete_preview_return: Option<(String, f32)>,
    recovery_text_revision: u64,
    recovery_text_binding: Option<RecoveryTextBinding>,
    pub disk_health: Vec<DiskHealthInfo>,
    pub disk_health_loaded: bool,
    pub(crate) disk_health_status: Option<StatusBanner>,
    pub undelete_source_drive: String,
    pub undelete_dest_dir: String,
    pub(crate) undelete_picker_notice: Option<&'static str>,
    pub(crate) undelete_activity: Option<UndeleteActivity>,
    pub undelete_report: Option<UndeleteScanReport>,
    pub selected_undelete_ids: HashSet<String>,
    pub undelete_status: Option<StatusBanner>,
    recovery_save_details: Option<RecoverySaveDetails>,
    pub(crate) protection_notice: Option<ProtectionNotice>,

    // Global banner / scroll / spinner animation phase
    pub global_banner: Option<StatusBanner>,
    pub scroll_offsets: [f32; ActiveTab::ALL.len()],
    pub anim_tick: u32,
}

/// Retain only needed backing for the already accepted, filtered tree rows.
/// Move existing rows after a fallible reservation; leave them unchanged on refusal.
fn compact_accepted_tree_rows(rows: &mut Vec<TreeNodeSummary>) {
    const MIN_UNUSED_BYTES: usize = 1_048_576;
    let unused_bytes = rows
        .capacity()
        .saturating_sub(rows.len())
        .saturating_mul(std::mem::size_of::<TreeNodeSummary>());
    if unused_bytes < MIN_UNUSED_BYTES {
        return;
    }
    let mut packed = Vec::new();
    if packed.try_reserve_exact(rows.len()).is_err() {
        return;
    }
    packed.append(rows);
    *rows = packed;
}

/// Release only substantial backing of already-retired, empty analyzed rows.
/// Live rows and all existing retirement decisions remain untouched.
fn release_retired_analyzed_backing(rows: &mut Vec<AnalyzedItem>) {
    const MIN_UNUSED_BYTES: usize = 1_048_576;
    if rows.is_empty()
        && rows
            .capacity()
            .saturating_mul(std::mem::size_of::<AnalyzedItem>())
            >= MIN_UNUSED_BYTES
    {
        drop(std::mem::take(rows));
    }
}

impl AppState {
    pub fn new(
        storage_root_display: String,
        refpack_enabled: bool,
        live_query_opt_in: bool,
        is_elevated: bool,
    ) -> Self {
        Self {
            tab: ActiveTab::Home,
            home_more: false,
            theme: ThemeMode::Light,
            is_elevated,
            storage_root_display,
            refpack_enabled,
            live_query_opt_in,
            quarantine_days: 30,
            drives: Vec::new(),
            drives_loaded: false,
            drives_busy: true,
            fast_overview: OverviewState::default(),
            profile_advisory: AdvisoryState::default(),
            cleaner_drive: "C".into(),
            cleaner_subtab: CleanerSubTab::Safe,
            cleaner_busy: false,
            summary: None,
            analyzed_items: Vec::new(),
            inventory: None,
            tree_stack: Vec::new(),
            tree_nodes: Vec::new(),
            tree_tracked_count: None,
            tree_loading: false,
            tree_request_id: 0,
            selected_smart_ids: HashSet::new(),
            expanded_item_idx: None,
            clean_scan_id: 0,
            cleaner_analyze_pending: None,
            inventory_progress: InventoryProgress::default(),
            completed_clean_scan: None,
            selected_safe_paths: HashSet::new(),
            pending_clean: None,
            safe_page: 0,
            can_undo: false,
            cleaner_status: None,
            duplicate_review: DuplicateReviewState::default(),
            app_subtab: AppSubTab::Move,
            apps: Vec::new(),
            all_apps: Vec::new(),
            personal_folders: Vec::new(),
            apps_loaded: false,
            apps_busy: false,
            appmove_target_drive: "G".into(),
            pending_move_idx: None,
            appmove_status: None,
            local_appmove_receipt: None,
            transfer_subtab: TransferSubTab::BackupRestore,
            transfer_loaded: false,
            transfer_busy: false,
            archive_confirmed_target: None,
            archive_source_path_review: ArchiveSourcePathReview::default(),
            archive_refresh_in_flight: false,
            archive_refresh_notice: None,
            archive_list_received: false,
            archive_list_observation: BackupListObservation::UnknownLegacy,
            archive_label_observation: None,
            archive_list_request: ArchiveListRequest::Idle,
            archive_list_detail_epoch: Some(0),
            archive_list_detail: None,
            transfer_archive_outcome: None,
            transfer_archive_logical_bytes: None,
            transfer_lan_status: None,
            data_rescue_notice: None,
            transfer_status: None,
            backups: Vec::new(),
            rescue_source_drive: "D".into(),
            offline_profiles: Vec::new(),
            product_keys: Vec::new(),
            revealed_key_ids: HashSet::new(),
            undelete_subtab: UndeleteSubTab::Recovery,
            undelete_filter: UndeleteCategoryFilter::All,
            undelete_preview_id: None,
            undelete_preview_return: None,
            recovery_text_revision: 0,
            recovery_text_binding: None,
            disk_health: Vec::new(),
            disk_health_loaded: false,
            disk_health_status: None,
            undelete_source_drive: "C".into(),
            undelete_dest_dir: r"G:\FaddaRecovered".into(),
            undelete_picker_notice: None,
            undelete_activity: None,
            undelete_report: None,
            selected_undelete_ids: HashSet::new(),
            undelete_status: None,
            recovery_save_details: None,
            protection_notice: None,
            global_banner: None,
            scroll_offsets: [0.0; ActiveTab::ALL.len()],
            anim_tick: 0,
        }
    }

    pub fn is_any_busy(&self) -> bool {
        self.drives_busy
            || self.cleaner_busy
            || self.fast_overview.busy()
            || self.profile_advisory.busy()
            || self.duplicate_review.pending()
            || self.apps_busy
            || self.transfer_busy
            || self.undelete_busy()
    }

    /// Retire page-local review and reveal states without dropping loaded data.
    #[cfg(any(windows, test))]
    pub(crate) fn set_navigation_view(&mut self, tab: ActiveTab, transfer_subtab: TransferSubTab) {
        if self.tab == ActiveTab::Cleaner && tab != ActiveTab::Cleaner {
            self.cancel_safe_preview();
            if self.cleaner_subtab == CleanerSubTab::Duplicates {
                self.duplicate_review.retire_retention_intent();
            }
        }
        if self.tab == ActiveTab::Undelete && tab != ActiveTab::Undelete {
            self.clear_undelete_preview();
        }
        let archive_view = (ActiveTab::Transfer, TransferSubTab::BackupRestore);
        if (self.tab, self.transfer_subtab) == archive_view
            && (tab, transfer_subtab) != archive_view
        {
            self.archive_source_path_review.retire();
            self.retire_archive_list_detail();
        }
        let keys_view = (ActiveTab::Transfer, TransferSubTab::ProductKeys);
        if (self.tab, self.transfer_subtab) == keys_view && (tab, transfer_subtab) != keys_view {
            self.revealed_key_ids.clear();
        }
        self.tab = tab;
        self.transfer_subtab = transfer_subtab;
    }

    /// Home changes navigation only. It does not use the sidebar's auto-load
    /// handler or dispatch any worker command.
    #[cfg(any(windows, test))]
    pub(crate) fn open_home_goal(&mut self, goal: HomeGoal) -> bool {
        if self.tab != ActiveTab::Home || (goal.is_secondary() && !self.home_more) {
            return false;
        }
        self.tab = match goal {
            HomeGoal::Clean | HomeGoal::BrowseIndexedFiles | HomeGoal::VerifyDuplicates => {
                self.cleaner_subtab = match goal {
                    HomeGoal::BrowseIndexedFiles => CleanerSubTab::Tree,
                    HomeGoal::VerifyDuplicates => CleanerSubTab::Duplicates,
                    _ => CleanerSubTab::Safe,
                };
                ActiveTab::Cleaner
            }
            HomeGoal::InspectDrives => ActiveTab::Overview,
            HomeGoal::RecoverDeleted | HomeGoal::InspectDiskHealth | HomeGoal::ProtectFiles => {
                self.undelete_subtab = match goal {
                    HomeGoal::InspectDiskHealth => UndeleteSubTab::DiskHealth,
                    HomeGoal::ProtectFiles => UndeleteSubTab::Protection,
                    _ => UndeleteSubTab::Recovery,
                };
                ActiveTab::Undelete
            }
            HomeGoal::MoveApps | HomeGoal::MoveFolders => {
                self.app_subtab = if goal == HomeGoal::MoveApps {
                    AppSubTab::Move
                } else {
                    AppSubTab::PersonalFolders
                };
                ActiveTab::AppMove
            }
            HomeGoal::ArchiveFiles | HomeGoal::CopyFromOfflineDisk | HomeGoal::ProductKeys => {
                self.transfer_subtab = match goal {
                    HomeGoal::CopyFromOfflineDisk => TransferSubTab::DataRescue,
                    HomeGoal::ProductKeys => TransferSubTab::ProductKeys,
                    _ => TransferSubTab::BackupRestore,
                };
                ActiveTab::Transfer
            }
            HomeGoal::Settings => ActiveTab::Settings,
        };
        self.set_current_scroll(0.0);
        true
    }

    pub(crate) fn displayed_appmove_status(&self) -> Option<&StatusBanner> {
        if self.local_appmove_receipt.is_some()
            && (self.tab != ActiveTab::AppMove
                || self.app_subtab != AppSubTab::Move
                || self.apps_busy)
        {
            return None;
        }
        self.appmove_status.as_ref()
    }

    /// Scope and verification boundary of a completed local app relocation.
    pub(crate) fn displayed_appmove_fidelity(&self) -> Option<(&'static str, &'static str)> {
        if self.displayed_appmove_status()?.tone != StatusTone::Success {
            return None;
        }
        let scope = match self.local_appmove_receipt? {
            LocalAppMoveReceipt::Moved => "اتنقل مجلد البرنامج على الجهاز ده بس.",
            LocalAppMoveReceipt::Restored => "رجع مجلد البرنامج على الجهاز ده بس.",
        };
        Some((scope, "تشغيل البرنامج وتفعيله ما اتختبروش."))
    }

    /// Logical payload of the last completed archive operation, not a size
    /// estimate for a listed archive or a measurement of storage allocation.
    pub(crate) fn displayed_archive_logical_bytes(&self) -> Option<u64> {
        if self.transfer_subtab == TransferSubTab::BackupRestore && !self.transfer_busy {
            self.transfer_archive_logical_bytes
        } else {
            None
        }
    }

    pub(crate) fn displayed_created_archive_path(&self) -> Option<&Path> {
        if self.transfer_busy || self.transfer_subtab != TransferSubTab::BackupRestore {
            return None;
        }
        match self.transfer_archive_outcome.as_ref() {
            Some(ArchiveOutcome::Created { archive_path, .. }) => Some(archive_path),
            _ => None,
        }
    }

    pub(crate) fn displayed_archive_restore(&self) -> Option<&ArchiveRestoreReceipt> {
        if self.transfer_busy || self.transfer_subtab != TransferSubTab::BackupRestore {
            return None;
        }
        match self.transfer_archive_outcome.as_ref() {
            Some(ArchiveOutcome::Restored(receipt)) => Some(receipt),
            _ => None,
        }
    }

    pub(crate) fn displayed_archive_written_prefix(&self) -> Option<ArchiveRestoreWritePrefix> {
        if self.transfer_busy || self.transfer_subtab != TransferSubTab::BackupRestore {
            return None;
        }
        match self.transfer_archive_outcome.as_ref() {
            Some(ArchiveOutcome::RestoreStopped { written_prefix, .. }) => *written_prefix,
            _ => None,
        }
    }

    pub(crate) fn displayed_transfer_status(&self) -> Option<&StatusBanner> {
        match self.transfer_subtab {
            TransferSubTab::BackupRestore if !self.transfer_busy => {
                match self.transfer_archive_outcome.as_ref() {
                    Some(
                        ArchiveOutcome::Banner(status)
                        | ArchiveOutcome::Created { status, .. }
                        | ArchiveOutcome::RestoreStopped { status, .. },
                    ) => Some(status),
                    _ => None,
                }
            }
            TransferSubTab::LanTransfer if !self.transfer_busy => self.transfer_lan_status.as_ref(),
            // The previous outcome must not announce completion while work is still pending.
            TransferSubTab::BackupRestore | TransferSubTab::LanTransfer => None,
            TransferSubTab::DataRescue => self.displayed_data_rescue_notice().map(|n| &n.status),
            TransferSubTab::ProductKeys => self.transfer_status.as_ref(),
        }
    }

    pub(crate) fn can_refresh_transfer_hub(&self) -> bool {
        self.tab == ActiveTab::Transfer
            && !self.transfer_busy
            && (self.transfer_subtab != TransferSubTab::BackupRestore || !self.drives_busy)
    }

    pub(crate) fn can_request_archive_source_paths(&self) -> bool {
        self.tab == ActiveTab::Transfer
            && self.transfer_subtab == TransferSubTab::BackupRestore
            && !self.is_any_busy()
            && !self.archive_source_path_review.pending()
    }

    pub(crate) fn archive_source_review_started(&self) -> bool {
        self.archive_source_path_review.started()
    }

    pub(crate) fn archive_source_review_pending(&self) -> bool {
        self.archive_source_path_review.pending()
    }

    pub(crate) fn archive_source_path_rows(&self) -> Option<&ArchiveSourcePaths> {
        self.archive_source_path_review.rows()
    }

    pub(crate) fn archive_source_path_generation(&self) -> Option<u64> {
        self.archive_source_path_review.received_generation()
    }

    pub(crate) fn archive_path_viewer(&self) -> Option<&ArchivePathViewer> {
        self.archive_source_path_review.viewer()
    }

    pub(crate) fn can_archive_path_reader_action(
        &self,
        request_id: u64,
        row: ArchivePathRow,
        page: Option<usize>,
        command: ArchivePathCommand,
    ) -> bool {
        self.tab == ActiveTab::Transfer
            && self.transfer_subtab == TransferSubTab::BackupRestore
            && self
                .archive_source_path_review
                .can_reader_action(request_id, row, page, command)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn archive_path_reader_action(
        &mut self,
        request_id: u64,
        row: ArchivePathRow,
        page: Option<usize>,
        command: ArchivePathCommand,
    ) -> bool {
        self.can_archive_path_reader_action(request_id, row, page, command)
            && self
                .archive_source_path_review
                .reader_action(request_id, row, page, command)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn request_archive_source_paths(&mut self, tx: &Sender<WorkerCmd>) {
        if !self.can_request_archive_source_paths() {
            return;
        }
        let Some(request_id) = self.archive_source_path_review.begin() else {
            return;
        };
        if tx
            .send(WorkerCmd::ReviewArchiveSourcePaths { request_id })
            .is_err()
        {
            self.archive_source_path_review.fail_pending();
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn note_archive_source_review_disconnect(&mut self) -> bool {
        self.archive_source_path_review.disconnect()
    }

    pub(crate) fn archive_refresh_pending(&self) -> bool {
        self.archive_refresh_in_flight
    }

    pub(crate) fn displayed_archive_refresh_notice(&self) -> Option<&StatusBanner> {
        if self.transfer_subtab == TransferSubTab::BackupRestore && !self.transfer_busy {
            self.archive_refresh_notice.as_ref()
        } else {
            None
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn note_transfer_hub_send(&mut self, accepted: bool) {
        self.retire_archive_list_detail();
        self.archive_list_request = if accepted {
            ArchiveListRequest::Pending
        } else {
            ArchiveListRequest::EnqueueRejected
        };
    }

    #[cfg(any(windows, test))]
    pub(crate) fn note_transfer_hub_disconnect(&mut self) -> bool {
        if self.archive_list_request != ArchiveListRequest::Pending {
            return false;
        }
        self.archive_list_request = ArchiveListRequest::ReplyLost;
        self.retire_archive_list_detail();
        true
    }

    pub(crate) fn archive_list_guidance(&self) -> &'static str {
        if self.archive_refresh_pending() {
            return "جارٍ تحديث الأقراص وقائمة النسخ...";
        }
        match self.archive_list_request {
            ArchiveListRequest::Pending => return "جارٍ تحميل قائمة النسخ...",
            ArchiveListRequest::EnqueueRejected => return "طلب تحميل قائمة النسخ ما اتبعتش.",
            ArchiveListRequest::ReplyLost => return "تحميل القائمة ما اكتملش؛ الرد ما وصلش.",
            ArchiveListRequest::Idle => {}
        }
        if self.transfer_busy {
            return "في انتظار ردّ العملية...";
        }
        // transfer_loaded itself is also a receipt of a hub reply (including demo fixtures).
        let received = self.archive_list_received || self.transfer_loaded;
        if self.displayed_archive_refresh_notice().is_some() {
            return match (received, self.can_refresh_transfer_hub()) {
                (true, true) => "التحديث ما اكتملش. دي آخر بيانات وصلتنا؛ حدّث الأقراص.",
                (true, false) => "التحديث ما اكتملش. دي آخر بيانات وصلتنا.",
                (false, true) => "القائمة لسه ما وصلتش. جرّب تحديث الأقراص.",
                (false, false) => "القائمة لسه ما وصلتش.",
            };
        }
        if !received {
            return if self.can_refresh_transfer_hub() {
                "قائمة النسخ لسه ما اتحمّلتش. اضغط تحديث الأقراص."
            } else {
                "قائمة النسخ لسه ما اتحمّلتش. بيانات الأقراص مش جاهزة."
            };
        }
        if self.backups.is_empty() {
            // This describes visible rows only, not an empty/readable directory.
            "مفيش نسخ ظاهرة في القائمة. دي بتدور في المجلد ده بس."
        } else if let Some(issue) = self.archive_destination_issue() {
            issue.list_guidance(self.can_refresh_transfer_hub())
        } else if self.archive_reviewed_target().is_none() {
            "اعتمد قرص الأرشيف الأول. الملفات الموجودة مش هتتبدّل."
        } else {
            "اختار نسخة من القائمة. لو ملف موجود في الوجهة، مش هيتستبدل."
        }
    }

    /// A list-bearing reply is eligible for presentation only in its existing
    /// current, settled Archive view. The reply says nothing about later disk state.
    fn archive_list_is_settled(&self) -> bool {
        self.tab == ActiveTab::Transfer
            && self.transfer_subtab == TransferSubTab::BackupRestore
            && !self.transfer_busy
            && !self.archive_refresh_pending()
            && self.archive_list_request == ArchiveListRequest::Idle
            && self.displayed_archive_refresh_notice().is_none()
            && (self.archive_list_received || self.transfer_loaded)
    }

    fn current_typed_archive_list_observation(&self) -> Option<&BackupListObservation> {
        let observation = &self.archive_list_observation;
        let directory = observation.directory()?;
        // The observed path must still agree textually with the configured
        // search directory we display. Lossy spelling is not exact evidence.
        // This comparison is not a filesystem identity or authority check.
        if !observation.agrees_with_row_count(self.backups.len())
            || directory.to_str().is_none()
            || directory
                != Path::new(&self.storage_root_display)
                    .join("backups")
                    .as_path()
        {
            return None;
        }
        Some(observation)
    }

    /// Relate the historical Create receipt to the current settled list only
    /// by exact recorded spelling, never by filesystem identity or normalized path.
    pub(crate) fn displayed_created_archive_list_spelling(&self) -> Option<&'static str> {
        if !self.archive_list_is_settled() {
            return None;
        }
        let saved = self.displayed_created_archive_path()?;
        saved.to_str()?;
        let BackupListObservation::Enumerated {
            iterator_errors,
            unread_headers,
            unsupported_versions,
            rejected_headers,
            ..
        } = self.current_typed_archive_list_observation()?
        else {
            return None;
        };
        if self
            .backups
            .iter()
            .any(|row| row.archive_path.as_os_str() == saved.as_os_str())
        {
            return Some(
                "على الجهاز ده: نفس كتابة مسار النسخة المحفوظة ظهرت في القائمة الحالية. ده مش فحص للمحتوى.",
            );
        }
        if *iterator_errors == 0
            && *unread_headers == 0
            && *unsupported_versions == 0
            && *rejected_headers == 0
        {
            Some(
                "على الجهاز ده: كتابة مسار النسخة المحفوظة مش ضمن الصفوف الظاهرة في القائمة الحالية. ده مش دليل إن الملف مش موجود.",
            )
        } else {
            // A partial, unavailable or legacy list doesn't support a
            // negative statement even about an exact recorded spelling.
            None
        }
    }

    /// An aggregate display warning about the settled reply, not about an
    /// individual row or the current contents of any file.
    pub(crate) fn displayed_archive_label_warning(&self) -> Option<String> {
        if !self.archive_list_is_settled() {
            return None;
        }
        let (accepted, replacements) = self.archive_label_observation?;
        if replacements == 0
            || replacements > accepted
            || !matches!(
                self.current_typed_archive_list_observation(),
                Some(BackupListObservation::Enumerated { accepted_rows, .. })
                    if *accepted_rows == accepted
            )
        {
            return None;
        }
        Some(format!(
            "أسماء ظهرت ببدائل في القراءة دي: {replacements}.\nترميز الأسماء دي غير صالح."
        ))
    }

    /// Fixed-size, read-only footer messages. Preserve the exact legacy
    /// caveat when no matching typed receipt exists; do not infer absence.
    pub(crate) fn displayed_archive_list_visibility_lines(&self) -> [Option<&'static str>; 6] {
        let mut lines = [None; 6];
        if !self.archive_list_is_settled() {
            return lines;
        }
        match self.current_typed_archive_list_observation() {
            Some(BackupListObservation::DirectoryUnavailable { kind, .. }) => {
                lines[0] = Some("مجلد البحث ما اتفتحش في المحاولة دي.");
                lines[1] = Some(match kind {
                    std::io::ErrorKind::NotFound => "رد النظام: المسار غير موجود. القائمة لم تُفحص.",
                    std::io::ErrorKind::PermissionDenied => {
                        "رد النظام: الصلاحية مرفوضة. القائمة لم تُفحص."
                    }
                    _ => "القائمة لم تُفحص؛ راجع المجلد والصلاحيات.",
                });
            }
            Some(BackupListObservation::Enumerated {
                accepted_rows,
                nonmatching_entries,
                iterator_errors,
                unread_headers,
                unsupported_versions,
                rejected_headers,
                ..
            }) => {
                let skips = [
                    (*iterator_errors > 0, "في مدخلات بالمجلد ما اتقرتش."),
                    (*unread_headers > 0, "في ترويسات ملفات ما اتقرتش."),
                    (*unsupported_versions > 0, "في ترويسات بإصدار غير مدعوم."),
                    (*rejected_headers > 0, "في ترويسات ما اتقبلتش."),
                ];
                if skips.iter().any(|(present, _)| *present) {
                    lines[0] = Some("القائمة ما اكتملتش في القراءة دي.");
                    let mut next = 1;
                    for (present, message) in skips {
                        if present {
                            lines[next] = Some(message);
                            next += 1;
                        }
                    }
                    lines[next] = Some(if *accepted_rows == 0 {
                        "مفيش ترويسات ظاهرة؛ ده مش دليل إن الملف مش موجود."
                    } else {
                        "دي نتائج الترويسات اللي اتقرت؛ المحتوى ما اتفحصش."
                    });
                } else if *accepted_rows == 0 {
                    lines[0] = Some(if *nonmatching_entries == 0 {
                        "المجلد ما رجّعش مدخلات في القراءة دي."
                    } else {
                        "ما ظهرش ملف بامتداد faddabak في القراءة دي."
                    });
                    lines[1] = Some("ده وصف للقراءة دي فقط؛ النسخة ممكن تكون في مكان تاني.");
                } else {
                    lines[0] = Some("اتقرت ترويسات النسخ الظاهرة في القراءة دي.");
                    lines[1] = Some("المحتوى ما اتفحصش؛ ده مش ضمان لإمكانية الاستعادة.");
                }
            }
            _ => {
                lines[0] = Some(if self.backups.is_empty() {
                    "رد القائمة وصل؛ مفيش نسخ ظاهرة.\nمش تأكيد إن المجلد فاضي أو مقروء."
                } else {
                    "لو نسختك مش ظاهرة،\nده مش دليل إن الملف مش موجود."
                });
                lines[1] = Some(
                    "بتظهر ملفات faddabak اللي ترويستها اتقرت بس.\nراجع المجلد وامتداد الملف.",
                );
            }
        }
        lines
    }

    #[cfg(test)]
    pub(crate) fn displayed_archive_list_visibility_caveat(&self) -> Option<&'static str> {
        self.displayed_archive_list_visibility_lines()[0]
    }

    fn retire_archive_list_detail(&mut self) {
        self.archive_list_detail = None;
        self.archive_list_detail_epoch = self
            .archive_list_detail_epoch
            .and_then(|generation| generation.checked_add(1));
    }

    pub(crate) fn archive_list_detail_generation(&self, ordinal: usize) -> Option<u64> {
        // A demo row, in-memory list without a reply, or partial refresh does
        // not make a current list-detail token available.
        if !self.archive_list_received || !self.archive_list_is_settled() {
            return None;
        }
        let row = self.backups.get(ordinal)?;
        // Bound the one snapshot even for a fabricated oversized backend row.
        // This is an allocation limit, not Windows path or format validation.
        if row.archive_path.as_os_str().len() > 4 * 32_767 || row.label.len() > 4096 {
            return None;
        }
        self.archive_list_detail_epoch
    }

    pub(crate) fn displayed_archive_list_detail(
        &self,
    ) -> Option<(u64, usize, &BackupArchiveSummary)> {
        let review = self.archive_list_detail.as_ref()?;
        if self.archive_list_detail_generation(review.ordinal) != Some(review.generation) {
            return None;
        }
        let current = self.backups.get(review.ordinal)?;
        let snapshot = &review.snapshot;
        // Compare only the displayed record, not file identity, readability,
        // or contents. Public preview fixtures can replace rows in place.
        if current.archive_path != snapshot.archive_path
            || current.label != snapshot.label
            || current.created_unix != snapshot.created_unix
            || current.entry_count != snapshot.entry_count
            || current.archive_bytes != snapshot.archive_bytes
        {
            return None;
        }
        Some((review.generation, review.ordinal, current))
    }

    pub(crate) fn can_archive_list_detail_action(
        &self,
        generation: u64,
        ordinal: usize,
        open: bool,
    ) -> bool {
        if self.archive_list_detail_generation(ordinal) != Some(generation) {
            return false;
        }
        if self
            .archive_list_detail
            .as_ref()
            .is_some_and(|review| (review.generation, review.ordinal) == (generation, ordinal))
        {
            // Even an in-place replacement of the selected record cannot
            // make an old action operate on the replacement.
            return !open && self.displayed_archive_list_detail().is_some();
        }
        open
    }

    #[cfg(any(windows, test))]
    pub(crate) fn archive_list_detail_action(
        &mut self,
        generation: u64,
        ordinal: usize,
        open: bool,
    ) -> bool {
        if !self.can_archive_list_detail_action(generation, ordinal, open) {
            return false;
        }
        self.archive_list_detail = if open {
            Some(ListedArchiveDetail {
                generation,
                ordinal,
                snapshot: self.backups[ordinal].clone(),
            })
        } else {
            None
        };
        true
    }

    #[cfg(any(windows, test))]
    fn fail_archive_refresh(&mut self) {
        self.retire_archive_list_detail();
        if std::mem::take(&mut self.archive_refresh_in_flight) {
            self.drives_busy = false;
            self.transfer_busy = false;
        }
        self.archive_confirmed_target = None;
        self.archive_list_request = ArchiveListRequest::Idle;
        // A list refresh is not an archive write. Keep its failure independent
        // from the last completed Create/Restore result and recorded byte count.
        self.archive_refresh_notice = Some(StatusBanner {
            tone: StatusTone::Error,
            text: "الأقراص وقائمة النسخ ما اتحدّثوش بالكامل.".into(),
        });
    }

    #[cfg(any(windows, test))]
    pub(crate) fn request_transfer_hub_refresh(&mut self, tx: &Sender<WorkerCmd>) {
        if !self.can_refresh_transfer_hub() {
            return;
        }
        let archive = self.transfer_subtab == TransferSubTab::BackupRestore;
        if archive {
            // FIFO on this worker: collect inventory before reloading the hub.
            // Archive writes stay disabled until both replies have been applied.
            if tx.send(WorkerCmd::RefreshDrives).is_err() {
                self.fail_archive_refresh();
                return;
            }
            self.drives_busy = true;
            self.archive_refresh_in_flight = true;
        }
        let accepted = tx.send(WorkerCmd::LoadTransferHub).is_ok();
        self.note_transfer_hub_send(accepted);
        if accepted {
            self.transfer_busy = true;
            if archive {
                self.archive_refresh_notice = None;
            }
        } else if archive {
            self.fail_archive_refresh();
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn handle_archive_refresh_disconnect(&mut self) -> bool {
        if !self.archive_refresh_in_flight {
            return false;
        }
        self.fail_archive_refresh();
        true
    }

    fn listed_archive_target(&self, letter: &str) -> Option<&str> {
        self.drives
            .iter()
            .find(|drive| {
                !drive.is_system_drive
                    && drive.letter.len() == 1
                    && drive.letter.as_bytes()[0].is_ascii_alphabetic()
                    && !drive.letter.eq_ignore_ascii_case("C")
                    && drive.letter.eq_ignore_ascii_case(letter)
            })
            .map(|drive| drive.letter.as_str())
    }

    pub(crate) fn archive_reviewed_target(&self) -> Option<&str> {
        if !self.drives_loaded || self.drives_busy {
            return None;
        }
        self.archive_confirmed_target
            .as_deref()
            .and_then(|letter| self.listed_archive_target(letter))
    }

    pub(crate) fn archive_suggested_target(&self) -> Option<&str> {
        if !self.drives_loaded || self.drives_busy || self.archive_refresh_notice.is_some() {
            return None;
        }
        self.archive_reviewed_target()
            .or_else(|| self.listed_archive_target(&self.appmove_target_drive))
    }

    pub(crate) fn archive_destination_issue(&self) -> Option<ArchiveDestinationIssue> {
        if self.archive_suggested_target().is_some() {
            return None;
        }
        Some(if self.archive_refresh_notice.is_some() {
            ArchiveDestinationIssue::InventoryStale
        } else if !self.drives_loaded || self.drives_busy {
            ArchiveDestinationIssue::InventoryNotReady
        } else if self
            .drives
            .iter()
            .any(|drive| self.listed_archive_target(&drive.letter).is_some())
        {
            // The shared current AppMove letter is not a listed candidate,
            // but another listed letter meets the existing display filter.
            ArchiveDestinationIssue::SharedChoiceInvalid
        } else {
            ArchiveDestinationIssue::NoListedLetter
        })
    }

    #[cfg(any(windows, test))]
    pub(crate) fn confirm_archive_destination(&mut self, reviewed: &str) {
        if self.tab == ActiveTab::Transfer
            && self.transfer_subtab == TransferSubTab::BackupRestore
            && !self.transfer_busy
            && self.archive_suggested_target() == Some(reviewed)
        {
            self.archive_confirmed_target = Some(reviewed.to_owned());
        }
    }

    #[cfg(windows)]
    pub(crate) fn select_appmove_target(&mut self, drive: String) {
        if !self.appmove_target_drive.eq_ignore_ascii_case(&drive) {
            self.archive_confirmed_target = None;
        }
        self.appmove_target_drive = drive;
        self.pending_move_idx = None;
    }

    /// Submit one archive action. Busy means the worker channel accepted the
    /// request, not that the operation has already started or succeeded.
    #[cfg(any(windows, test))]
    pub(crate) fn request_archive_operation(
        &mut self,
        tx: &Sender<WorkerCmd>,
        restore_path: Option<PathBuf>,
        reviewed: &str,
    ) {
        if self.tab != ActiveTab::Transfer
            || self.transfer_subtab != TransferSubTab::BackupRestore
            || self.transfer_busy
        {
            return;
        }
        // Compare the drive named by the clicked action with this screen's explicit
        // review and the latest inventory. A missing or stale choice never delegates.
        let Some(target_drive) = self
            .archive_reviewed_target()
            .filter(|target| *target == reviewed)
            .map(str::to_owned)
        else {
            return;
        };
        let (command, not_started) = match restore_path {
            Some(archive_path) => (
                WorkerCmd::RestoreBackup {
                    archive_path,
                    target_drive,
                },
                "استعادة النسخة ما بدأتش.",
            ),
            None => (
                WorkerCmd::CreatePersonalBackup(target_drive),
                "إنشاء النسخة ما بدأش.",
            ),
        };
        if tx.send(command).is_ok() {
            self.retire_archive_list_detail();
            self.transfer_busy = true;
        } else {
            self.transfer_archive_logical_bytes = None;
            self.transfer_archive_outcome = Some(ArchiveOutcome::Banner(StatusBanner {
                tone: StatusTone::Error,
                text: not_started.into(),
            }));
        }
    }

    fn displayed_data_rescue_notice(&self) -> Option<&DataRescueNotice> {
        if self.transfer_subtab == TransferSubTab::DataRescue && !self.transfer_busy {
            self.data_rescue_notice.as_ref()
        } else {
            None
        }
    }

    pub(crate) fn displayed_rescue_destination(&self) -> Option<&Path> {
        self.displayed_data_rescue_notice()?.copied_to.as_deref()
    }

    pub(crate) fn displayed_rescue_error_detail(&self) -> Option<&str> {
        self.displayed_data_rescue_notice()?.error_detail.as_deref()
    }

    pub fn current_scroll(&self) -> f32 {
        self.scroll_offsets[self.tab.index()]
    }

    pub fn set_current_scroll(&mut self, offset: f32) {
        self.scroll_offsets[self.tab.index()] = offset.max(0.0);
    }

    pub fn reset_safe_selection(&mut self) {
        self.completed_clean_scan = None;
        self.inventory_progress.retire();
        self.selected_safe_paths.clear();
        self.pending_clean = None;
        self.expanded_item_idx = None;
        self.safe_page = 0;
    }

    pub(crate) fn clear_tree_projection(&mut self) {
        self.tree_nodes.clear();
        self.tree_tracked_count = None;
        self.tree_loading = false;
        self.tree_request_id = self.tree_request_id.wrapping_add(1);
    }

    #[cfg(any(windows, test))]
    pub(crate) fn tree_projection_revision(&self) -> u64 {
        self.tree_request_id
    }

    pub(crate) fn file_candidates_require_full_analysis(&self) -> bool {
        self.inventory
            .as_ref()
            .is_some_and(|inventory| !inventory.file_candidates_recorded())
    }

    pub(crate) fn show_root_tree(&mut self) {
        self.tree_stack.clear();
        self.clear_tree_projection();
        if let Some(inventory) = &self.inventory {
            if inventory
                .drive_letter
                .eq_ignore_ascii_case(&self.cleaner_drive)
            {
                let recorded = inventory.file_candidates_recorded();
                self.tree_nodes = inventory
                    .top_dirs
                    .iter()
                    .filter(|row| row.is_dir || recorded)
                    .cloned()
                    .collect();
                self.tree_tracked_count = if recorded {
                    inventory.top_dirs_tracked_count
                } else {
                    None
                };
            }
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn request_tree_children(&mut self, parent_frn: u64) -> WorkerCmd {
        self.clear_tree_projection();
        self.tree_loading = true;
        WorkerCmd::TreeChildren {
            parent_frn,
            total_bytes: self.inventory.as_ref().map_or(0, |inv| inv.total_bytes),
            request_id: self.tree_request_id,
        }
    }

    pub fn begin_clean_scan(&mut self) -> u64 {
        self.tree_stack.clear();
        self.clear_tree_projection();
        self.reset_safe_selection();
        self.duplicate_review.invalidate();
        self.clean_scan_id = self.clean_scan_id.wrapping_add(1);
        self.clean_scan_id
    }

    #[cfg(any(windows, test))]
    pub(crate) fn submit_clean_scan(&mut self, cmd_tx: &Sender<WorkerCmd>) {
        let scan_id = self.begin_clean_scan();
        let drive = self.cleaner_drive.clone();
        self.cleaner_busy = true;
        self.cleaner_status = None;
        self.cleaner_analyze_pending = None;
        if cmd_tx
            .send(WorkerCmd::Analyze {
                drive: drive.clone(),
                scan_id,
            })
            .is_ok()
        {
            // The queue received the request; it does not tell us when analysis starts.
            self.inventory_progress.begin(scan_id, &drive);
            self.cleaner_analyze_pending = Some((scan_id, drive));
        } else {
            self.cleaner_busy = false;
            self.cleaner_status = Some(StatusBanner {
                tone: StatusTone::Error,
                text: "تعذّر بدء الفحص".into(),
            });
        }
    }

    pub(crate) fn pending_clean_scan_drive(&self) -> Option<&str> {
        self.cleaner_analyze_pending
            .as_ref()
            .filter(|(id, _)| self.cleaner_busy && *id == self.clean_scan_id)
            .map(|(_, drive)| drive.as_str())
    }

    fn pending_inventory_progress_scope(&self) -> Option<(u64, &str)> {
        let drive = self.pending_clean_scan_drive()?;
        if self.completed_clean_scan.is_some()
            || !drive.eq_ignore_ascii_case(&self.cleaner_drive)
            || !self
                .drives
                .iter()
                .any(|d| d.letter.eq_ignore_ascii_case(drive))
        {
            return None;
        }
        Some((self.clean_scan_id, drive))
    }

    pub(crate) fn pending_inventory_observation(&self) -> Option<&InventoryObservation> {
        let (scan_id, drive) = self.pending_inventory_progress_scope()?;
        self.inventory_progress.current(scan_id, drive)
    }

    /// Retire only observational progress, never alter the pending command,
    /// completion, selected paths or ability to clean.
    #[cfg(any(windows, test))]
    pub(crate) fn retire_inventory_progress(&mut self) -> bool {
        self.inventory_progress.retire()
    }

    /// Apply only the read-only native phase; completion and selection are untouched.
    #[cfg(any(windows, test))]
    pub(crate) fn apply_inventory_returned(&mut self, message: InventoryReturnedNotice) -> bool {
        let Some((scan_id, drive)) = self.pending_inventory_progress_scope() else {
            return false;
        };
        if !message.matches_scope(scan_id, drive) {
            return false;
        }
        self.inventory_progress.accept_returned(message)
    }

    // Synthetic message seam only; deliberately not connected to the worker
    // until there is an independently verified producer of exact observations.
    #[cfg(test)]
    pub(crate) fn apply_inventory_progress(&mut self, message: InventoryProgressMessage) -> bool {
        let Some((scan_id, drive)) = self.pending_inventory_progress_scope() else {
            return false;
        };
        if !message.matches_scope(scan_id, drive) {
            return false;
        }
        self.inventory_progress.accept(message)
    }

    pub(crate) fn smart_display_rows(&self) -> impl Iterator<Item = &SmartFinding> {
        self.inventory
            .iter()
            .flat_map(|inventory| inventory.visible_smart_findings())
            .take(SMART_RENDERED_CAP)
    }

    pub(crate) fn smart_display_has_more(&self) -> bool {
        self.inventory.as_ref().is_some_and(|inventory| {
            inventory
                .visible_smart_findings()
                .nth(SMART_RENDERED_CAP)
                .is_some()
        })
    }

    // This is only current review membership, not proof or volume identity.
    // Do not silently submit a smaller subset of a stale or ambiguous selection.
    pub(crate) fn smart_selection_projection(&self) -> SmartSelectionProjection<'_> {
        if self.selected_smart_ids.is_empty() {
            return SmartSelectionProjection::Empty;
        }
        if self.completed_clean_scan != Some(self.clean_scan_id)
            || self.summary.is_none()
            || !self.inventory.as_ref().is_some_and(|inventory| {
                inventory
                    .drive_letter
                    .eq_ignore_ascii_case(&self.cleaner_drive)
            })
            || !self
                .drives
                .iter()
                .any(|drive| drive.letter.eq_ignore_ascii_case(&self.cleaner_drive))
            || self.selected_smart_ids.len() > SMART_RENDERED_CAP
        {
            return SmartSelectionProjection::Invalid;
        }

        let count = self.selected_smart_ids.len();
        let mut rows = Vec::with_capacity(count);
        let mut ids = HashSet::with_capacity(count);
        let mut paths = HashSet::with_capacity(count);
        let mut logical_bytes = 0u64;
        for finding in self
            .smart_display_rows()
            .filter(|finding| self.selected_smart_ids.contains(&finding.id))
        {
            if !finding.offers_manual_quarantine()
                || !ids.insert(&finding.id)
                || !paths.insert(finding.path.as_path())
            {
                return SmartSelectionProjection::Invalid;
            }
            let Some(sum) = logical_bytes.checked_add(finding.size_bytes) else {
                return SmartSelectionProjection::Invalid;
            };
            logical_bytes = sum;
            rows.push(finding);
        }
        if rows.len() != count {
            return SmartSelectionProjection::Invalid;
        }
        SmartSelectionProjection::Current {
            rows,
            logical_bytes,
        }
    }

    pub(crate) fn can_submit_smart_selection(
        &self,
        selection: &SmartSelectionProjection<'_>,
    ) -> bool {
        self.tab == ActiveTab::Cleaner
            && self.cleaner_subtab == CleanerSubTab::Smart
            && !self.cleaner_busy
            && !self.pending_recovery_request()
            && matches!(selection, SmartSelectionProjection::Current { .. })
    }

    pub fn safe_page_count(&self) -> usize {
        self.pending_clean
            .as_ref()
            .map_or(self.analyzed_items.len(), |s| s.paths.len())
            .div_ceil(SAFE_PAGE_SIZE)
            .max(1)
    }

    pub fn safe_page_rows(&self) -> impl Iterator<Item = (usize, &AnalyzedItem)> {
        let page = self.safe_page.min(self.safe_page_count() - 1);
        self.analyzed_items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                self.pending_clean.is_none() || self.selected_safe_paths.contains(&item.path)
            })
            .skip(page * SAFE_PAGE_SIZE)
            .take(SAFE_PAGE_SIZE)
    }

    pub fn toggle_safe_item(&mut self, idx: usize) {
        if self.cleaner_busy
            || self.pending_clean.is_some()
            || self.completed_clean_scan.is_none()
            || !self.safe_page_rows().any(|(row, _)| row == idx)
        {
            return;
        }
        let item = &self.analyzed_items[idx];
        if item.tier == VerdictTier::Safe && !self.selected_safe_paths.remove(&item.path) {
            self.selected_safe_paths.insert(item.path.clone());
        }
    }

    pub fn begin_safe_preview(&mut self) {
        if self.cleaner_busy
            || self.pending_clean.is_some()
            || self.cleaner_subtab != CleanerSubTab::Safe
        {
            return;
        }
        let Some(scan_id) = self.completed_clean_scan else {
            return;
        };
        let mut paths = Vec::with_capacity(self.selected_safe_paths.len());
        let mut estimated_bytes = 0u64;
        for item in &self.analyzed_items {
            if item.tier == VerdictTier::Safe && self.selected_safe_paths.contains(&item.path) {
                paths.push(item.path.clone());
                estimated_bytes = estimated_bytes.saturating_add(item.size_bytes);
            }
        }
        if !paths.is_empty() && paths.len() == self.selected_safe_paths.len() {
            self.pending_clean = Some(CleanupSelection {
                scan_id,
                drive: self.cleaner_drive.clone(),
                paths,
                estimated_bytes,
            });
            self.safe_page = 0;
            self.expanded_item_idx = None;
        }
    }

    pub fn cancel_safe_preview(&mut self) {
        if self.pending_clean.take().is_some() {
            self.safe_page = 0;
            self.expanded_item_idx = None;
        }
    }

    pub fn apply_drives(&mut self, drives: Vec<NativeDriveInfo>, is_initial: bool) {
        self.drives = drives;
        self.drives_loaded = true;
        self.drives_busy = false;
        if self
            .archive_confirmed_target
            .as_deref()
            .is_some_and(|target| self.listed_archive_target(target).is_none())
        {
            self.archive_confirmed_target = None;
        }
        if self.drives.is_empty() {
            self.tree_stack.clear();
            self.clear_tree_projection();
            self.reset_safe_selection();
            self.duplicate_review.invalidate();
            self.summary = None;
            self.analyzed_items.clear();
            release_retired_analyzed_backing(&mut self.analyzed_items);
            self.clear_undelete_results();
            self.undelete_status = None;
            self.protection_notice = None;
            self.disk_health_status = None;
            return;
        }
        let has_letter = |l: &str| self.drives.iter().any(|d| d.letter.eq_ignore_ascii_case(l));
        let sys_letter = self
            .drives
            .iter()
            .find(|d| d.is_system_drive)
            .or_else(|| self.drives.first())
            .map(|d| d.letter.clone())
            .unwrap_or_else(|| "C".into());

        let reset_cleaner = is_initial || !has_letter(&self.cleaner_drive);
        let reset_undelete = is_initial || !has_letter(&self.undelete_source_drive);
        let reset_appmove = is_initial || !has_letter(&self.appmove_target_drive);

        if reset_cleaner {
            self.tree_stack.clear();
            self.clear_tree_projection();
            self.reset_safe_selection();
            self.duplicate_review.invalidate();
            self.summary = None;
            self.analyzed_items.clear();
            release_retired_analyzed_backing(&mut self.analyzed_items);
            self.cleaner_drive = sys_letter.clone();
        }
        if reset_undelete {
            self.replace_undelete_source(sys_letter);
        }
        if reset_appmove {
            self.appmove_target_drive = default_non_c_drive(&self.drives, &self.cleaner_drive);
        }
        if is_initial {
            let safe_dst = default_non_c_drive(&self.drives, &self.undelete_source_drive);
            self.undelete_dest_dir = format!(r"{safe_dst}:\FaddaRecovered");
        }
    }

    pub fn apply_event(&mut self, ev: WorkerEvent) {
        self.apply_event_with_archive_prefix(ev, None);
    }

    pub(crate) fn apply_event_with_archive_prefix(
        &mut self,
        ev: WorkerEvent,
        archive_written_prefix: Option<ArchiveRestoreWritePrefix>,
    ) {
        self.apply_event_with_archive_evidence(ev, archive_written_prefix, None);
    }

    pub(crate) fn apply_event_with_archive_evidence(
        &mut self,
        ev: WorkerEvent,
        archive_written_prefix: Option<ArchiveRestoreWritePrefix>,
        archive_stop_evidence: Option<ArchiveRestoreStopEvidence>,
    ) {
        self.apply_event_with_archive_list_observation(
            ev,
            archive_written_prefix,
            archive_stop_evidence,
            None,
        );
    }

    pub(crate) fn apply_event_with_archive_list_observation(
        &mut self,
        ev: WorkerEvent,
        archive_written_prefix: Option<ArchiveRestoreWritePrefix>,
        archive_stop_evidence: Option<ArchiveRestoreStopEvidence>,
        archive_list_observation: Option<BackupListObservation>,
    ) {
        self.apply_event_with_archive_preleaf_observation(
            ev,
            archive_written_prefix,
            archive_stop_evidence,
            None,
            archive_list_observation,
        );
    }

    pub(crate) fn apply_event_with_archive_preleaf_observation(
        &mut self,
        ev: WorkerEvent,
        archive_written_prefix: Option<ArchiveRestoreWritePrefix>,
        archive_stop_evidence: Option<ArchiveRestoreStopEvidence>,
        archive_preleaf_stop_evidence: Option<ArchiveRestorePreLeafStopEvidence>,
        archive_list_observation: Option<BackupListObservation>,
    ) {
        self.apply_event_with_archive_receipt_projection(
            ev,
            archive_written_prefix,
            archive_stop_evidence,
            archive_preleaf_stop_evidence
                .map(|evidence| (evidence.phase(), evidence.completed_prefix())),
            archive_list_observation,
        );
    }

    #[cfg(windows)]
    pub(crate) fn apply_event_with_archive_label_observation(
        &mut self,
        ev: WorkerEvent,
        archive_written_prefix: Option<ArchiveRestoreWritePrefix>,
        archive_stop_evidence: Option<ArchiveRestoreStopEvidence>,
        archive_preleaf_stop_evidence: Option<ArchiveRestorePreLeafStopEvidence>,
        archive_list_observation: Option<BackupListObservation>,
        labels: Option<BackupHeaderLabelObservation>,
    ) {
        self.apply_event_with_archive_label_projection(
            ev,
            archive_written_prefix,
            archive_stop_evidence,
            archive_preleaf_stop_evidence,
            archive_list_observation,
            labels.map(|label| (label.accepted_rows(), label.replacement_display_rows())),
        );
    }

    #[cfg(any(windows, test))]
    fn apply_event_with_archive_label_projection(
        &mut self,
        ev: WorkerEvent,
        archive_written_prefix: Option<ArchiveRestoreWritePrefix>,
        archive_stop_evidence: Option<ArchiveRestoreStopEvidence>,
        archive_preleaf_stop_evidence: Option<ArchiveRestorePreLeafStopEvidence>,
        archive_list_observation: Option<BackupListObservation>,
        labels: Option<(usize, usize)>,
    ) {
        let list_reply = matches!(
            &ev,
            WorkerEvent::TransferHubLoaded { .. }
                | WorkerEvent::BackupDone { .. }
                | WorkerEvent::BackupRestored { .. }
                | WorkerEvent::BackupRestoreFailed { .. }
        );
        self.apply_event_with_archive_preleaf_observation(
            ev,
            archive_written_prefix,
            archive_stop_evidence,
            archive_preleaf_stop_evidence,
            archive_list_observation,
        );
        if list_reply {
            self.archive_label_observation = labels.filter(|&(accepted, replacements)| {
                replacements <= accepted
                    && accepted == self.backups.len()
                    && matches!(
                        self.current_typed_archive_list_observation(),
                        Some(BackupListObservation::Enumerated { accepted_rows, .. })
                            if *accepted_rows == accepted
                    )
            });
        }
    }

    #[cfg(test)]
    pub(crate) fn apply_fabricated_archive_label_list_for_test(
        &mut self,
        ev: WorkerEvent,
        observation: Option<BackupListObservation>,
        labels: Option<(usize, usize)>,
    ) {
        self.apply_event_with_archive_label_projection(ev, None, None, None, observation, labels);
    }

    #[cfg(test)]
    pub(crate) fn apply_fabricated_archive_preleaf_failure_for_test(
        &mut self,
        phase: ArchiveRestorePreLeafStopPhase,
        prefix: ArchiveRestoreWritePrefix,
    ) {
        self.apply_event_with_archive_receipt_projection(
            WorkerEvent::BackupRestoreFailed {
                error: ArchiveRestoreError::Other("تفاصيل صناعية".into()),
                backups: vec![],
            },
            None,
            None,
            Some((phase, prefix)),
            None,
        );
    }

    // UI-local projection after admission of sealed engine evidence. Tests
    // exercise fabricated phases/counts here without a provider or a writer.
    fn apply_event_with_archive_receipt_projection(
        &mut self,
        ev: WorkerEvent,
        archive_written_prefix: Option<ArchiveRestoreWritePrefix>,
        archive_stop_evidence: Option<ArchiveRestoreStopEvidence>,
        archive_preleaf_stop_evidence: Option<(
            ArchiveRestorePreLeafStopPhase,
            ArchiveRestoreWritePrefix,
        )>,
        archive_list_observation: Option<BackupListObservation>,
    ) {
        match ev {
            WorkerEvent::ProfileAdvisory(completion) => {
                self.profile_advisory.finish(completion);
            }
            WorkerEvent::FastOverview(event) => {
                self.fast_overview.apply(event);
            }
            WorkerEvent::Initialized {
                drives,
                has_quarantine,
                settings,
            } => {
                self.apply_drives(drives, true);
                self.can_undo = has_quarantine;
                self.refpack_enabled = settings.refpack_enabled;
                self.live_query_opt_in = settings.live_query_opt_in;
                self.quarantine_days = settings.quarantine_days;
                self.theme = if settings.dark_mode {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                };
            }
            WorkerEvent::Drives(drives) => {
                self.apply_drives(drives, false);
            }
            WorkerEvent::Analyzed {
                drive,
                scan_id,
                summary,
                items,
                inventory,
                has_quarantine,
            } => {
                self.cleaner_busy = false;
                self.cleaner_analyze_pending = None;
                self.inventory_progress.retire();
                if scan_id != self.clean_scan_id
                    || !drive.eq_ignore_ascii_case(&self.cleaner_drive)
                    || !self
                        .drives
                        .iter()
                        .any(|d| d.letter.eq_ignore_ascii_case(&drive))
                {
                    return;
                }
                self.reset_safe_selection();
                self.completed_clean_scan = Some(scan_id);
                self.cleaner_status = None;
                self.summary = Some(summary);
                self.analyzed_items = items;
                self.selected_smart_ids.clear();
                self.inventory = inventory;
                self.show_root_tree();
                self.can_undo = has_quarantine;
            }
            WorkerEvent::DuplicatesVerified { id, result } => {
                self.duplicate_review.finish(id, result);
            }
            WorkerEvent::TreeChildrenLoaded {
                request_id,
                projection,
            } => {
                if self.tree_loading && request_id == self.tree_request_id {
                    let unknown = self.file_candidates_require_full_analysis();
                    self.tree_nodes = projection
                        .rows
                        .into_iter()
                        .filter(|row| row.is_dir || !unknown)
                        .collect();
                    compact_accepted_tree_rows(&mut self.tree_nodes);
                    self.tree_tracked_count = if unknown {
                        None
                    } else {
                        projection.tracked_count
                    };
                    self.tree_loading = false;
                }
            }
            WorkerEvent::DeletedSafe {
                result,
                drives,
                has_quarantine,
            } => {
                self.cleaner_busy = false;
                // Possible file change: retire only the new local historical intent.
                self.duplicate_review.retire_retention_intent();
                self.reset_safe_selection();
                let was_ok = matches!(result, ActionResult::Ok(_));
                self.cleaner_status = Some(StatusBanner::from_action(&result));
                if was_ok {
                    self.analyzed_items.clear();
                    self.summary = None;
                    self.expanded_item_idx = None;
                }
                self.can_undo = has_quarantine;
                self.apply_drives(drives, false);
            }
            WorkerEvent::QuarantinedSmart {
                result,
                drives,
                has_quarantine,
            } => {
                self.cleaner_busy = false;
                // Possible file change: retire only the new local historical intent.
                self.duplicate_review.retire_retention_intent();
                self.reset_safe_selection();
                self.cleaner_status = Some(StatusBanner::from_action(&result));
                self.can_undo = has_quarantine;
                self.apply_drives(drives, false);
                // A partial quarantine can change disk contents without moving every
                // requested path. Invalidate the scan rather than guessing what moved.
                self.inventory = None;
                self.summary = None;
                self.analyzed_items.clear();
                self.clear_tree_projection();
                self.tree_stack.clear();
                self.selected_smart_ids.clear();
                if let Some(status) = &mut self.cleaner_status {
                    status.text.push_str(" — أعد الفحص لتحديث القائمة");
                }
            }
            WorkerEvent::Undone {
                result,
                drives,
                has_quarantine,
            } => {
                self.cleaner_busy = false;
                // Possible file change: retire only the new local historical intent.
                self.duplicate_review.retire_retention_intent();
                self.reset_safe_selection();
                self.cleaner_status = Some(StatusBanner::from_action(&result));
                self.can_undo = has_quarantine;
                self.apply_drives(drives, false);
                // An error may follow a partial restore. Only the no-items
                // outcome leaves the previous inventory known unchanged.
                if !matches!(result, ActionResult::Info(_)) {
                    self.clean_scan_id = self.clean_scan_id.wrapping_add(1);
                    self.inventory = None;
                    self.summary = None;
                    self.analyzed_items.clear();
                    self.clear_tree_projection();
                    self.tree_stack.clear();
                    self.selected_smart_ids.clear();
                    if let Some(status) = &mut self.cleaner_status {
                        status.text.push_str(" — أعد الفحص لتحديث القائمة");
                    }
                }
            }
            WorkerEvent::AppsDiscovered {
                movable_apps,
                all_apps,
                personal_folders,
            } => {
                self.apps_busy = false;
                self.apps_loaded = true;
                self.apps = movable_apps;
                self.all_apps = all_apps;
                self.personal_folders = personal_folders;
                self.pending_move_idx = None;
            }
            WorkerEvent::AppMoved {
                result,
                movable_apps,
                all_apps,
                drives,
            } => {
                self.apps_busy = false;
                self.local_appmove_receipt = result.is_ok().then_some(LocalAppMoveReceipt::Moved);
                self.pending_move_idx = None;
                self.apps = movable_apps;
                self.all_apps = all_apps;
                self.apply_drives(drives, false);
                self.appmove_status = Some(match result {
                    Ok(out) => StatusBanner {
                        tone: StatusTone::Success,
                        text: out.message_ar,
                    },
                    Err(e) => StatusBanner {
                        tone: StatusTone::Error,
                        text: e,
                    },
                });
            }
            WorkerEvent::AppRestored {
                result,
                movable_apps,
                all_apps,
                drives,
            } => {
                self.apps_busy = false;
                self.local_appmove_receipt =
                    result.is_ok().then_some(LocalAppMoveReceipt::Restored);
                self.apps = movable_apps;
                self.all_apps = all_apps;
                self.apply_drives(drives, false);
                self.appmove_status = Some(match result {
                    Ok(out) => StatusBanner {
                        tone: StatusTone::Success,
                        text: out.message_ar,
                    },
                    Err(e) => StatusBanner {
                        tone: StatusTone::Error,
                        text: e,
                    },
                });
            }
            WorkerEvent::AppManaged(res) => {
                self.apps_busy = false;
                self.local_appmove_receipt = None;
                self.appmove_status = Some(match res {
                    Ok(msg) => StatusBanner {
                        tone: StatusTone::Info,
                        text: msg,
                    },
                    Err(e) => StatusBanner {
                        tone: StatusTone::Error,
                        text: e,
                    },
                });
            }
            WorkerEvent::PersonalFolderMoved {
                result,
                personal_folders,
                drives,
            } => {
                self.apps_busy = false;
                self.local_appmove_receipt = None;
                self.personal_folders = personal_folders;
                self.apply_drives(drives, false);
                self.appmove_status = Some(match result {
                    Ok(out) => StatusBanner {
                        tone: StatusTone::Success,
                        text: out.message_ar,
                    },
                    Err(e) => StatusBanner {
                        tone: StatusTone::Error,
                        text: e,
                    },
                });
            }
            WorkerEvent::UndeleteScanned(res) => {
                let Some(UndeleteActivity::Scan { source_drive }) = &self.undelete_activity else {
                    return;
                };
                let is_current = source_drive.eq_ignore_ascii_case(&self.undelete_source_drive);
                self.undelete_activity = None;
                self.clear_undelete_results();
                if !is_current {
                    return;
                }
                match res {
                    Ok(rep)
                        if rep
                            .drive_letter
                            .eq_ignore_ascii_case(&self.undelete_source_drive) =>
                    {
                        self.undelete_status = Some(StatusBanner {
                            tone: StatusTone::Info,
                            text: format!(
                                "نتائج الفحص ({} ms): {} محتملة • {} جزئية أو غير مؤكدة",
                                rep.elapsed_ms, rep.recoverable_count, rep.partial_count
                            ),
                        });
                        self.undelete_report = Some(rep);
                    }
                    Ok(_) => {
                        self.undelete_status = Some(StatusBanner {
                            tone: StatusTone::Error,
                            text: "نتيجة الفحص مش للقرص المختار. افحص القرص تاني.".into(),
                        });
                    }
                    Err(e) => {
                        self.undelete_status = Some(StatusBanner {
                            tone: StatusTone::Error,
                            text: e,
                        });
                    }
                }
            }
            WorkerEvent::UndeleteRecovered {
                ok_cnt,
                uncertain_cnt,
                fail_cnt,
                first_error,
                single_saved_name,
            } => {
                // A save outcome cannot retire a different activity or invent a receipt
                // without an active Recovery save. Match before consuming the activity.
                let Some(UndeleteActivity::Save {
                    destination,
                    selected_source_letter,
                }) = &self.undelete_activity
                else {
                    return;
                };
                let destination = destination.clone();
                let selected_source_letter = *selected_source_letter;
                self.undelete_activity = None;
                let mut summary = Vec::with_capacity(4);
                if fail_cnt > 0 || ok_cnt == 0 {
                    summary.push(format!("تعذّر حفظ {fail_cnt} ملف."));
                }
                if ok_cnt > 0 {
                    summary.push(format!("اتحفظت {ok_cnt} نسخة مستخرجة."));
                    if uncertain_cnt > 0 {
                        summary.push(format!("منها {uncertain_cnt} جزئية أو غير مؤكدة."));
                    }
                    summary.push("ما اتقارنتش بالأصل.".into());
                }
                let status = StatusBanner {
                    tone: if ok_cnt == 0 {
                        StatusTone::Error
                    } else if fail_cnt > 0 || uncertain_cnt > 0 {
                        StatusTone::Warning
                    } else {
                        StatusTone::Success
                    },
                    text: summary.join("\n"),
                };
                if ok_cnt > 0 && fail_cnt == 0 {
                    self.selected_undelete_ids.clear();
                }
                self.recovery_save_details = Some(RecoverySaveDetails {
                    status: status.clone(),
                    single_saved_name: if ok_cnt == 1 { single_saved_name } else { None },
                    destination: Some(destination),
                    selected_source_letter,
                    first_error: if ok_cnt == 0 {
                        Some(
                            first_error
                                .unwrap_or_else(|| "تأكد من الصلاحيات وقرص الحفظ المختلف".into()),
                        )
                    } else {
                        first_error
                    },
                });
                self.undelete_status = Some(status);
            }
            WorkerEvent::TransferHubLoaded { backups, keys } => {
                self.transfer_busy = false;
                self.archive_refresh_in_flight = false;
                self.transfer_loaded = true;
                self.archive_list_received = true;
                self.retire_archive_list_detail();
                self.archive_list_request = ArchiveListRequest::Idle;
                self.archive_list_observation = archive_list_observation
                    .filter(|observation| observation.agrees_with_row_count(backups.len()))
                    .unwrap_or(BackupListObservation::UnknownLegacy);
                self.archive_label_observation = None;
                self.backups = backups;
                self.product_keys = keys;
            }
            WorkerEvent::ArchiveSourcePathsReviewed { request_id, rows } => {
                self.archive_source_path_review.accept(request_id, rows);
            }
            WorkerEvent::BackupDone { result, backups } => {
                self.transfer_busy = false;
                self.archive_list_received = true;
                self.retire_archive_list_detail();
                // Only a matching hub reply retires an outstanding hub-list request.
                if self.archive_list_request != ArchiveListRequest::Pending {
                    self.archive_list_request = ArchiveListRequest::Idle;
                }
                self.archive_list_observation = archive_list_observation
                    .filter(|observation| observation.agrees_with_row_count(backups.len()))
                    .unwrap_or(BackupListObservation::UnknownLegacy);
                self.archive_label_observation = None;
                self.backups = backups;
                self.transfer_archive_logical_bytes =
                    result.as_ref().ok().map(|out| out.total_bytes);
                self.transfer_archive_outcome = Some(match result {
                    Ok(out) => ArchiveOutcome::Created {
                        status: StatusBanner {
                            tone: StatusTone::Success,
                            text: out.message_ar,
                        },
                        archive_path: out.archive_path,
                    },
                    Err(e) => ArchiveOutcome::Banner(StatusBanner {
                        tone: StatusTone::Error,
                        text: e,
                    }),
                });
            }
            WorkerEvent::BackupRestored { outcome, backups } => {
                self.transfer_busy = false;
                self.archive_list_received = true;
                self.retire_archive_list_detail();
                // Only a matching hub reply retires an outstanding hub-list request.
                if self.archive_list_request != ArchiveListRequest::Pending {
                    self.archive_list_request = ArchiveListRequest::Idle;
                }
                self.archive_list_observation = archive_list_observation
                    .filter(|observation| observation.agrees_with_row_count(backups.len()))
                    .unwrap_or(BackupListObservation::UnknownLegacy);
                self.archive_label_observation = None;
                self.backups = backups;
                self.transfer_archive_logical_bytes = Some(outcome.total_bytes);
                self.transfer_archive_outcome =
                    Some(ArchiveOutcome::Restored(ArchiveRestoreReceipt {
                        files_saved: outcome.files_processed,
                        // The restore backend returns its actual destination in this field.
                        destination: outcome.archive_path,
                    }));
            }
            WorkerEvent::BackupRestoreFailed { error, backups } => {
                self.transfer_busy = false;
                self.archive_list_received = true;
                self.retire_archive_list_detail();
                // Only a matching hub reply retires an outstanding hub-list request.
                if self.archive_list_request != ArchiveListRequest::Pending {
                    self.archive_list_request = ArchiveListRequest::Idle;
                }
                self.archive_list_observation = archive_list_observation
                    .filter(|observation| observation.agrees_with_row_count(backups.len()))
                    .unwrap_or(BackupListObservation::UnknownLegacy);
                self.archive_label_observation = None;
                self.backups = backups;
                self.transfer_archive_logical_bytes = None;
                self.transfer_archive_outcome = Some(match error {
                    ArchiveRestoreError::DestinationOccupied(detail_ar) => {
                        let mut text = "الاستعادة وقفت: ملف موجود ما اتبدّلش.".to_owned();
                        // Pre-leaf evidence never belongs to a collision.
                        let prefix = archive_written_prefix
                            .filter(|_| archive_preleaf_stop_evidence.is_none());
                        if prefix.is_none() {
                            text.push_str("\nممكن تلاقي ملفات اتحفظت قبله.");
                        }
                        ArchiveOutcome::RestoreStopped {
                            status: StatusBanner {
                                tone: StatusTone::Warning,
                                text,
                            },
                            written_prefix: prefix,
                            _detail_ar: detail_ar,
                        }
                    }
                    ArchiveRestoreError::Other(text) => {
                        match (
                            archive_written_prefix,
                            archive_stop_evidence,
                            archive_preleaf_stop_evidence,
                        ) {
                            (None, Some(evidence), None) => counted_archive_other_stop(
                                evidence.phase(),
                                evidence.completed_prefix(),
                                text,
                            ),
                            (None, None, Some((phase, prefix))) => {
                                counted_archive_preleaf_stop(phase, prefix, text)
                            }
                            _ => ArchiveOutcome::Banner(StatusBanner {
                                tone: StatusTone::Error,
                                text,
                            }),
                        }
                    }
                });
            }
            WorkerEvent::LanReceiveDone(res) => {
                self.transfer_busy = false;
                self.transfer_lan_status = Some(match res {
                    Ok(sum) => StatusBanner {
                        tone: StatusTone::Success,
                        text: sum.message_ar,
                    },
                    Err(e) => StatusBanner {
                        tone: StatusTone::Warning,
                        text: e,
                    },
                });
            }
            WorkerEvent::OfflineDriveScanned(entries) => {
                self.transfer_busy = false;
                let cnt = entries.len();
                self.offline_profiles = entries;
                let status = StatusBanner {
                    tone: if cnt > 0 {
                        StatusTone::Info
                    } else {
                        StatusTone::Warning
                    },
                    text: if cnt > 0 {
                        format!(
                            "تم العثور على {cnt} مجلد بيانات مستخدم على القرص {}:",
                            self.rescue_source_drive
                        )
                    } else {
                        format!(
                            "لم يُعثر على مجلد Users يحتوي بيانات مستخدمين على القرص {}:",
                            self.rescue_source_drive
                        )
                    },
                };
                self.data_rescue_notice = Some(DataRescueNotice {
                    status,
                    copied_to: None,
                    error_detail: None,
                });
            }
            WorkerEvent::RescueDone(res) => {
                self.transfer_busy = false;
                self.data_rescue_notice = Some(match res {
                    Ok(out) => DataRescueNotice {
                        status: StatusBanner {
                            tone: StatusTone::Info,
                            text: out.summary_ar(),
                        },
                        copied_to: Some(out.dest_path),
                        error_detail: None,
                    },
                    Err(e) => DataRescueNotice {
                        status: StatusBanner {
                            tone: StatusTone::Error,
                            text: "عملية النسخ ما اكتملتش.".into(),
                        },
                        copied_to: None,
                        error_detail: Some(e),
                    },
                });
            }
            WorkerEvent::ProductKeysLoaded(keys) => {
                self.transfer_busy = false;
                let cnt = keys.len();
                self.product_keys = keys;
                self.transfer_status = Some(StatusBanner {
                    tone: StatusTone::Info,
                    text: format!("تم فحص الجهاز والعثور على {cnt} مفتاح منتج"),
                });
            }
            WorkerEvent::ProductKeysExported(res) => {
                self.transfer_busy = false;
                self.transfer_status = Some(match res {
                    Ok(p) => StatusBanner {
                        tone: StatusTone::Success,
                        text: format!("تم حفظ ملف المفاتيح بأمان في {}", p.display()),
                    },
                    Err(e) => StatusBanner {
                        tone: StatusTone::Error,
                        text: e,
                    },
                });
            }
            WorkerEvent::DiskHealthLoaded(disks) => {
                self.undelete_activity = None;
                self.disk_health_loaded = true;
                let mut available = 0;
                let mut warnings = 0;
                let mut unavailable = 0;
                for disk in &disks {
                    match disk.status {
                        DiskHealthStatus::Unavailable => unavailable += 1,
                        DiskHealthStatus::NoWarning => available += 1,
                        DiskHealthStatus::Warning => {
                            available += 1;
                            warnings += 1;
                        }
                    }
                }
                let mut text = if available == 0 {
                    "مفيش قراءات S.M.A.R.T. متاحة. صحة الأقراص مش مؤكّدة.".into()
                } else if warnings > 0 {
                    format!("ظهر تحذير S.M.A.R.T. في {warnings} من {available} قراءة متاحة.")
                } else {
                    format!("مفيش تحذير S.M.A.R.T. في {available} قراءة متاحة.")
                };
                if unavailable > 0 {
                    text.push_str(&format!(" • قراءات مش متاحة: {unavailable}"));
                }
                self.disk_health = disks;
                self.disk_health_status = Some(StatusBanner {
                    tone: if warnings > 0 {
                        StatusTone::Warning
                    } else {
                        StatusTone::Info
                    },
                    text,
                });
            }
            WorkerEvent::VaultSnapshotDone(res) => {
                self.undelete_activity = None;
                self.protection_notice = Some(ProtectionNotice {
                    status: match res {
                        Ok(v) => StatusBanner {
                            tone: if v.copied_files > 0 && v.same_length_unverified_entries == 0 {
                                StatusTone::Success
                            } else {
                                StatusTone::Info
                            },
                            text: v.message_ar,
                        },
                        Err(e) => StatusBanner {
                            tone: StatusTone::Error,
                            text: e,
                        },
                    },
                    detail: None,
                });
            }
            WorkerEvent::ByteBackupDone(res) => {
                let source_label = match self.undelete_activity.take() {
                    Some(UndeleteActivity::ByteBackup { source_drive })
                        if source_drive.len() == 1
                            && source_drive.as_bytes()[0].is_ascii_alphabetic() =>
                    {
                        format!(" من وحدة {}:", source_drive.to_ascii_uppercase())
                    }
                    _ => String::new(),
                };
                self.protection_notice = Some(match res {
                    Ok(b) => {
                        let bytes = b.bytes_imaged;
                        ProtectionNotice {
                            status: if bytes == 0 {
                                StatusBanner {
                                    tone: StatusTone::Info,
                                    text: format!("ما اتكتبش أي بايت{source_label} (0 بايت)."),
                                }
                            } else {
                                StatusBanner {
                                    tone: StatusTone::Success,
                                    text: format!("صورة خام جزئية{source_label} ({bytes} بايت). اكتمال المصدر مش متحقق منه."),
                                }
                            },
                            detail: (!b.output_path.as_os_str().is_empty())
                                .then_some(ProtectionNoticeDetail::ImageOutput(b.output_path)),
                        }
                    }
                    Err(e) => ProtectionNotice {
                        status: StatusBanner {
                            tone: StatusTone::Error,
                            text: "إنشاء الصورة الخام ما اكتملش.".into(),
                        },
                        detail: Some(ProtectionNoticeDetail::ImageError(e)),
                    },
                });
            }
        }
    }

    pub(crate) fn rescue_destination_visible(&self) -> bool {
        self.drives
            .iter()
            .any(|drive| drive.letter.eq_ignore_ascii_case("G") && !drive.is_system_drive)
    }

    pub(crate) fn rescue_copy_target(&self, entry: &OfflineProfileEntry) -> Option<&'static str> {
        (!self.transfer_busy
            && self.rescue_destination_visible()
            && !entry.drive_letter.eq_ignore_ascii_case("G")
            && entry
                .drive_letter
                .eq_ignore_ascii_case(&self.rescue_source_drive))
        .then_some("G")
    }

    pub(crate) fn undelete_busy(&self) -> bool {
        self.undelete_activity.is_some()
    }

    // Current accepted native request only, not a source lease or a held
    // report lock. Other Undelete activities are intentionally excluded.
    pub(crate) fn pending_recovery_request(&self) -> bool {
        matches!(
            self.undelete_activity.as_ref(),
            Some(UndeleteActivity::Scan { .. } | UndeleteActivity::Save { .. })
        )
    }

    #[cfg(any(windows, test))]
    pub(crate) fn note_undelete_enqueue(&mut self, activity: UndeleteActivity, accepted: bool) {
        let status = (!accepted).then(|| StatusBanner {
            tone: StatusTone::Error,
            text: "تعذّر بدء العملية".into(),
        });
        match &activity {
            UndeleteActivity::DiskHealth => self.disk_health_status = status,
            UndeleteActivity::Scan { .. } | UndeleteActivity::Save { .. } => {
                self.undelete_status = status;
            }
            UndeleteActivity::VaultSnapshot | UndeleteActivity::ByteBackup { .. } => {
                self.protection_notice = status.map(|status| ProtectionNotice {
                    status,
                    detail: None,
                });
            }
        }
        if accepted {
            self.clear_undelete_preview();
            self.undelete_activity = Some(activity);
        }
    }

    pub(crate) fn visible_recovery_save_details(&self) -> Option<&RecoverySaveDetails> {
        self.recovery_save_details.as_ref().filter(|details| {
            !self.undelete_busy() && self.undelete_status.as_ref() == Some(&details.status)
        })
    }

    fn clear_undelete_results(&mut self) {
        self.recovery_save_details = None;
        self.undelete_report = None;
        self.selected_undelete_ids.clear();
        self.clear_undelete_preview();
    }

    pub(crate) fn clear_undelete_preview(&mut self) {
        self.undelete_preview_id = None;
        self.undelete_preview_return = None;
        self.recovery_text_binding = None;
    }

    pub(crate) fn recovery_recorded_text_for_entry(
        &self,
        entry: &DeletedFileEntry,
    ) -> Option<&RecoveryTextBinding> {
        if self.tab != ActiveTab::Undelete
            || self.undelete_subtab != UndeleteSubTab::Recovery
            || self.undelete_busy()
            || self.undelete_preview_id.as_deref() != Some(entry.id.as_str())
        {
            return None;
        }
        let raw = entry.original_path.as_deref()?;
        self.recovery_text_binding
            .as_ref()
            .filter(|binding| binding.matches(&entry.id, raw))
    }

    fn current_recovery_recorded_text(&self) -> Option<&RecoveryTextBinding> {
        self.recovery_text_binding.as_ref()?;
        if self.tab != ActiveTab::Undelete
            || self.undelete_subtab != UndeleteSubTab::Recovery
            || self.undelete_busy()
        {
            return None;
        }
        let id = self.undelete_preview_id.as_ref()?;
        let entry = self
            .visible_undelete_entries()
            .find(|entry| &entry.id == id)?;
        self.recovery_recorded_text_for_entry(entry)
    }

    pub(crate) fn can_recovery_text_action(&self, action: &RecoveryTextAction) -> bool {
        self.current_recovery_recorded_text()
            .is_some_and(|binding| binding.can_action(action))
    }

    #[cfg(any(windows, test))]
    pub(crate) fn recovery_text_action(
        &self,
        command: RecoveryTextCommand,
    ) -> Option<RecoveryTextAction> {
        let binding = self.current_recovery_recorded_text()?;
        let action = binding.action(command);
        binding.can_action(&action).then_some(action)
    }

    /// Retire an observed mismatch permanently, not just for one paint.
    #[cfg(any(windows, test))]
    pub(crate) fn retire_stale_recovery_text(&mut self) -> bool {
        if self.recovery_text_binding.is_some() && self.current_recovery_recorded_text().is_none() {
            self.recovery_text_binding = None;
            true
        } else {
            false
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn apply_recovery_text_action(&mut self, action: &RecoveryTextAction) -> bool {
        self.retire_stale_recovery_text();
        if !self.can_recovery_text_action(action) {
            return false;
        }
        let Some(revision) = self.recovery_text_revision.checked_add(1) else {
            return false;
        };
        let Some(binding) = self.recovery_text_binding.as_mut() else {
            return false;
        };
        if !binding.apply(action, revision) {
            return false;
        }
        self.recovery_text_revision = revision;
        true
    }

    fn replace_undelete_source(&mut self, drive: String) {
        if !self.undelete_source_drive.eq_ignore_ascii_case(&drive) {
            self.clear_undelete_results();
            self.undelete_status = None;
            self.undelete_picker_notice = None;
        }
        self.undelete_source_drive = drive;
    }

    pub(crate) fn scoped_undelete_report(&self) -> Option<&UndeleteScanReport> {
        self.undelete_report.as_ref().filter(|report| {
            report
                .drive_letter
                .eq_ignore_ascii_case(&self.undelete_source_drive)
        })
    }

    /// The same capped projection feeds the scene, selection and dispatch.
    pub(crate) fn visible_undelete_entries(&self) -> impl Iterator<Item = &DeletedFileEntry> {
        self.undelete_entries_for_filter(self.undelete_filter)
    }

    pub(crate) fn undelete_entries_for_filter(
        &self,
        filter: UndeleteCategoryFilter,
    ) -> impl Iterator<Item = &DeletedFileEntry> {
        let mut seen: HashSet<&str> = HashSet::new();
        self.scoped_undelete_report()
            .into_iter()
            .flat_map(|report| report.files.iter())
            .filter(move |entry| {
                entry
                    .source_drive
                    .eq_ignore_ascii_case(&self.undelete_source_drive)
                    && entry.recoverability != Recoverability::Unrecoverable
                    && filter.matches(&entry.category)
            })
            .filter(move |&entry| seen.insert(entry.id.as_str()))
            .take(UNDELETE_VISIBLE_CAP)
    }

    // Test-only literal prior owned-ID iterator for matched measurements.
    #[cfg(test)]
    fn qa_undelete_owned_projection(
        &self,
        filter: UndeleteCategoryFilter,
    ) -> impl Iterator<Item = &DeletedFileEntry> {
        let mut seen = HashSet::new();
        self.scoped_undelete_report()
            .into_iter()
            .flat_map(|report| report.files.iter())
            .filter(move |entry| {
                entry
                    .source_drive
                    .eq_ignore_ascii_case(&self.undelete_source_drive)
                    && entry.recoverability != Recoverability::Unrecoverable
                    && filter.matches(&entry.category)
                    && seen.insert(entry.id.clone())
            })
            .take(UNDELETE_VISIBLE_CAP)
    }

    #[cfg(any(windows, test))]
    fn can_select_undelete(&self) -> bool {
        self.tab == ActiveTab::Undelete
            && self.undelete_subtab == UndeleteSubTab::Recovery
            && !self.undelete_busy()
    }

    #[cfg(any(windows, test))]
    pub(crate) fn set_undelete_filter(&mut self, filter: UndeleteCategoryFilter) {
        if self.undelete_filter != filter {
            self.undelete_filter = filter;
            self.selected_undelete_ids.clear();
            self.clear_undelete_preview();
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn toggle_undelete_entry(&mut self, id: String) {
        if !self.can_select_undelete() || !self.visible_undelete_entries().any(|file| file.id == id)
        {
            return;
        }
        if !self.selected_undelete_ids.remove(&id) {
            self.selected_undelete_ids.insert(id);
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn toggle_visible_undelete_entries(&mut self) {
        if !self.can_select_undelete() {
            return;
        }
        let ids: HashSet<_> = self
            .visible_undelete_entries()
            .map(|file| file.id.clone())
            .collect();
        if ids.is_subset(&self.selected_undelete_ids) {
            self.selected_undelete_ids.clear();
        } else {
            self.selected_undelete_ids = ids;
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn toggle_undelete_preview(&mut self, id: String) -> bool {
        if !self.can_select_undelete() {
            return false;
        }
        let Some(entry) = self.visible_undelete_entries().find(|file| file.id == id) else {
            return false;
        };
        let closing = self.undelete_preview_id.as_deref() == Some(id.as_str());
        let raw = if closing {
            None
        } else {
            entry
                .original_path
                .as_deref()
                .filter(|raw| RecoveryTextBinding::can_bind(raw))
                .map(str::to_owned)
        };
        self.clear_undelete_preview();
        if !closing {
            self.undelete_preview_id = Some(id.clone());
            if let (Some(raw), Some(revision)) = (raw, self.recovery_text_revision.checked_add(1)) {
                self.recovery_text_revision = revision;
                self.recovery_text_binding = Some(RecoveryTextBinding::new(id, raw, revision));
            }
        }
        true
    }

    #[cfg(any(windows, test))]
    pub(crate) fn undelete_entries_to_recover(&self) -> Vec<DeletedFileEntry> {
        if !self.can_select_undelete() {
            return Vec::new();
        }
        self.visible_undelete_entries()
            .filter(|entry| self.selected_undelete_ids.contains(&entry.id))
            .cloned()
            .collect()
    }

    #[cfg(any(windows, test))]
    pub(crate) fn set_undelete_destination(&mut self, path: String) {
        self.undelete_dest_dir = path;
        self.undelete_picker_notice = None;
    }

    #[cfg(any(windows, test))]
    pub(crate) fn apply_undelete_picker_result(
        &mut self,
        result: Result<Option<PathBuf>, std::io::ErrorKind>,
    ) {
        match result {
            Ok(Some(folder)) => {
                self.set_undelete_destination(folder.to_string_lossy().into_owned())
            }
            Ok(None) => {} // Cancellation is not a failed selection.
            Err(kind) => {
                self.undelete_picker_notice =
                    Some(if kind == std::io::ErrorKind::PermissionDenied {
                        "ويندوز منع الوصول. مجلد الحفظ ما اتغيّرش."
                    } else {
                        "تعذّر اختيار المجلد. مجلد الحفظ ما اتغيّرش."
                    });
            }
        }
    }

    pub fn set_undelete_source_drive(&mut self, drive: String) {
        self.replace_undelete_source(drive.clone());
        // Keep destination safely on another drive if currently pointing at the newly selected source.
        if self
            .undelete_dest_dir
            .chars()
            .next()
            .is_some_and(|c| c.to_ascii_uppercase().to_string() == drive.to_ascii_uppercase())
        {
            let other = default_non_c_drive(&self.drives, &drive);
            self.undelete_dest_dir = format!(r"{other}:\FaddaRecovered");
        }
    }

    /// Populated preview fixture strictly for `--render-preview --demo` visual QA captures.
    pub fn demo_preview(storage_root_display: String, is_elevated: bool) -> Self {
        let mut s = Self::new(storage_root_display, true, false, is_elevated);
        // Keep the populated Cleaner fixture usable by existing panel tests.
        s.tab = ActiveTab::Cleaner;
        s.drives = vec![
            NativeDriveInfo {
                letter: "C".into(),
                label: "Windows".into(),
                filesystem: "NTFS".into(),
                drive_type: "NVMe".into(),
                total_bytes: 240 * 1024 * 1024 * 1024,
                used_bytes: 214 * 1024 * 1024 * 1024,
                free_bytes: 26 * 1024 * 1024 * 1024,
                is_system_drive: true,
            },
            NativeDriveInfo {
                letter: "G".into(),
                label: "Data".into(),
                filesystem: "NTFS".into(),
                drive_type: "SSD".into(),
                total_bytes: 1000 * 1024 * 1024 * 1024,
                used_bytes: 340 * 1024 * 1024 * 1024,
                free_bytes: 660 * 1024 * 1024 * 1024,
                is_system_drive: false,
            },
        ];
        s.drives_loaded = true;
        s.drives_busy = false;
        s.cleaner_drive = "C".into();
        s.appmove_target_drive = "G".into();
        s.undelete_source_drive = "C".into();
        s.undelete_dest_dir = r"G:\FaddaRecovered".into();
        s.can_undo = true;
        s.transfer_loaded = true;
        // This row is only drawn by the offscreen demo; no archive is opened or created.
        s.backups.push(BackupArchiveSummary {
            archive_path: PathBuf::from(r"G:\FaddaData\backups\demo-backup.faddabak"),
            label: "نسخة تجريبية".into(),
            created_unix: 0,
            entry_count: 3,
            archive_bytes: 2 * 1024 * 1024,
        });

        let demo_items = vec![
            AnalyzedItem {
                path: PathBuf::from(
                    r"C:\Users\User\AppData\Local\Google\Chrome\User Data\Default\Cache\Cache_Data",
                ),
                size_bytes: 785 * 1024 * 1024,
                file_count: 4210,
                tier: VerdictTier::Safe,
                rule_id: Some("browser_chrome_cache".into()),
                owner_app: Some("Google Chrome".into()),
                reason_ar: "كاش متصفح Google Chrome — يُعاد بناؤه تلقائياً بدون التأثير على بياناتك"
                    .into(),
                reason_en: "Google Chrome cache".into(),
                ai: None,
                netref: Default::default(),
                selected: true,
            },
            AnalyzedItem {
                path: PathBuf::from(r"C:\Users\User\AppData\Local\Temp"),
                size_bytes: 540 * 1024 * 1024,
                file_count: 892,
                tier: VerdictTier::Safe,
                rule_id: Some("windows_user_temp".into()),
                owner_app: Some("Windows".into()),
                reason_ar: "ملفات ويندوز المؤقتة للمستخدم".into(),
                reason_en: "Windows user temp".into(),
                ai: None,
                netref: Default::default(),
                selected: true,
            },
            AnalyzedItem {
                path: PathBuf::from(r"C:\Users\User\AppData\Local\NVIDIA\DXCache"),
                size_bytes: 418 * 1024 * 1024,
                file_count: 156,
                tier: VerdictTier::Safe,
                rule_id: Some("gpu_shader_cache".into()),
                owner_app: Some("NVIDIA".into()),
                reason_ar: "كاش رسوميات DirectX (NVIDIA) — يُعاد إنشاؤه عند التشغيل".into(),
                reason_en: "NVIDIA DXCache".into(),
                ai: None,
                netref: Default::default(),
                selected: true,
            },
            AnalyzedItem {
                path: PathBuf::from(r"C:\Users\User\AppData\Roaming\Code\CachedData"),
                size_bytes: 210 * 1024 * 1024,
                file_count: 64,
                tier: VerdictTier::Safe,
                rule_id: Some("vscode_cached_data".into()),
                owner_app: Some("VS Code".into()),
                reason_ar: "ملفات كاش VS Code المؤقتة".into(),
                reason_en: "VS Code cache".into(),
                ai: None,
                netref: Default::default(),
                selected: true,
            },
        ];
        s.summary = Some(UiSummary::from_items(
            &demo_items,
            380,
            true,
            None,
            None,
            Some("فحص كامل لقرص NTFS عبر MFT/USN — تغطية 99.6%".into()),
        ));
        s.analyzed_items = demo_items;
        s.expanded_item_idx = Some(0);

        s.apps_loaded = true;
        s.apps = vec![
            DetectedApp {
                id: "vscode".into(),
                name: "Visual Studio Code".into(),
                publisher: "Microsoft".into(),
                version: "1.96".into(),
                category: "Development".into(),
                drive_letter: "C".into(),
                original_drive_letter: "C".into(),
                install_path: PathBuf::from(
                    r"C:\Users\User\AppData\Local\Programs\Microsoft VS Code",
                ),
                size_bytes: 1_240 * 1024 * 1024,
                size_origin: fadda_mover::AppSizeOrigin::ObservedFolder,
                file_count: 4920,
                is_movable: true,
                block_reason_ar: None,
                is_moved: false,
                moved_to_path: None,
                moved_at: None,
                junction_active: false,
                is_running: false,
                last_used_days: Some(2),
                usage_status: AppUsageStatus::Active,
                usage_source: "Prefetch".into(),
                uninstall_cmd: None,
                repair_cmd: None,
            },
            DetectedApp {
                id: "blender".into(),
                name: "Blender 4.2".into(),
                publisher: "Blender Foundation".into(),
                version: "4.2.1".into(),
                category: "Design".into(),
                drive_letter: "G".into(),
                original_drive_letter: "C".into(),
                install_path: PathBuf::from(r"C:\Program Files\Blender Foundation\Blender 4.2"),
                size_bytes: 980 * 1024 * 1024,
                size_origin: fadda_mover::AppSizeOrigin::MoveRecord,
                file_count: 2340,
                is_movable: false,
                block_reason_ar: None,
                is_moved: true,
                moved_to_path: Some(PathBuf::from(r"G:\FaddaApps\Blender 4.2")),
                moved_at: Some("2026-12-01".into()),
                junction_active: true,
                is_running: false,
                last_used_days: Some(135),
                usage_status: AppUsageStatus::UnusedRecommendRemove,
                usage_source: "BAM".into(),
                uninstall_cmd: None,
                repair_cmd: None,
            },
            DetectedApp {
                id: "obs".into(),
                name: "OBS Studio".into(),
                publisher: "OBS Project".into(),
                version: "30.2".into(),
                category: "Media".into(),
                drive_letter: "C".into(),
                original_drive_letter: "C".into(),
                install_path: PathBuf::from(r"C:\Program Files\obs-studio"),
                size_bytes: 465 * 1024 * 1024,
                size_origin: fadda_mover::AppSizeOrigin::ObservedFolder,
                file_count: 1120,
                is_movable: true,
                block_reason_ar: None,
                is_moved: false,
                moved_to_path: None,
                moved_at: None,
                junction_active: false,
                is_running: false,
                last_used_days: Some(62),
                usage_status: AppUsageStatus::RarelyUsed,
                usage_source: "UserAssist".into(),
                uninstall_cmd: None,
                repair_cmd: None,
            },
        ];
        s.all_apps = s.apps.clone();
        s.personal_folders = vec![
            PersonalFolderInfo {
                id: "downloads".into(),
                name_ar: "التنزيلات (Downloads)".into(),
                reg_value_name: "Downloads".into(),
                current_path: PathBuf::from(r"C:\Users\User\Downloads"),
                drive_letter: "C".into(),
                size_bytes: 6_400 * 1024 * 1024,
                file_count: 342,
                is_moved: false,
            },
            PersonalFolderInfo {
                id: "documents".into(),
                name_ar: "المستندات (Documents)".into(),
                reg_value_name: "Personal".into(),
                current_path: PathBuf::from(r"C:\Users\User\Documents"),
                drive_letter: "C".into(),
                size_bytes: 1_850 * 1024 * 1024,
                file_count: 615,
                is_moved: false,
            },
        ];

        let demo_note = "بيانات تجريبية للعرض؛ لم يُقرأ محتوى الملف.";
        let demo_files = vec![
            DeletedFileEntry {
                id: "mft-1042".into(),
                source_drive: "C".into(),
                mft_record: Some(1042),
                name: "Invoice_2026_Q4.pdf".into(),
                original_path: Some(r"C:\Users\User\Documents\Invoices\Invoice_2026_Q4.pdf".into()),
                extension: "pdf".into(),
                category: "Documents".into(),
                size_bytes: 2_450_000,
                modified_unix_secs: 1_764_500_000,
                scan_source: ScanSource::QuickMft,
                recoverability: Recoverability::Recoverable,
                total_clusters: 599,
                overwritten_clusters: 0,
                note_ar: demo_note.into(),
                payload: PayloadLocation::Missing,
            },
            DeletedFileEntry {
                id: "mft-1089".into(),
                source_drive: "C".into(),
                mft_record: Some(1089),
                name: "Family_Photo_014.jpg".into(),
                original_path: Some(r"C:\Users\User\Pictures\Family_Photo_014.jpg".into()),
                extension: "jpg".into(),
                category: "Images".into(),
                size_bytes: 5_120_000,
                modified_unix_secs: 1_764_490_000,
                scan_source: ScanSource::QuickMft,
                recoverability: Recoverability::Recoverable,
                total_clusters: 1250,
                overwritten_clusters: 0,
                note_ar: demo_note.into(),
                payload: PayloadLocation::Missing,
            },
            DeletedFileEntry {
                id: "mft-2211".into(),
                source_drive: "C".into(),
                mft_record: Some(2211),
                name: "Project_Backup.zip".into(),
                original_path: Some(r"C:\Users\User\Desktop\Project_Backup.zip".into()),
                extension: "zip".into(),
                category: "Archives".into(),
                size_bytes: 34_800_000,
                modified_unix_secs: 1_764_400_000,
                scan_source: ScanSource::QuickMft,
                recoverability: Recoverability::PartiallyOverwritten,
                total_clusters: 8496,
                overwritten_clusters: 420,
                note_ar: demo_note.into(),
                payload: PayloadLocation::Missing,
            },
        ];
        s.selected_undelete_ids.insert("mft-1042".into());
        s.undelete_report = Some(UndeleteScanReport {
            drive_letter: "C".into(),
            scan_source: ScanSource::QuickMft,
            elapsed_ms: 615,
            records_or_clusters_scanned: 148_200,
            recoverable_count: 2,
            partial_count: 1,
            unrecoverable_count: 4,
            files: demo_files,
            scope_note_ar: "نتائج تجريبية للعرض؛ لم يُفحص أي قرص.".into(),
        });
        s
    }
}

#[cfg(test)]
pub(crate) fn smart_selection_fixture_finding(id: &str, size_bytes: u64) -> SmartFinding {
    SmartFinding {
        id: id.into(),
        path: PathBuf::from(format!("synthetic-{id}")),
        name: id.into(),
        size_bytes,
        file_count: 1,
        age_days: 1,
        category: fadda_core::SmartFileCategory::OldInstaller,
        reason_ar: "مراجعة".into(),
        review_origin: fadda_core::SmartReviewOrigin::Unavailable,
        is_dir: false,
        selected: false,
    }
}

#[cfg(test)]
pub(crate) fn smart_selection_fixture(findings: Vec<SmartFinding>) -> AppState {
    let mut state = AppState::new("synthetic".into(), false, false, false);
    state.tab = ActiveTab::Cleaner;
    state.cleaner_subtab = CleanerSubTab::Smart;
    state.cleaner_drive = "G".into();
    state.drives = vec![archive_test_drive("G")];
    state.drives_loaded = true;
    state.drives_busy = false;
    let scan_id = state.begin_clean_scan();
    state.apply_event(WorkerEvent::Analyzed {
        drive: "G".into(),
        scan_id,
        summary: UiSummary::from_items(&[], 1, false, None, None, None),
        items: vec![],
        inventory: Some(DriveInventoryReport {
            drive_letter: "G".into(),
            file_candidate_coverage: fadda_core::FileCandidateCoverage::RecordedBounded {
                retained: findings.len(),
            },
            smart_findings: findings,
            ..Default::default()
        }),
        has_quarantine: false,
    });
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warm_unknown_tree_rejects_stale_candidate_row_and_count_on_root_and_reply() {
        use fadda_core::{FileCandidateCoverage, TreeNodeSummary};
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.cleaner_drive = "G".into();
        let row = |name: &str, is_dir| TreeNodeSummary {
            frn: if is_dir { 10 } else { 0 },
            parent_frn: 5,
            name: name.into(),
            full_path: PathBuf::from(name),
            size_bytes: 100,
            pct_of_drive: None,
            file_count: 1,
            is_dir,
            mtime_secs: 0,
        };
        let folders = vec![row("folder", true)];
        let stale = vec![row("folder", true), row("stale-file", false)];
        state.inventory = Some(DriveInventoryReport {
            drive_letter: "G".into(),
            file_candidate_coverage: FileCandidateCoverage::RequiresFullAnalysis,
            top_dirs: stale.clone(),
            top_dirs_tracked_count: Some(2),
            ..Default::default()
        });
        state.show_root_tree();
        assert_eq!(state.tree_nodes, folders);
        assert_eq!(state.tree_tracked_count, None);
        let WorkerCmd::TreeChildren { request_id, .. } = state.request_tree_children(10) else {
            unreachable!()
        };
        state.apply_event(WorkerEvent::TreeChildrenLoaded {
            request_id,
            projection: TreeChildrenProjection {
                rows: stale,
                tracked_count: Some(2),
            },
        });
        assert_eq!(state.tree_nodes, folders);
        assert_eq!(state.tree_tracked_count, None);
        assert!(!state.tree_loading);
    }

    #[test]
    fn paused_native_receive_refuses_queued_start_and_keeps_archive_worker_local() {
        const LEGACY_ERR: &str = "المسار موجود بالفعل (تفاصيل صناعية)";
        struct ArchiveOnly;
        impl DesktopGuiBackend for ArchiveOnly {
            fn list_drives(&mut self) -> Vec<NativeDriveInfo> {
                unreachable!()
            }
            fn storage_root_display(&self) -> String {
                unreachable!()
            }
            fn has_quarantine_items(&self) -> bool {
                unreachable!()
            }
            fn on_analyze(&mut self, _: &str) -> (UiSummary, Vec<AnalyzedItem>) {
                unreachable!()
            }
            fn on_delete_safe(&mut self, _: &CleanupSelection) -> ActionResult {
                unreachable!()
            }
            fn on_undo(&mut self) -> ActionResult {
                unreachable!()
            }
            fn settings(&mut self) -> &mut FaddaSettings {
                unreachable!()
            }
            fn discover_apps(&mut self, _: Option<&str>) -> Vec<DetectedApp> {
                unreachable!()
            }
            fn move_app(&mut self, _: &Path, _: &str, _: &str) -> Result<MoveOutcome, String> {
                unreachable!()
            }
            fn restore_app(&mut self, _: &str) -> Result<MoveOutcome, String> {
                unreachable!()
            }
            fn undelete_quick_scan(&mut self, _: &str) -> Result<UndeleteScanReport, String> {
                unreachable!()
            }
            fn undelete_deep_scan(&mut self, _: &str) -> Result<UndeleteScanReport, String> {
                unreachable!()
            }
            fn undelete_recover(
                &mut self,
                _: &DeletedFileEntry,
                _: &Path,
            ) -> Result<RecoveryOutcome, String> {
                unreachable!()
            }
            fn list_backups(&mut self) -> Vec<BackupArchiveSummary> {
                vec![BackupArchiveSummary {
                    archive_path: PathBuf::from("existing.faddabak"),
                    label: "Local archive fixture".into(),
                    created_unix: 1,
                    entry_count: 1,
                    archive_bytes: 128,
                }]
            }
            fn create_personal_backup(&mut self, target: &str) -> Result<BackupOutcome, String> {
                assert_eq!(target, "G");
                Ok(BackupOutcome {
                    archive_path: PathBuf::from("new.faddabak"),
                    files_processed: 1,
                    total_bytes: 4,
                    message_ar: "Local archive fixture".into(),
                })
            }
            fn restore_backup(
                &mut self,
                archive: &Path,
                target: &str,
            ) -> Result<BackupOutcome, String> {
                assert_eq!(archive, Path::new("existing.faddabak"));
                if target == "H" {
                    return Err(LEGACY_ERR.into());
                }
                assert_eq!(target, "G");
                Ok(BackupOutcome {
                    archive_path: PathBuf::from("actual-restore-folder"),
                    files_processed: 1,
                    total_bytes: 4,
                    message_ar: "Local restore fixture".into(),
                })
            }
        }

        // Commands reach the actual worker via an in-memory channel. The fake
        // backend has no filesystem or network implementation.
        fn fake_source_paths() -> ArchiveSourcePaths {
            [
                ArchiveSourcePathObservation::ResolvedPathOnly(r"D:\Synthetic\مستندات".into()),
                ArchiveSourcePathObservation::Unresolved(ArchiveSourcePathIssue::LookupFailed),
                ArchiveSourcePathObservation::ResolvedPathOnly(r"E:\Synthetic\صور".into()),
            ]
        }
        let (mock_tx, mock_rx) = spawn_worker_with(
            Box::new(ArchiveOnly),
            || {},
            false,
            |event, _, _, _, _, _| event,
            None,
            Some(fake_source_paths),
        );
        mock_tx
            .send(WorkerCmd::ReviewArchiveSourcePaths { request_id: 42 })
            .unwrap();
        assert!(matches!(
            mock_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap(),
            WorkerEvent::ArchiveSourcePathsReviewed { request_id: 42, rows }
                if rows == fake_source_paths()
        ));
        drop(mock_tx);

        let (tx, rx) = spawn_worker(Box::new(ArchiveOnly), || {});
        let next = || rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        tx.send(WorkerCmd::ReviewArchiveSourcePaths { request_id: 43 })
            .unwrap();
        assert!(matches!(
            next(),
            WorkerEvent::ArchiveSourcePathsReviewed { request_id: 43, rows }
                if rows == unresolved_rows(ArchiveSourcePathIssue::ProviderUnavailable)
        ));
        tx.send(WorkerCmd::StartLanReceive {
            pin: String::new(),
            target_drive: String::new(),
        })
        .unwrap();
        assert!(matches!(
            next(),
            WorkerEvent::LanReceiveDone(Err(message)) if message == LAN_RECEIVE_PAUSED_AR
        ));
        tx.send(WorkerCmd::LoadTransferHub).unwrap();
        assert!(matches!(
            next(),
            WorkerEvent::TransferHubLoaded { backups, keys }
                if backups.len() == 1 && keys.is_empty()
        ));
        tx.send(WorkerCmd::CreatePersonalBackup("G".into()))
            .unwrap();
        assert!(matches!(
            next(),
            WorkerEvent::BackupDone { result: Ok(out), .. }
                if out.archive_path == Path::new("new.faddabak")
        ));
        tx.send(WorkerCmd::RestoreBackup {
            archive_path: PathBuf::from("existing.faddabak"),
            target_drive: "G".into(),
        })
        .unwrap();
        assert!(matches!(
            next(),
            WorkerEvent::BackupRestored { outcome, .. }
                if outcome.archive_path == Path::new("actual-restore-folder")
        ));
        // The same legacy implementor can still return an unchanged String. The
        // worker must not infer a typed conflict from its wording.
        assert_eq!(
            ArchiveOnly
                .restore_backup(Path::new("existing.faddabak"), "H")
                .unwrap_err(),
            LEGACY_ERR,
        );
        let (legacy_error, prefix) = ArchiveOnly
            .restore_backup_with_write_prefix(Path::new("existing.faddabak"), "H")
            .unwrap_err()
            .into_parts();
        assert!(
            matches!(legacy_error, ArchiveRestoreError::Other(message) if message == LEGACY_ERR)
        );
        assert_eq!(prefix, None);
        tx.send(WorkerCmd::RestoreBackup {
            archive_path: PathBuf::from("existing.faddabak"),
            target_drive: "H".into(),
        })
        .unwrap();
        assert!(matches!(
            next(),
            WorkerEvent::BackupRestoreFailed {
                error: ArchiveRestoreError::Other(message), ..
            } if message == LEGACY_ERR
        ));
    }

    #[test]
    fn counted_archive_other_stop_projection_preserves_prior_count() {
        for (phase, expected_text) in [
            (
                ArchiveRestoreStopPhase::ChecksumMismatchBeforeLeaf,
                "بصمة الملف التالي ما اتطابقتش؛ ما حاولناش نكتبه.",
            ),
            (
                ArchiveRestoreStopPhase::WriteFailedAfterLeafOpened,
                "كتابة الملف الحالي فشلت؛ قد يكون جزء منه اتكتب ومش داخل العدّ.",
            ),
        ] {
            for (files_written, logical_bytes) in [(0, 0), (1, 0), (1, 7)] {
                let prefix = ArchiveRestoreWritePrefix {
                    files_written,
                    logical_bytes,
                };
                // Exercise only the projection used after admission of typed evidence.
                let outcome = counted_archive_other_stop(phase, prefix, "synthetic error".into());
                match outcome {
                    ArchiveOutcome::RestoreStopped {
                        status,
                        written_prefix,
                        _detail_ar,
                    } => {
                        assert_eq!(status.tone, StatusTone::Warning);
                        assert_eq!(status.text, expected_text);
                        assert_eq!(written_prefix, Some(prefix));
                        assert_eq!(_detail_ar, "synthetic error");
                    }
                    _ => panic!("counted prior writes must not become a success receipt"),
                }
            }
        }
    }

    #[test]
    fn archive_preleaf_receipt_keeps_prior_count_and_rejects_conflicting_evidence() {
        const DETAIL: &str = "التفاصيل الصناعية الأصلية";
        let mut state = AppState::new("synthetic-root".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        let directory = Path::new("synthetic-root").join("backups");
        let listed = || BackupArchiveSummary {
            archive_path: directory.join("listed.faddabak"),
            label: "نسخة صناعية".into(),
            created_unix: 1,
            entry_count: 1,
            archive_bytes: 9,
        };
        let failure = || WorkerEvent::BackupRestoreFailed {
            error: ArchiveRestoreError::Other(DETAIL.into()),
            backups: vec![listed()],
        };
        let observation = || BackupListObservation::Enumerated {
            directory: directory.clone(),
            accepted_rows: 1,
            nonmatching_entries: 0,
            iterator_errors: 0,
            unread_headers: 0,
            unsupported_versions: 0,
            rejected_headers: 0,
        };
        for (phase, expected) in [
            (
                ArchiveRestorePreLeafStopPhase::MemberInputRejectedBeforeLeaf,
                "تجهيز الملف التالي من النسخة ما اكتملش.\nما حاولناش نكتب بياناته.",
            ),
            (
                ArchiveRestorePreLeafStopPhase::ParentPreparationFailed,
                "تجهيز مجلدات الملف التالي وقف.\nقد تكون مجلدات اتعملت.\nما حاولناش نكتب بيانات الملف.",
            ),
            (
                ArchiveRestorePreLeafStopPhase::LeafOpenFailed,
                "فتح ملف الاستخراج الجديد ما نجحش.\nما بدأناش كتابة بياناته.\nوجود الملف مش متحقق.",
            ),
        ] {
            for (files_written, logical_bytes) in [(0, 0), (1, 0), (2, 19)] {
                let prefix = ArchiveRestoreWritePrefix { files_written, logical_bytes };
                state.apply_event(WorkerEvent::BackupDone {
                    result: Ok(BackupOutcome {
                        archive_path: PathBuf::from("synthetic-prior"),
                        files_processed: 1,
                        total_bytes: 5,
                        message_ar: "إيصال صناعي سابق".into(),
                    }),
                    backups: vec![listed()],
                });
                assert!(state.displayed_created_archive_path().is_some());
                state.transfer_subtab = TransferSubTab::LanTransfer;
                state.transfer_busy = true;
                state.apply_event_with_archive_receipt_projection(
                    failure(),
                    None,
                    None,
                    Some((phase, prefix)),
                    Some(observation()),
                );
                assert!(!state.transfer_busy);
                assert!(state.displayed_archive_written_prefix().is_none());
                state.transfer_subtab = TransferSubTab::BackupRestore;
                assert_eq!(state.displayed_archive_written_prefix(), Some(prefix));
                assert_eq!(state.displayed_transfer_status().unwrap().tone, StatusTone::Warning);
                assert_eq!(state.displayed_transfer_status().unwrap().text, expected);
                assert!(matches!(
                    state.transfer_archive_outcome.as_ref(),
                    Some(ArchiveOutcome::RestoreStopped {
                        _detail_ar,
                        written_prefix: Some(writes),
                        ..
                    }) if _detail_ar == DETAIL && *writes == prefix
                ));
                assert!(state.displayed_archive_restore().is_none());
                assert!(state.displayed_created_archive_path().is_none());
                assert!(state.displayed_archive_logical_bytes().is_none());
                assert_eq!(state.backups[0].archive_path, listed().archive_path);
                assert_eq!(
                    state.displayed_archive_list_visibility_caveat(),
                    Some("اتقرت ترويسات النسخ الظاهرة في القراءة دي.")
                );
                assert!(state.archive_reviewed_target().is_none());

                // The legacy reply must replace the previous typed receipt.
                state.apply_event(failure());
                assert_eq!(state.displayed_transfer_status().unwrap().text, DETAIL);
                assert_eq!(state.displayed_transfer_status().unwrap().tone, StatusTone::Error);
                assert!(state.displayed_archive_written_prefix().is_none());
            }
        }

        let prefix = ArchiveRestoreWritePrefix {
            files_written: 1,
            logical_bytes: 7,
        };
        let preleaf = Some((ArchiveRestorePreLeafStopPhase::LeafOpenFailed, prefix));
        // Evidence on an unrelated fabricated event must not attach to a
        // later legacy restore failure.
        state.apply_event_with_archive_receipt_projection(
            WorkerEvent::ArchiveSourcePathsReviewed {
                request_id: 99,
                rows: unresolved_rows(ArchiveSourcePathIssue::LookupFailed),
            },
            None,
            None,
            preleaf,
            None,
        );
        state.apply_event(failure());
        assert_eq!(state.displayed_transfer_status().unwrap().text, DETAIL);
        assert!(state.displayed_archive_written_prefix().is_none());
        state.apply_event_with_archive_receipt_projection(
            failure(),
            Some(prefix),
            None,
            preleaf,
            None,
        );
        assert_eq!(state.displayed_transfer_status().unwrap().text, DETAIL);
        assert!(state.displayed_archive_written_prefix().is_none());
        state.apply_event_with_archive_receipt_projection(
            WorkerEvent::BackupRestoreFailed {
                error: ArchiveRestoreError::DestinationOccupied(DETAIL.into()),
                backups: vec![],
            },
            Some(prefix),
            None,
            preleaf,
            None,
        );
        assert_eq!(
            state.displayed_transfer_status().unwrap().text,
            "الاستعادة وقفت: ملف موجود ما اتبدّلش.\nممكن تلاقي ملفات اتحفظت قبله."
        );
        assert!(state.displayed_archive_written_prefix().is_none());
    }

    #[test]
    fn archive_restore_failure_uses_typed_conflict_not_message_words() {
        const MESSAGE: &str = "تفاصيل اختبار صناعي";
        let mut state = AppState::new(String::new(), false, false, false);
        state.tab = ActiveTab::Transfer;
        // Give both variants exactly the same text to rule out wording-based classification.
        for (error, tone, expected) in [
            (
                ArchiveRestoreError::DestinationOccupied(MESSAGE.into()),
                StatusTone::Warning,
                "الاستعادة وقفت: ملف موجود ما اتبدّلش.\nممكن تلاقي ملفات اتحفظت قبله.",
            ),
            (
                ArchiveRestoreError::Other(MESSAGE.into()),
                StatusTone::Error,
                MESSAGE,
            ),
        ] {
            state.transfer_archive_logical_bytes = Some(9);
            state.transfer_busy = true;
            state.transfer_subtab = TransferSubTab::LanTransfer;
            state.apply_event(WorkerEvent::BackupRestoreFailed {
                error,
                backups: vec![],
            });
            assert!(state.displayed_transfer_status().is_none());
            state.transfer_subtab = TransferSubTab::BackupRestore;
            assert!(!state.transfer_busy);
            assert_eq!(state.displayed_transfer_status().unwrap().tone, tone);
            assert_eq!(state.displayed_transfer_status().unwrap().text, expected);
            if tone == StatusTone::Warning {
                assert!(matches!(
                    state.transfer_archive_outcome.as_ref(),
                    Some(ArchiveOutcome::RestoreStopped {
                        _detail_ar,
                        written_prefix: None,
                        ..
                    }) if _detail_ar == MESSAGE
                ));
            }
            assert!(state.displayed_archive_restore().is_none());
            assert_eq!(state.displayed_archive_logical_bytes(), None);
        }
    }

    #[test]
    fn archive_list_visibility_caveat_requires_current_settled_list_reply() {
        const EMPTY: &str = "رد القائمة وصل؛ مفيش نسخ ظاهرة.\nمش تأكيد إن المجلد فاضي أو مقروء.";
        const ROWS: &str = "لو نسختك مش ظاهرة،\nده مش دليل إن الملف مش موجود.";
        let mut st = AppState::new(r"G:\ReceiverFixture".into(), false, false, false);
        st.tab = ActiveTab::Transfer;
        assert!(st.displayed_archive_list_visibility_caveat().is_none());

        // A previous Create receipt is independent of the pending hub request.
        st.note_transfer_hub_send(true);
        st.apply_event(WorkerEvent::BackupDone {
            result: Ok(fadda_mover::BackupOutcome {
                archive_path: PathBuf::from(r"H:\Fixture\saved.faddabak"),
                files_processed: 1,
                total_bytes: 128,
                message_ar: "اتحفظت نسخة ملفات.".into(),
            }),
            backups: vec![],
        });
        assert!(st.displayed_created_archive_path().is_some());
        assert!(st.displayed_archive_list_visibility_caveat().is_none());
        st.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![],
            keys: vec![],
        });
        assert_eq!(st.displayed_archive_list_visibility_caveat(), Some(EMPTY));
        assert!(st.displayed_created_archive_path().is_some());

        st.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![fadda_mover::BackupArchiveSummary {
                archive_path: PathBuf::from(r"G:\ReceiverFixture\backups\listed.faddabak"),
                label: "نسخة تجريبية".into(),
                created_unix: 1,
                entry_count: 1,
                archive_bytes: 128,
            }],
            keys: vec![],
        });
        assert_eq!(st.displayed_archive_list_visibility_caveat(), Some(ROWS));
        st.drives_busy = true;
        assert!(!st.can_refresh_transfer_hub());
        assert_eq!(st.displayed_archive_list_visibility_caveat(), Some(ROWS));

        for request in [
            ArchiveListRequest::Pending,
            ArchiveListRequest::EnqueueRejected,
            ArchiveListRequest::ReplyLost,
        ] {
            st.archive_list_request = request;
            assert!(st.displayed_archive_list_visibility_caveat().is_none());
            assert_eq!(st.backups.len(), 1);
        }
        st.archive_list_request = ArchiveListRequest::Idle;
        st.archive_refresh_in_flight = true;
        assert!(st.displayed_archive_list_visibility_caveat().is_none());
        st.archive_refresh_in_flight = false;
        st.archive_refresh_notice = Some(StatusBanner {
            tone: StatusTone::Error,
            text: "التحديث ما اكتملش.".into(),
        });
        assert!(st.displayed_archive_list_visibility_caveat().is_none());
        st.archive_refresh_notice = None;
        st.transfer_busy = true;
        assert!(st.displayed_archive_list_visibility_caveat().is_none());
        st.transfer_busy = false;
        for other in [
            TransferSubTab::LanTransfer,
            TransferSubTab::DataRescue,
            TransferSubTab::ProductKeys,
        ] {
            st.transfer_subtab = other;
            assert!(st.displayed_archive_list_visibility_caveat().is_none());
        }
        st.transfer_subtab = TransferSubTab::BackupRestore;
        st.tab = ActiveTab::Home;
        assert!(st.displayed_archive_list_visibility_caveat().is_none());
        st.tab = ActiveTab::Transfer;
        st.archive_list_received = false;
        st.transfer_loaded = false;
        assert_eq!(st.backups.len(), 1);
        assert!(st.displayed_archive_list_visibility_caveat().is_none());
    }

    #[test]
    fn archive_header_label_warning_requires_same_settled_list_and_bounded_counts() {
        let mut state = AppState::new(r"G:\ReceiverFixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::BackupRestore;
        let directory = PathBuf::from(r"G:\ReceiverFixture\backups");
        let row = BackupArchiveSummary {
            archive_path: directory.join("synthetic.faddabak"),
            label: "�a".into(),
            created_unix: 1,
            entry_count: 2,
            archive_bytes: 128,
        };
        let reply = || WorkerEvent::TransferHubLoaded {
            backups: vec![row.clone()],
            keys: vec![],
        };
        let observation = BackupListObservation::Enumerated {
            directory: directory.clone(),
            accepted_rows: 1,
            nonmatching_entries: 0,
            iterator_errors: 0,
            unread_headers: 0,
            unsupported_versions: 0,
            rejected_headers: 0,
        };
        let expected = "أسماء ظهرت ببدائل في القراءة دي: 1.\nترميز الأسماء دي غير صالح.";
        state.apply_fabricated_archive_label_list_for_test(
            reply(),
            Some(observation.clone()),
            Some((1, 1)),
        );
        assert_eq!(
            state.displayed_archive_label_warning().as_deref(),
            Some(expected)
        );

        state.transfer_busy = true;
        assert!(state.displayed_archive_label_warning().is_none());
        state.transfer_busy = false;
        state.tab = ActiveTab::Overview;
        assert!(state.displayed_archive_label_warning().is_none());
        state.tab = ActiveTab::Transfer;
        state.archive_list_request = ArchiveListRequest::Pending;
        assert!(state.displayed_archive_label_warning().is_none());
        state.archive_list_request = ArchiveListRequest::Idle;
        assert_eq!(
            state.displayed_archive_label_warning().as_deref(),
            Some(expected)
        );
        state.backups.push(row.clone());
        assert!(state.displayed_archive_label_warning().is_none());

        for counts in [Some((2, 1)), Some((1, 2)), Some((1, 0)), None] {
            state.apply_fabricated_archive_label_list_for_test(
                reply(),
                Some(observation.clone()),
                counts,
            );
            assert!(state.displayed_archive_label_warning().is_none());
        }
        let mut wrong_directory = observation.clone();
        if let BackupListObservation::Enumerated { directory, .. } = &mut wrong_directory {
            *directory = PathBuf::from(r"Z:\OtherFixture\backups");
        }
        state.apply_fabricated_archive_label_list_for_test(
            reply(),
            Some(wrong_directory),
            Some((1, 1)),
        );
        assert!(state.displayed_archive_label_warning().is_none());
        state.apply_fabricated_archive_label_list_for_test(
            reply(),
            Some(BackupListObservation::UnknownLegacy),
            Some((1, 1)),
        );
        assert!(state.displayed_archive_label_warning().is_none());
        state.apply_fabricated_archive_label_list_for_test(
            WorkerEvent::TransferHubLoaded {
                backups: vec![],
                keys: vec![],
            },
            Some(BackupListObservation::DirectoryUnavailable {
                directory,
                kind: std::io::ErrorKind::PermissionDenied,
            }),
            Some((0, 0)),
        );
        assert!(state.displayed_archive_label_warning().is_none());

        state.apply_fabricated_archive_label_list_for_test(
            WorkerEvent::Drives(vec![]),
            Some(observation.clone()),
            Some((1, 1)),
        );
        assert!(state.displayed_archive_label_warning().is_none());
        state.apply_fabricated_archive_label_list_for_test(
            reply(),
            Some(observation),
            Some((1, 1)),
        );
        assert_eq!(
            state.displayed_archive_label_warning().as_deref(),
            Some(expected)
        );
        state.apply_event(reply());
        assert!(state.displayed_archive_label_warning().is_none());
    }

    #[test]
    fn created_archive_spelling_relation_requires_current_typed_list_and_never_infers_identity() {
        const SEEN: &str = "على الجهاز ده: نفس كتابة مسار النسخة المحفوظة ظهرت في القائمة الحالية. ده مش فحص للمحتوى.";
        const UNSEEN: &str = "على الجهاز ده: كتابة مسار النسخة المحفوظة مش ضمن الصفوف الظاهرة في القائمة الحالية. ده مش دليل إن الملف مش موجود.";
        let mut state = AppState::new(r"G:\Synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        let directory = Path::new(&state.storage_root_display).join("backups");
        let saved = directory.join("saved.faddabak");
        let row = |archive_path| BackupArchiveSummary {
            archive_path,
            label: "نسخة تجريبية".into(),
            created_unix: 1,
            entry_count: 1,
            archive_bytes: 128,
        };
        let exact = row(saved.clone());
        // The exact string differs; no case-folding or path normalization.
        let other = row(directory.join("SAVED.faddabak"));
        let create = |backups| WorkerEvent::BackupDone {
            result: Ok(BackupOutcome {
                archive_path: saved.clone(),
                files_processed: 1,
                total_bytes: 128,
                message_ar: "اتحفظت نسخة ملفات.".into(),
            }),
            backups,
        };
        let hub = |backups| WorkerEvent::TransferHubLoaded {
            backups,
            keys: vec![],
        };
        let observed = |accepted_rows, skips: [u64; 4]| BackupListObservation::Enumerated {
            directory: directory.clone(),
            accepted_rows,
            nonmatching_entries: 2,
            iterator_errors: skips[0],
            unread_headers: skips[1],
            unsupported_versions: skips[2],
            rejected_headers: skips[3],
        };
        let apply = |state: &mut AppState, event, observation| {
            state.apply_event_with_archive_list_observation(event, None, None, observation);
        };
        apply(
            &mut state,
            hub(vec![exact.clone()]),
            Some(observed(1, [0; 4])),
        );
        assert_eq!(state.displayed_created_archive_list_spelling(), None);
        apply(
            &mut state,
            create(vec![exact.clone()]),
            Some(observed(1, [0; 4])),
        );
        assert_eq!(state.displayed_created_archive_list_spelling(), Some(SEEN));
        // The next list is current, the Create receipt is historical.
        state.note_transfer_hub_send(true);
        assert_eq!(state.displayed_created_archive_list_spelling(), None);
        apply(
            &mut state,
            hub(vec![other.clone()]),
            Some(observed(1, [0; 4])),
        );
        assert_eq!(
            state.displayed_created_archive_path(),
            Some(saved.as_path())
        );
        assert_eq!(
            state.displayed_created_archive_list_spelling(),
            Some(UNSEEN)
        );
        apply(&mut state, hub(vec![]), Some(observed(0, [0; 4])));
        assert_eq!(
            state.displayed_created_archive_list_spelling(),
            Some(UNSEEN)
        );

        for skip in 0..4 {
            let mut skips = [0; 4];
            skips[skip] = 1;
            apply(
                &mut state,
                hub(vec![other.clone()]),
                Some(observed(1, skips)),
            );
            assert_eq!(state.displayed_created_archive_list_spelling(), None);
            apply(
                &mut state,
                hub(vec![exact.clone()]),
                Some(observed(1, skips)),
            );
            assert_eq!(state.displayed_created_archive_list_spelling(), Some(SEEN));
        }
        apply(
            &mut state,
            hub(vec![]),
            Some(BackupListObservation::DirectoryUnavailable {
                directory: directory.clone(),
                kind: std::io::ErrorKind::PermissionDenied,
            }),
        );
        assert_eq!(state.displayed_created_archive_list_spelling(), None);
        apply(&mut state, hub(vec![exact.clone()]), None);
        assert_eq!(state.displayed_created_archive_list_spelling(), None);
        apply(
            &mut state,
            hub(vec![other.clone()]),
            Some(observed(2, [0; 4])),
        );
        assert_eq!(state.displayed_created_archive_list_spelling(), None);
        state.storage_root_display = r"H:\OtherSynthetic".into();
        apply(
            &mut state,
            hub(vec![exact.clone()]),
            Some(observed(1, [0; 4])),
        );
        assert_eq!(state.displayed_created_archive_list_spelling(), None);
        state.storage_root_display = r"G:\Synthetic".into();
        apply(
            &mut state,
            hub(vec![exact.clone()]),
            Some(observed(1, [0; 4])),
        );
        assert_eq!(state.displayed_created_archive_list_spelling(), Some(SEEN));
        state.transfer_busy = true;
        assert_eq!(state.displayed_created_archive_list_spelling(), None);
        state.transfer_busy = false;
        state.transfer_subtab = TransferSubTab::LanTransfer;
        assert_eq!(state.displayed_created_archive_list_spelling(), None);
        state.transfer_subtab = TransferSubTab::BackupRestore;
        state.tab = ActiveTab::Home;
        assert_eq!(state.displayed_created_archive_list_spelling(), None);
        state.tab = ActiveTab::Transfer;
        apply(
            &mut state,
            WorkerEvent::BackupDone {
                result: Err("فشل صناعي".into()),
                backups: vec![exact],
            },
            Some(observed(1, [0; 4])),
        );
        assert_eq!(state.displayed_created_archive_list_spelling(), None);

        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStringExt;
            let mut units: Vec<u16> = r"G:\Synthetic\backups\".encode_utf16().collect();
            units.push(0xd800);
            units.extend(".faddabak".encode_utf16());
            let invalid = PathBuf::from(std::ffi::OsString::from_wide(&units));
            apply(
                &mut state,
                WorkerEvent::BackupDone {
                    result: Ok(BackupOutcome {
                        archive_path: invalid.clone(),
                        files_processed: 1,
                        total_bytes: 128,
                        message_ar: "اتحفظت نسخة ملفات.".into(),
                    }),
                    backups: vec![row(invalid)],
                },
                Some(observed(1, [0; 4])),
            );
            assert_eq!(state.displayed_created_archive_list_spelling(), None);
        }
    }

    #[test]
    fn archive_list_observation_is_coupled_to_current_rows_and_preserves_legacy_unknown() {
        use std::io::ErrorKind;
        const LEGACY: &str = "رد القائمة وصل؛ مفيش نسخ ظاهرة.\nمش تأكيد إن المجلد فاضي أو مقروء.";
        const PARTIAL: &str = "القائمة ما اكتملتش في القراءة دي.";
        let mut state = AppState::new("synthetic-root".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        let directory = Path::new("synthetic-root").join("backups");
        let row = || BackupArchiveSummary {
            archive_path: directory.join("listed.faddabak"),
            label: "نسخة صناعية".into(),
            created_unix: 1,
            entry_count: 2,
            archive_bytes: 123,
        };
        let observed = |rows, nonmatching, iter, unread, unsupported, rejected| {
            BackupListObservation::Enumerated {
                directory: directory.clone(),
                accepted_rows: rows,
                nonmatching_entries: nonmatching,
                iterator_errors: iter,
                unread_headers: unread,
                unsupported_versions: unsupported,
                rejected_headers: rejected,
            }
        };
        let apply_hub = |state: &mut AppState, backups, observation| {
            state.apply_event_with_archive_list_observation(
                WorkerEvent::TransferHubLoaded {
                    backups,
                    keys: vec![],
                },
                None,
                None,
                Some(observation),
            );
        };
        assert!(state.displayed_archive_list_visibility_caveat().is_none());
        for kind in [ErrorKind::NotFound, ErrorKind::PermissionDenied] {
            apply_hub(
                &mut state,
                vec![],
                BackupListObservation::DirectoryUnavailable {
                    directory: directory.clone(),
                    kind,
                },
            );
            let lines = state.displayed_archive_list_visibility_lines();
            assert_eq!(lines[0], Some("مجلد البحث ما اتفتحش في المحاولة دي."));
            assert!(lines[1].unwrap().contains(if kind == ErrorKind::NotFound {
                "المسار غير موجود"
            } else {
                "الصلاحية مرفوضة"
            }));
        }
        apply_hub(&mut state, vec![], observed(0, 0, 0, 0, 0, 0));
        assert_eq!(
            state.displayed_archive_list_visibility_caveat(),
            Some("المجلد ما رجّعش مدخلات في القراءة دي.")
        );
        apply_hub(&mut state, vec![], observed(0, 3, 0, 0, 0, 0));
        assert_eq!(
            state.displayed_archive_list_visibility_caveat(),
            Some("ما ظهرش ملف بامتداد faddabak في القراءة دي.")
        );

        for (obs, detail) in [
            (observed(0, 0, 1, 0, 0, 0), "في مدخلات بالمجلد ما اتقرتش."),
            (observed(0, 0, 0, 1, 0, 0), "في ترويسات ملفات ما اتقرتش."),
            (observed(0, 0, 0, 0, 1, 0), "في ترويسات بإصدار غير مدعوم."),
            (observed(0, 0, 0, 0, 0, 1), "في ترويسات ما اتقبلتش."),
        ] {
            apply_hub(&mut state, vec![], obs);
            let lines = state.displayed_archive_list_visibility_lines();
            assert_eq!(lines[0], Some(PARTIAL));
            assert_eq!(lines[1], Some(detail));
            assert_eq!(lines[3], None);
        }
        apply_hub(&mut state, vec![row()], observed(1, 4, 1, 2, 3, 4));
        let lines = state.displayed_archive_list_visibility_lines();
        assert_eq!(lines.iter().flatten().count(), 6);
        assert_eq!(lines[0], Some(PARTIAL));
        assert_eq!(state.backups[0].archive_path, row().archive_path);
        assert!(state.archive_list_detail_generation(0).is_some());
        assert!(state.archive_reviewed_target().is_none());

        // An unrelated event cannot transplant list evidence.
        state.apply_event_with_archive_list_observation(
            WorkerEvent::ArchiveSourcePathsReviewed {
                request_id: 99,
                rows: unresolved_rows(ArchiveSourcePathIssue::LookupFailed),
            },
            None,
            None,
            Some(observed(0, 0, 0, 0, 0, 0)),
        );
        assert_eq!(state.displayed_archive_list_visibility_lines(), lines);
        let outcome = || BackupOutcome {
            archive_path: PathBuf::from("synthetic-receipt"),
            files_processed: 1,
            total_bytes: 77,
            message_ar: "إيصال صناعي".into(),
        };
        for (index, event) in [
            WorkerEvent::BackupDone {
                result: Ok(outcome()),
                backups: vec![row()],
            },
            WorkerEvent::BackupRestored {
                outcome: outcome(),
                backups: vec![row()],
            },
            WorkerEvent::BackupRestoreFailed {
                error: ArchiveRestoreError::Other("رفض صناعي".into()),
                backups: vec![row()],
            },
        ]
        .into_iter()
        .enumerate()
        {
            state.apply_event_with_archive_list_observation(
                event,
                None,
                None,
                Some(observed(1, 0, 0, 0, 0, 0)),
            );
            assert_eq!(
                state.displayed_archive_list_visibility_caveat(),
                Some("اتقرت ترويسات النسخ الظاهرة في القراءة دي.")
            );
            assert!(state.archive_reviewed_target().is_none());
            match index {
                0 => {
                    assert_eq!(
                        state.displayed_created_archive_path(),
                        Some(Path::new("synthetic-receipt"))
                    );
                    assert_eq!(state.displayed_archive_logical_bytes(), Some(77));
                }
                1 => {
                    assert_eq!(
                        state.displayed_archive_restore().unwrap().destination,
                        PathBuf::from("synthetic-receipt")
                    );
                    assert_eq!(state.displayed_archive_logical_bytes(), Some(77));
                }
                _ => assert!(state.displayed_archive_logical_bytes().is_none()),
            }
        }
        let receipt_bytes = state.displayed_archive_logical_bytes();
        state.note_transfer_hub_send(true);
        state.apply_event_with_archive_list_observation(
            WorkerEvent::BackupDone {
                result: Err("تجربة رفض".into()),
                backups: vec![],
            },
            None,
            None,
            Some(observed(0, 0, 0, 0, 0, 0)),
        );
        assert!(state.displayed_archive_list_visibility_caveat().is_none());
        assert!(state.note_transfer_hub_disconnect());
        assert!(state.displayed_archive_list_visibility_caveat().is_none());

        apply_hub(&mut state, vec![], observed(0, 0, 0, 0, 0, 0));
        state.transfer_busy = true;
        assert!(state.displayed_archive_list_visibility_caveat().is_none());
        state.transfer_busy = false;
        state.set_navigation_view(ActiveTab::Cleaner, TransferSubTab::BackupRestore);
        assert!(state.displayed_archive_list_visibility_caveat().is_none());
        state.set_navigation_view(ActiveTab::Transfer, TransferSubTab::BackupRestore);
        assert!(state.displayed_archive_list_visibility_caveat().is_some());
        assert_eq!(state.displayed_archive_logical_bytes(), receipt_bytes);

        // Count and displayed-directory inconsistencies fail closed to the
        // generic legacy explanation, never to an observed-empty assertion.
        apply_hub(&mut state, vec![], observed(1, 0, 0, 0, 0, 0));
        assert_eq!(
            state.displayed_archive_list_visibility_caveat(),
            Some(LEGACY)
        );
        apply_hub(&mut state, vec![], observed(0, 0, 0, 0, 0, 0));
        state.storage_root_display = "different-synthetic-root".into();
        assert_eq!(
            state.displayed_archive_list_visibility_caveat(),
            Some(LEGACY)
        );
        state.storage_root_display = "synthetic-root".into();
        assert_ne!(
            state.displayed_archive_list_visibility_caveat(),
            Some(LEGACY)
        );
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![],
            keys: vec![],
        });
        assert_eq!(
            state.displayed_archive_list_visibility_caveat(),
            Some(LEGACY)
        );
        state.note_transfer_hub_send(false);
        assert!(state.displayed_archive_list_visibility_caveat().is_none());
    }

    #[test]
    fn legacy_archive_list_worker_observation_calls_rows_backend_once_per_request() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        struct LegacyList(Arc<AtomicUsize>);
        impl DesktopGuiBackend for LegacyList {
            fn list_drives(&mut self) -> Vec<NativeDriveInfo> {
                unreachable!()
            }
            fn storage_root_display(&self) -> String {
                unreachable!()
            }
            fn has_quarantine_items(&self) -> bool {
                unreachable!()
            }
            fn on_analyze(&mut self, _: &str) -> (UiSummary, Vec<AnalyzedItem>) {
                unreachable!()
            }
            fn on_delete_safe(&mut self, _: &CleanupSelection) -> ActionResult {
                unreachable!()
            }
            fn on_undo(&mut self) -> ActionResult {
                unreachable!()
            }
            fn settings(&mut self) -> &mut FaddaSettings {
                unreachable!()
            }
            fn discover_apps(&mut self, _: Option<&str>) -> Vec<DetectedApp> {
                unreachable!()
            }
            fn move_app(&mut self, _: &Path, _: &str, _: &str) -> Result<MoveOutcome, String> {
                unreachable!()
            }
            fn restore_app(&mut self, _: &str) -> Result<MoveOutcome, String> {
                unreachable!()
            }
            fn undelete_quick_scan(&mut self, _: &str) -> Result<UndeleteScanReport, String> {
                unreachable!()
            }
            fn undelete_deep_scan(&mut self, _: &str) -> Result<UndeleteScanReport, String> {
                unreachable!()
            }
            fn undelete_recover(
                &mut self,
                _: &DeletedFileEntry,
                _: &Path,
            ) -> Result<RecoveryOutcome, String> {
                unreachable!()
            }
            fn list_backups(&mut self) -> Vec<BackupArchiveSummary> {
                self.0.fetch_add(1, Ordering::SeqCst);
                vec![]
            }
        }
        let calls = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = spawn_worker_with(
            Box::new(LegacyList(calls.clone())),
            || {},
            false,
            |event, _, _, _, observation, labels| (event, observation, labels),
            None,
            None,
        );
        tx.send(WorkerCmd::LoadTransferHub).unwrap();
        let (event, observation, labels) =
            rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert!(
            matches!(event, WorkerEvent::TransferHubLoaded { backups, keys } if backups.is_empty() && keys.is_empty())
        );
        assert_eq!(observation, Some(BackupListObservation::UnknownLegacy));
        assert!(labels.is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let (tx, rx) = spawn_worker(Box::new(LegacyList(calls.clone())), || {});
        tx.send(WorkerCmd::LoadTransferHub).unwrap();
        assert!(
            matches!(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), WorkerEvent::TransferHubLoaded { backups, keys } if backups.is_empty() && keys.is_empty())
        );
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn archive_list_detail_requires_current_receipt_and_retires_all_old_tokens() {
        let make_row = |n: u64| BackupArchiveSummary {
            archive_path: PathBuf::from(format!(r"G:\Receiver\backups\{n}.faddabak")),
            label: "اسم متكرر".into(),
            created_unix: n,
            entry_count: n + 1,
            archive_bytes: n + 100,
        };
        let mut state = AppState::new(r"G:\Receiver".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_loaded = true;
        state.backups = vec![make_row(1)];
        assert!(state.archive_list_detail_generation(0).is_none());
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![make_row(1)],
            keys: vec![],
        });
        assert!(state.archive_list_detail_generation(1).is_none());
        let first = state.archive_list_detail_generation(0).unwrap();
        assert!(state.archive_list_detail_action(first, 0, true));
        assert_eq!(
            state
                .displayed_archive_list_detail()
                .unwrap()
                .2
                .archive_bytes,
            101
        );
        assert!(state.archive_reviewed_target().is_none());
        assert!(state.displayed_archive_logical_bytes().is_none());
        assert!(!state.archive_list_detail_action(first, 0, true));
        assert!(state.archive_list_detail_action(first, 0, false));
        assert!(state.displayed_archive_list_detail().is_none());
        assert!(state.archive_list_detail_action(first, 0, true));

        // Public synthetic fixtures can replace a row in place. The snapshot
        // check never lets that old visible detail follow new metadata.
        state.backups[0].archive_bytes += 1;
        assert!(state.displayed_archive_list_detail().is_none());
        assert!(!state.archive_list_detail_action(first, 0, true));
        assert!(!state.archive_list_detail_action(first, 0, false));

        let outcome = || BackupOutcome {
            archive_path: PathBuf::from(r"H:\Synthetic\receipt.faddabak"),
            files_processed: 1,
            total_bytes: 5,
            message_ar: "إيصال صناعي".into(),
        };
        let events = [
            WorkerEvent::TransferHubLoaded {
                backups: vec![make_row(2)],
                keys: vec![],
            },
            WorkerEvent::BackupDone {
                result: Ok(outcome()),
                backups: vec![make_row(3)],
            },
            WorkerEvent::BackupRestored {
                outcome: outcome(),
                backups: vec![make_row(4)],
            },
            WorkerEvent::BackupRestoreFailed {
                error: ArchiveRestoreError::Other("رفض صناعي".into()),
                backups: vec![make_row(5)],
            },
        ];
        let mut old = first;
        for (i, event) in events.into_iter().enumerate() {
            state.apply_event(event);
            assert!(state.displayed_archive_list_detail().is_none());
            assert!(!state.archive_list_detail_action(old, 0, true));
            assert!(!state.archive_list_detail_action(old, 0, false));
            let fresh = state.archive_list_detail_generation(0).unwrap();
            assert_ne!(fresh, old);
            let prior_bytes = state.displayed_archive_logical_bytes();
            assert!(state.archive_list_detail_action(fresh, 0, true));
            assert_eq!(
                state
                    .displayed_archive_list_detail()
                    .unwrap()
                    .2
                    .archive_bytes,
                i as u64 + 102
            );
            assert_eq!(state.displayed_archive_logical_bytes(), prior_bytes);
            assert!(state.archive_reviewed_target().is_none());
            old = fresh;
        }
        state.set_navigation_view(ActiveTab::Cleaner, TransferSubTab::BackupRestore);
        assert!(state.displayed_archive_list_detail().is_none());
        assert!(!state.archive_list_detail_action(old, 0, true));
        state.set_navigation_view(ActiveTab::Transfer, TransferSubTab::BackupRestore);
        assert!(!state.archive_list_detail_action(old, 0, true));
        let fresh = state.archive_list_detail_generation(0).unwrap();
        assert_ne!(fresh, old);
        assert!(state.archive_list_detail_action(fresh, 0, true));
        state.note_transfer_hub_send(true);
        assert!(state.displayed_archive_list_detail().is_none());
        assert!(state.archive_list_detail_generation(0).is_none());
        assert!(state.note_transfer_hub_disconnect());
        assert!(state.archive_list_detail_generation(0).is_none());
        state.note_transfer_hub_send(false);
        assert!(state.archive_list_detail_generation(0).is_none());
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![make_row(6)],
            keys: vec![],
        });
        assert!(!state.archive_list_detail_action(fresh, 0, true));
        state.fail_archive_refresh();
        assert!(state.archive_list_detail_generation(0).is_none());
        state.archive_list_detail_epoch = Some(u64::MAX);
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![make_row(7)],
            keys: vec![],
        });
        assert!(state.archive_list_detail_epoch.is_none());
        assert!(state.archive_list_detail_generation(0).is_none());
    }

    #[test]
    fn explicit_archive_refresh_holds_writes_until_inventory_and_list_replies() {
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_loaded = true;
        let (tx, rx) = mpsc::channel();
        let c = archive_test_drive("C");
        let g = archive_test_drive("G");
        let h = archive_test_drive("H");
        let archive = PathBuf::from("synthetic.faddabak");
        state.apply_drives(vec![c.clone(), g, h.clone()], false);
        state.confirm_archive_destination("G");

        state.request_transfer_hub_refresh(&tx);
        assert!(matches!(rx.try_recv(), Ok(WorkerCmd::RefreshDrives)));
        assert!(matches!(rx.try_recv(), Ok(WorkerCmd::LoadTransferHub)));
        assert!(state.archive_refresh_pending() && state.drives_busy && state.transfer_busy);
        assert!(!state.can_refresh_transfer_hub());
        state.request_transfer_hub_refresh(&tx);
        state.request_archive_operation(&tx, None, "G");
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));

        state.apply_event(WorkerEvent::Drives(vec![c, h]));
        assert!(!state.drives_busy && state.transfer_busy && state.archive_refresh_pending());
        state.request_archive_operation(&tx, Some(archive.clone()), "G");
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![],
            keys: vec![],
        });
        assert!(!state.archive_refresh_pending() && state.can_refresh_transfer_hub());
        assert_eq!(state.archive_reviewed_target(), None);
        assert_eq!(state.archive_suggested_target(), Some("H"));
        state.request_archive_operation(&tx, Some(archive), "H");
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));

        state.transfer_subtab = TransferSubTab::DataRescue;
        state.request_transfer_hub_refresh(&tx);
        assert!(matches!(rx.try_recv(), Ok(WorkerCmd::LoadTransferHub)));
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        assert!(!state.drives_busy && !state.archive_refresh_pending());
    }

    #[test]
    fn archive_refresh_disconnect_does_not_reenable_a_stale_target() {
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("G")],
            false,
        );
        state.confirm_archive_destination("G");
        let previous = PathBuf::from("synthetic-saved.faddabak");
        state.apply_event(WorkerEvent::BackupDone {
            result: Ok(BackupOutcome {
                archive_path: previous.clone(),
                files_processed: 1,
                total_bytes: 19,
                message_ar: "اتحفظت نسخة تجريبية.".into(),
            }),
            backups: vec![],
        });
        let assert_separate_receipts = |state: &AppState| {
            use crate::layout::{build_scene, DrawCmd};

            let error = state.displayed_archive_refresh_notice().unwrap();
            assert_eq!(error.tone, StatusTone::Error);
            let success = state.displayed_transfer_status().unwrap();
            assert_eq!(success.tone, StatusTone::Success);
            assert_eq!(
                state.displayed_created_archive_path(),
                Some(previous.as_path())
            );
            assert_eq!(state.displayed_archive_logical_bytes(), Some(19));
            let scene = build_scene(state, 640.0, 460.0, None, None);
            for expected in [
                error.text.as_str(),
                success.text.as_str(),
                "synthetic-saved.faddabak",
            ] {
                assert_eq!(
                    scene
                        .cmds
                        .iter()
                        .filter(|cmd| {
                            matches!(cmd, DrawCmd::Text { text, .. } if text == expected)
                        })
                        .count(),
                    1,
                    "{expected}"
                );
            }
        };
        let (closed, receiver) = mpsc::channel();
        drop(receiver);
        state.request_transfer_hub_refresh(&closed);
        assert!(!state.drives_busy && !state.transfer_busy && !state.archive_refresh_pending());
        assert_separate_receipts(&state);
        assert_eq!(state.archive_suggested_target(), None);
        state.confirm_archive_destination("G");
        assert_eq!(state.archive_reviewed_target(), None);

        let (tx, rx) = mpsc::channel();
        state.request_transfer_hub_refresh(&tx);
        assert!(state.handle_archive_refresh_disconnect());
        assert!(!state.handle_archive_refresh_disconnect());
        assert!(!state.drives_busy && !state.transfer_busy && !state.archive_refresh_pending());
        assert_separate_receipts(&state);
        state.request_archive_operation(&tx, None, "G");
        assert!(matches!(rx.try_recv(), Ok(WorkerCmd::RefreshDrives)));
        assert!(matches!(rx.try_recv(), Ok(WorkerCmd::LoadTransferHub)));
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
    }

    #[test]
    fn archive_destination_issue_distinguishes_shared_choice_from_inventory_and_no_letter() {
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::BackupRestore;
        assert_eq!(
            state.archive_destination_issue(),
            Some(ArchiveDestinationIssue::InventoryNotReady)
        );
        state.appmove_target_drive = "C".into();
        let inventory = || vec![archive_test_drive("C"), archive_test_drive("H")];
        state.apply_drives(inventory(), false);
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![BackupArchiveSummary {
                archive_path: PathBuf::from("synthetic.faddabak"),
                label: "نسخة تجريبية".into(),
                created_unix: 1,
                entry_count: 1,
                archive_bytes: 128,
            }],
            keys: vec![],
        });
        let shared = "اختيارك الحالي مش صالح. في حرف تاني ظاهر؛ غيّره في البرامج والمجلدات.";
        assert_eq!(
            state.archive_destination_issue(),
            Some(ArchiveDestinationIssue::SharedChoiceInvalid)
        );
        assert_eq!(state.archive_list_guidance(), shared);
        assert!(state.archive_suggested_target().is_none());
        assert!(state.archive_reviewed_target().is_none());

        // Refreshing the same invented inventory retains the shared letter.
        state.apply_drives(inventory(), false);
        assert_eq!(state.appmove_target_drive, "C");
        assert_eq!(state.archive_list_guidance(), shared);
        assert!(state.archive_suggested_target().is_none());
        assert!(state.archive_reviewed_target().is_none());

        state.drives_busy = true;
        assert_eq!(
            state.archive_destination_issue(),
            Some(ArchiveDestinationIssue::InventoryNotReady)
        );
        state.drives_busy = false;
        state.archive_refresh_notice = Some(StatusBanner {
            tone: StatusTone::Error,
            text: "تحديث تجريبي ناقص".into(),
        });
        assert_eq!(
            state.archive_destination_issue(),
            Some(ArchiveDestinationIssue::InventoryStale)
        );
        state.archive_refresh_notice = None;
        state.apply_drives(vec![archive_test_drive("C")], false);
        assert_eq!(
            state.archive_destination_issue(),
            Some(ArchiveDestinationIssue::NoListedLetter)
        );
        assert_eq!(
            state.archive_list_guidance(),
            "مفيش حرف قرص ظاهر للاعتماد من القائمة. حدّث الأقراص."
        );

        // A different shared choice is a suggestion, never approval.
        state.apply_drives(inventory(), false);
        state.appmove_target_drive = "H".into();
        assert!(state.archive_destination_issue().is_none());
        assert_eq!(state.archive_suggested_target(), Some("H"));
        assert!(state.archive_reviewed_target().is_none());
        state.confirm_archive_destination("H");
        assert_eq!(state.archive_reviewed_target(), Some("H"));
        assert!(state.archive_destination_issue().is_none());
    }

    #[test]
    fn archive_source_path_review_rejects_stale_request_and_never_approves_create() {
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Home;
        let (tx, rx) = mpsc::channel();
        let rows = [
            ArchiveSourcePathObservation::ResolvedPathOnly(format!(
                r"D:\Synthetic\{}مستندات",
                "nested\\".repeat(20)
            )),
            ArchiveSourcePathObservation::Unresolved(ArchiveSourcePathIssue::LookupFailed),
            ArchiveSourcePathObservation::ResolvedPathOnly(r"E:\Synthetic\صور".into()),
        ];
        state.request_archive_source_paths(&tx);
        assert!(!state.archive_source_review_started());
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        state.set_navigation_view(ActiveTab::Transfer, TransferSubTab::BackupRestore);
        state.transfer_busy = true;
        state.request_archive_source_paths(&tx);
        assert!(!state.archive_source_review_started());
        state.transfer_busy = false;
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("G")],
            false,
        );
        state.request_archive_source_paths(&tx);
        let Ok(WorkerCmd::ReviewArchiveSourcePaths { request_id: first }) = rx.try_recv() else {
            panic!("review should enqueue only the read-only command");
        };
        assert!(state.archive_source_review_pending());
        assert!(!state.can_request_archive_source_paths());
        state.request_archive_source_paths(&tx);
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        state.apply_event(WorkerEvent::ArchiveSourcePathsReviewed {
            request_id: first + 1,
            rows: rows.clone(),
        });
        assert!(state.archive_source_review_pending());
        assert!(state.archive_source_path_rows().is_none());
        state.apply_event(WorkerEvent::ArchiveSourcePathsReviewed {
            request_id: first,
            rows: rows.clone(),
        });
        assert_eq!(state.archive_source_path_rows(), Some(&rows));
        assert!(!state.archive_source_review_pending());
        assert_eq!(state.archive_reviewed_target(), None);
        state.request_archive_operation(&tx, None, "G");
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));

        assert!(state.archive_path_reader_action(
            first,
            ArchivePathRow::Documents,
            None,
            ArchivePathCommand::Open
        ));
        assert!(state.archive_path_viewer().is_some());
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        state.request_archive_source_paths(&tx);
        assert!(state.archive_path_viewer().is_none());
        assert!(!state.archive_path_reader_action(
            first,
            ArchivePathRow::Documents,
            Some(0),
            ArchivePathCommand::Close
        ));
        let Ok(WorkerCmd::ReviewArchiveSourcePaths { request_id: second }) = rx.try_recv() else {
            panic!("refresh should enqueue only the read-only command");
        };
        assert!(second > first && state.archive_source_path_rows().is_none());
        state.set_navigation_view(ActiveTab::Transfer, TransferSubTab::LanTransfer);
        state.apply_event(WorkerEvent::ArchiveSourcePathsReviewed {
            request_id: second,
            rows: rows.clone(),
        });
        assert!(!state.archive_source_review_started());
        state.set_navigation_view(ActiveTab::Transfer, TransferSubTab::BackupRestore);
        state.request_archive_source_paths(&tx);
        let Ok(WorkerCmd::ReviewArchiveSourcePaths { request_id: third }) = rx.try_recv() else {
            panic!("new visit should receive a fresh generation");
        };
        assert!(third > second);
        assert!(state.note_archive_source_review_disconnect());
        assert!(!state.note_archive_source_review_disconnect());
        state.apply_event(WorkerEvent::ArchiveSourcePathsReviewed {
            request_id: third,
            rows,
        });
        assert!(state.archive_source_review_started());
        assert!(!state.archive_source_review_pending());
        assert!(state.archive_source_path_rows().is_none());

        let (closed, receiver) = mpsc::channel();
        drop(receiver);
        state.request_archive_source_paths(&closed);
        assert!(state.archive_source_review_started());
        assert!(!state.archive_source_review_pending());
        assert!(state.archive_source_path_rows().is_none());
        // Existing destination confirmation and old Create dispatch remain separate.
        state.confirm_archive_destination("G");
        state.request_archive_operation(&tx, None, "G");
        assert!(matches!(
            rx.try_recv(),
            Ok(WorkerCmd::CreatePersonalBackup(target)) if target == "G"
        ));
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
    }

    #[test]
    fn archive_destination_must_be_confirmed_again_after_inventory_loss() {
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        let (tx, rx) = mpsc::channel();
        let archive = PathBuf::from("synthetic.faddabak");
        let c = archive_test_drive("C");
        let g = archive_test_drive("G");
        let h = archive_test_drive("H");

        state.apply_drives(vec![c.clone(), g.clone(), h.clone()], false);
        assert_eq!(state.archive_suggested_target(), Some("G"));
        state.request_archive_operation(&tx, None, "G");
        state.request_archive_operation(&tx, Some(archive.clone()), "G");
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));

        state.confirm_archive_destination("G");
        assert_eq!(state.archive_reviewed_target(), Some("G"));
        state.apply_drives(vec![c.clone(), h.clone()], false);
        assert_eq!(state.archive_suggested_target(), Some("H"));
        assert_eq!(state.archive_reviewed_target(), None);
        state.request_archive_operation(&tx, None, "G");
        state.confirm_archive_destination("G");
        state.request_archive_operation(&tx, Some(archive.clone()), "H");
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        assert!(!state.transfer_busy);

        state.apply_drives(vec![c, g, h], false);
        assert_eq!(state.archive_reviewed_target(), None);
        state.confirm_archive_destination("H");
        state.request_archive_operation(&tx, Some(archive.clone()), "G");
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        state.request_archive_operation(&tx, Some(archive.clone()), "H");
        state.apply_drives(Vec::new(), false);
        assert!(matches!(
            rx.try_recv(),
            Ok(WorkerCmd::RestoreBackup { archive_path, target_drive })
                if archive_path == archive && target_drive == "H"
        ));
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        assert!(state.archive_reviewed_target().is_none());
    }

    #[test]
    fn archive_channel_rejection_clears_receipt_without_losing_list() {
        let mut state = AppState::new(r"G:\FaddaData".into(), true, false, false);
        state.transfer_subtab = TransferSubTab::BackupRestore;
        state.tab = ActiveTab::Transfer;
        state.apply_drives(
            vec![archive_test_drive("C"), archive_test_drive("G")],
            false,
        );
        state.confirm_archive_destination("G");
        let archive_path = PathBuf::from("fixture.faddabak");
        let (tx, rx) = mpsc::channel();

        for (candidate, expected) in [
            (None, "إنشاء النسخة ما بدأش."),
            (Some(archive_path.clone()), "استعادة النسخة ما بدأتش."),
        ] {
            state.apply_event(WorkerEvent::BackupRestored {
                outcome: BackupOutcome {
                    archive_path: PathBuf::from("prior-restore"),
                    files_processed: 1,
                    total_bytes: 19,
                    message_ar: "نتيجة سابقة".into(),
                },
                backups: vec![BackupArchiveSummary {
                    archive_path: archive_path.clone(),
                    label: "نسخة تجريبية".into(),
                    created_unix: 1,
                    entry_count: 1,
                    archive_bytes: 29,
                }],
            });
            assert_eq!(state.displayed_archive_logical_bytes(), Some(19));
            let (closed, disconnected) = mpsc::channel();
            drop(disconnected);
            state.request_archive_operation(&closed, candidate, "G");
            assert!(!state.transfer_busy);
            assert_eq!(state.displayed_archive_logical_bytes(), None);
            assert!(state.displayed_archive_restore().is_none());
            let status = state.displayed_transfer_status().unwrap();
            assert_eq!(status.tone, StatusTone::Error);
            assert_eq!(status.text, expected);
            assert_eq!(state.backups.len(), 1);
            assert_eq!(state.backups[0].archive_path, archive_path);
        }

        state.request_archive_operation(&tx, Some(archive_path.clone()), "G");
        assert!(state.transfer_busy);
        assert!(state.displayed_transfer_status().is_none());
        state.request_archive_operation(&tx, None, "G");
        assert!(matches!(
            rx.try_recv(),
            Ok(WorkerCmd::RestoreBackup { archive_path: path, target_drive })
                if path == archive_path && target_drive == "G"
        ));
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));

        state.transfer_busy = false;
        state.request_archive_operation(&tx, None, "G");
        assert!(state.transfer_busy);
        assert!(matches!(
            rx.try_recv(),
            Ok(WorkerCmd::CreatePersonalBackup(target_drive)) if target_drive == "G"
        ));
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
    }

    #[test]
    fn rescue_receipt_is_informational_and_partial_write_errors_stay_visible() {
        let mut state = AppState::new(r"G:\FaddaData".into(), true, false, false);
        state.transfer_subtab = TransferSubTab::DataRescue;
        state.transfer_busy = true;
        let receipt = "اتنسخ المحتوى الأساسي لـ 1 ملف عادي. ممكن تكون فيه عناصر اتخطّت.";
        let target = PathBuf::from(r"G:\FaddaRescue\User\Documents");
        state.apply_event(WorkerEvent::RescueDone(Ok(RescueOutcome {
            copied_files: 1,
            copied_bytes: 19,
            dest_path: target.clone(),
            message_ar: format!("{receipt} الحفظ: {}", target.display()),
        })));
        let status = state.displayed_transfer_status().unwrap();
        assert_eq!(status.tone, StatusTone::Info);
        assert_eq!(status.text, receipt);
        assert!(!state.transfer_busy);
        assert_eq!(state.displayed_rescue_destination(), Some(target.as_path()));

        let partial = "النسخ ما اكتملش؛ ممكن تلاقي ملفات ناقصة في مجلد الحفظ".to_owned();
        state.apply_event(WorkerEvent::RescueDone(Err(partial.clone())));
        let status = state.displayed_transfer_status().unwrap();
        assert_eq!(status.tone, StatusTone::Error);
        assert_eq!(status.text, "عملية النسخ ما اكتملتش.");
        assert_eq!(
            state.displayed_rescue_error_detail(),
            Some(partial.as_str())
        );
        assert!(state.displayed_rescue_destination().is_none());
    }

    #[test]
    fn vault_receipt_reserves_success_for_copies_without_equal_length_skips() {
        let mut state = AppState::new(r"G:\FaddaData".into(), true, false, false);
        for (copied, unverified, tone) in [
            (1, 0, StatusTone::Success),
            (1, 1, StatusTone::Info),
            (0, 1, StatusTone::Info),
            (0, 0, StatusTone::Info),
        ] {
            state.undelete_activity = Some(UndeleteActivity::VaultSnapshot);
            state.apply_event(WorkerEvent::VaultSnapshotDone(Ok(VaultSnapshotSummary {
                copied_files: copied,
                copied_bytes: copied * 8,
                same_length_unverified_entries: unverified,
                vault_dir: PathBuf::new(),
                message_ar: "vault receipt".into(),
            })));
            assert_eq!(
                &state.protection_notice.as_ref().unwrap().status,
                &StatusBanner {
                    tone,
                    text: "vault receipt".into(),
                }
            );
            assert!(state.undelete_activity.is_none());
        }
    }

    #[test]
    fn format_bytes_human_scales_cleanly() {
        assert_eq!(format_bytes_human(512), "512 B");
        assert_eq!(format_bytes_human(2048), "2.0 KB");
        assert_eq!(format_bytes_human(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_bytes_human(2 * 1024 * 1024 * 1024), "2.00 GB");
    }

    #[test]
    fn default_non_c_drive_never_picks_c_when_another_drive_exists() {
        let drives = vec![
            NativeDriveInfo {
                letter: "C".into(),
                label: "Windows".into(),
                drive_type: "NVMe".into(),
                filesystem: "NTFS".into(),
                total_bytes: 128_000_000_000,
                free_bytes: 9_000_000,
                used_bytes: 127_991_000_000,
                is_system_drive: true,
            },
            NativeDriveInfo {
                letter: "G".into(),
                label: "Data".into(),
                drive_type: "SSD".into(),
                filesystem: "NTFS".into(),
                total_bytes: 1_000_000_000_000,
                free_bytes: 600_000_000_000,
                used_bytes: 400_000_000_000,
                is_system_drive: false,
            },
        ];
        assert_eq!(default_non_c_drive(&drives, "C"), "G");
    }

    #[test]
    fn leaving_product_keys_remasks_every_row_on_return() {
        use crate::layout::{build_scene, DrawCmd};

        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.product_keys = [
            ("dummy-a", "synthetic-unmasked-a", "masked-a"),
            ("dummy-b", "synthetic-unmasked-b", "masked-b"),
        ]
        .map(|(id, key_value, masked_key)| DiscoveredProductKey {
            id: id.into(),
            product_name: "Synthetic product".into(),
            source_ar: "Synthetic source".into(),
            key_value: key_value.into(),
            masked_key: masked_key.into(),
        })
        .into();
        state.set_navigation_view(ActiveTab::Transfer, TransferSubTab::ProductKeys);

        let check_scene = |state: &AppState, revealed: bool| {
            let scene = build_scene(state, 820.0, 700.0, None, None);
            let contains = |expected: &str| {
                scene
                    .cmds
                    .iter()
                    .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == expected))
            };
            for key in &state.product_keys {
                assert_eq!(contains(&key.key_value), revealed);
                assert_eq!(contains(&key.masked_key), !revealed);
            }
        };

        check_scene(&state, false);
        for (tab, subtab) in [
            (ActiveTab::Transfer, TransferSubTab::BackupRestore),
            (ActiveTab::Home, TransferSubTab::ProductKeys),
        ] {
            state
                .revealed_key_ids
                .extend(state.product_keys.iter().map(|key| key.id.clone()));
            state.set_navigation_view(ActiveTab::Transfer, TransferSubTab::ProductKeys);
            check_scene(&state, true); // Same-page navigation does not remask.

            state.set_navigation_view(tab, subtab);
            assert!(state.revealed_key_ids.is_empty());
            assert_eq!(state.product_keys.len(), 2);
            state.set_navigation_view(ActiveTab::Transfer, TransferSubTab::ProductKeys);
            check_scene(&state, false);
        }
    }

    #[test]
    fn navigation_retires_cleaner_review_and_remasks_keys_without_losing_scope() {
        let mut state = AppState::demo_preview("synthetic".into(), false);
        let keys = TransferSubTab::ProductKeys;
        state.set_navigation_view(ActiveTab::Cleaner, keys);
        state.cleaner_subtab = CleanerSubTab::Safe;
        state.completed_clean_scan = Some(11);
        state.toggle_safe_item(0);
        state.begin_safe_preview();
        let review = state.pending_clean.clone().unwrap();
        let selected = state.selected_safe_paths.clone();
        assert_eq!(selected.len(), 1);

        state.set_navigation_view(ActiveTab::Cleaner, keys);
        assert_eq!(state.pending_clean.as_ref(), Some(&review));
        state.set_navigation_view(ActiveTab::Transfer, keys);
        assert_eq!(state.tab, ActiveTab::Transfer);
        assert!(state.pending_clean.is_none());
        assert_eq!(state.selected_safe_paths, selected);
        assert_eq!(state.completed_clean_scan, Some(11));

        state.revealed_key_ids.insert("dummy-key-id".into());
        state.set_navigation_view(ActiveTab::Transfer, keys);
        assert!(state.revealed_key_ids.contains("dummy-key-id"));
        state.set_navigation_view(ActiveTab::Cleaner, keys);
        assert!(state.revealed_key_ids.is_empty());
        assert!(state.pending_clean.is_none());
        assert_eq!(state.selected_safe_paths, selected);
        state.begin_safe_preview();
        assert_eq!(state.pending_clean.as_ref(), Some(&review));

        // An unrelated drive refresh while offscreen can still invalidate the selection.
        state.set_navigation_view(ActiveTab::Home, keys);
        let other_drives = state
            .drives
            .iter()
            .filter(|drive| drive.letter != review.drive)
            .cloned()
            .collect();
        state.apply_event(WorkerEvent::Drives(other_drives));
        assert!(state.open_home_goal(HomeGoal::Clean));
        assert_ne!(state.cleaner_drive, review.drive);
        assert!(state.selected_safe_paths.is_empty());
        assert!(state.completed_clean_scan.is_none());
        state.begin_safe_preview();
        assert!(state.pending_clean.is_none());
    }

    #[test]
    fn explicit_home_goals_open_only_the_intended_page_with_no_work_queued() {
        use HomeGoal::*;
        let cases = [
            (
                Clean,
                ActiveTab::Cleaner,
                Some(CleanerSubTab::Safe),
                None,
                None,
                None,
            ),
            (InspectDrives, ActiveTab::Overview, None, None, None, None),
            (
                RecoverDeleted,
                ActiveTab::Undelete,
                None,
                None,
                None,
                Some(UndeleteSubTab::Recovery),
            ),
            (
                ArchiveFiles,
                ActiveTab::Transfer,
                None,
                None,
                Some(TransferSubTab::BackupRestore),
                None,
            ),
            (
                MoveApps,
                ActiveTab::AppMove,
                None,
                Some(AppSubTab::Move),
                None,
                None,
            ),
            (
                BrowseIndexedFiles,
                ActiveTab::Cleaner,
                Some(CleanerSubTab::Tree),
                None,
                None,
                None,
            ),
            (
                VerifyDuplicates,
                ActiveTab::Cleaner,
                Some(CleanerSubTab::Duplicates),
                None,
                None,
                None,
            ),
            (
                MoveFolders,
                ActiveTab::AppMove,
                None,
                Some(AppSubTab::PersonalFolders),
                None,
                None,
            ),
            (
                InspectDiskHealth,
                ActiveTab::Undelete,
                None,
                None,
                None,
                Some(UndeleteSubTab::DiskHealth),
            ),
            (
                ProtectFiles,
                ActiveTab::Undelete,
                None,
                None,
                None,
                Some(UndeleteSubTab::Protection),
            ),
            (
                CopyFromOfflineDisk,
                ActiveTab::Transfer,
                None,
                None,
                Some(TransferSubTab::DataRescue),
                None,
            ),
            (
                ProductKeys,
                ActiveTab::Transfer,
                None,
                None,
                Some(TransferSubTab::ProductKeys),
                None,
            ),
            (Settings, ActiveTab::Settings, None, None, None, None),
        ];
        for (goal, tab, cleaner, app, transfer, undelete) in cases {
            let mut st = AppState::new("اختبار".into(), false, false, false);
            st.scroll_offsets[tab.index()] = 68.0;
            st.scroll_offsets[ActiveTab::Home.index()] = 35.0;
            if goal.is_secondary() {
                assert!(!st.open_home_goal(goal));
                assert_eq!(st.tab, ActiveTab::Home);
                st.home_more = true;
            }
            assert!(st.open_home_goal(goal));
            assert_eq!(st.tab, tab);
            assert_eq!(st.current_scroll(), 0.0);
            assert_eq!(st.scroll_offsets[ActiveTab::Home.index()], 35.0);
            assert_eq!(
                Some(st.cleaner_subtab),
                cleaner.or(Some(CleanerSubTab::Safe))
            );
            assert_eq!(Some(st.app_subtab), app.or(Some(AppSubTab::Move)));
            assert_eq!(
                Some(st.transfer_subtab),
                transfer.or(Some(TransferSubTab::BackupRestore))
            );
            assert_eq!(
                Some(st.undelete_subtab),
                undelete.or(Some(UndeleteSubTab::Recovery))
            );
            assert!(!st.cleaner_busy && !st.apps_busy && !st.transfer_busy);
            assert!(!st.undelete_busy() && !st.fast_overview.busy() && !st.profile_advisory.busy());
            assert!(!st.open_home_goal(InspectDrives)); // stale Home click outside Home
        }
    }

    #[test]
    fn safe_preview_only_contains_explicit_rows_across_pages() {
        let mut st = AppState::demo_preview(r"G:\FaddaData".into(), true);
        let template = st.analyzed_items[0].clone();
        st.analyzed_items = (0..81)
            .map(|i| AnalyzedItem {
                path: PathBuf::from(format!(r"C:\cache-{i}")),
                size_bytes: 10 + i,
                tier: VerdictTier::Safe,
                selected: true, // Classifier flag is never the user's consent.
                ..template.clone()
            })
            .collect();
        st.cleaner_subtab = CleanerSubTab::Safe;
        st.cleaner_drive = "C".into();
        st.completed_clean_scan = Some(11);
        st.begin_safe_preview();
        assert!(st.pending_clean.is_none());
        assert_eq!(st.safe_page_count(), 3);
        st.toggle_safe_item(80);
        assert!(
            st.selected_safe_paths.is_empty(),
            "Cannot select outside this page"
        );
        st.toggle_safe_item(0);
        st.safe_page = 2;
        st.toggle_safe_item(80);
        st.begin_safe_preview();
        let snapshot = st.pending_clean.clone().unwrap();
        assert_eq!(snapshot.scan_id, 11);
        assert_eq!(snapshot.drive, "C");
        assert_eq!(
            snapshot.paths,
            [PathBuf::from(r"C:\cache-0"), PathBuf::from(r"C:\cache-80")]
        );
        assert_eq!(snapshot.estimated_bytes, 100);
        assert_eq!(
            st.safe_page_rows().map(|(i, _)| i).collect::<Vec<_>>(),
            [0, 80]
        );
        st.toggle_safe_item(0);
        assert_eq!(st.pending_clean, Some(snapshot));
        assert_eq!(st.begin_clean_scan(), 1);
        assert!(st.pending_clean.is_none() && st.selected_safe_paths.is_empty());
        assert!(st.completed_clean_scan.is_none());
    }

    #[cfg(windows)]
    #[test]
    fn native_inventory_returned_message_is_current_and_never_a_final_receipt() {
        use crate::inventory_progress::{InventoryCoverage, InventoryObservation};
        let drive = |letter: &str| NativeDriveInfo {
            letter: letter.into(),
            label: "Synthetic".into(),
            drive_type: "SSD".into(),
            filesystem: "NTFS".into(),
            total_bytes: 4096,
            free_bytes: 2048,
            used_bytes: 2048,
            is_system_drive: false,
        };
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.apply_event(WorkerEvent::Initialized {
            drives: vec![drive("G"), drive("H")],
            has_quarantine: false,
            settings: FaddaSettings::default(),
        });
        let (tx, cmd_rx) = std::sync::mpsc::channel();
        let (evt_tx, evt_rx) = std::sync::mpsc::channel::<DesktopWorkerMessage>();
        let result = |scan_id, letter: &str| WorkerEvent::Analyzed {
            drive: letter.into(),
            scan_id,
            summary: UiSummary::from_items(&[], 1, false, None, None, None),
            items: vec![],
            inventory: None,
            has_quarantine: false,
        };
        assert!(!state.apply_inventory_returned(InventoryReturnedNotice::new(0, "G")));
        state.submit_clean_scan(&tx);
        let WorkerCmd::Analyze {
            drive: letter,
            scan_id: first,
        } = cmd_rx.try_recv().unwrap()
        else {
            panic!("inert Analyze request missing");
        };
        assert_eq!(letter, "G");
        assert!(!state.apply_inventory_returned(InventoryReturnedNotice::new(first, "H")));
        let mut once = InventoryReturnedOnce::new(first, &letter);
        evt_tx
            .send(DesktopWorkerMessage::InventoryReturned(
                once.take().unwrap(),
            ))
            .unwrap();
        assert!(once.take().is_none());
        let DesktopWorkerMessage::InventoryReturned(notice) = evt_rx.try_recv().unwrap() else {
            panic!("phase must remain a separate native envelope variant");
        };
        assert!(state.apply_inventory_returned(notice.clone()));
        assert_eq!(
            state.pending_inventory_observation(),
            Some(&InventoryObservation::Returned {
                coverage: InventoryCoverage::Unknown,
            })
        );
        assert!(!state.apply_inventory_returned(notice.clone()));
        assert!(state.cleaner_busy);
        assert!(
            state.completed_clean_scan.is_none()
                && state.summary.is_none()
                && state.inventory.is_none()
        );
        assert!(state.selected_safe_paths.is_empty());
        state.begin_safe_preview();
        assert!(state.pending_clean.is_none());
        state.apply_event(result(first, "G"));
        assert_eq!(state.completed_clean_scan, Some(first));
        assert!(state.pending_inventory_observation().is_none());
        assert!(!state.apply_inventory_returned(notice.clone()));

        let (closed_tx, closed_rx) = std::sync::mpsc::channel();
        drop(closed_rx);
        state.submit_clean_scan(&closed_tx);
        let failed = state.clean_scan_id;
        assert!(!state.cleaner_busy);
        assert!(state.pending_inventory_observation().is_none());
        assert!(!state.apply_inventory_returned(InventoryReturnedNotice::new(failed, "G")));

        state.submit_clean_scan(&tx);
        let WorkerCmd::Analyze {
            scan_id: second, ..
        } = cmd_rx.try_recv().unwrap()
        else {
            panic!("missing inert Analyze");
        };
        assert!(!state.apply_inventory_returned(notice));
        let second_phase = InventoryReturnedNotice::new(second, "G");
        assert!(state.apply_inventory_returned(second_phase.clone()));
        // Simulated observational retirement only; no actual selected-Analyze cancellation.
        assert!(state.retire_inventory_progress());
        assert!(state.cleaner_busy && state.pending_clean_scan_drive() == Some("G"));
        assert!(!state.apply_inventory_returned(second_phase));
        assert!(state.completed_clean_scan.is_none());
        state.apply_event(result(second, "G"));

        state.submit_clean_scan(&tx);
        let WorkerCmd::Analyze { scan_id: lost, .. } = cmd_rx.try_recv().unwrap() else {
            panic!("missing inert Analyze");
        };
        let lost_phase = InventoryReturnedNotice::new(lost, "G");
        assert!(state.apply_inventory_returned(lost_phase.clone()));
        state.apply_event(WorkerEvent::Drives(vec![drive("H")]));
        assert!(state.pending_inventory_observation().is_none());
        assert!(!state.apply_inventory_returned(lost_phase));
        state.apply_event(result(lost, "G"));
        assert!(state.completed_clean_scan.is_none() && state.selected_safe_paths.is_empty());
        println!("INVENTORY_PHASE_NATIVE_CHANNEL phase_only_variant=true current_request_bound=true duplicate_wrong_stale_refused=true final_failed_enqueue_retired_drive_loss_refused=true no_result_or_selection_before_final=true no_worker_executed=true");
    }

    #[test]
    fn inventory_progress_lifecycle_retires_on_terminal_new_failed_enqueue_and_drive_loss() {
        use crate::inventory_progress::{
            InventoryCoverage, InventoryObservation, InventoryProgressMessage,
        };
        let drive = |letter: &str| NativeDriveInfo {
            letter: letter.into(),
            label: "Synthetic".into(),
            drive_type: "SSD".into(),
            filesystem: "NTFS".into(),
            total_bytes: 4096,
            free_bytes: 2048,
            used_bytes: 2048,
            is_system_drive: false,
        };
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.apply_event(WorkerEvent::Initialized {
            drives: vec![drive("G"), drive("H")],
            has_quarantine: false,
            settings: FaddaSettings::default(),
        });
        assert_eq!(state.cleaner_drive, "G");
        let (tx, inbox) = std::sync::mpsc::channel();
        let result = |scan_id, letter: &str| WorkerEvent::Analyzed {
            drive: letter.into(),
            scan_id,
            summary: UiSummary::from_items(&[], 1, false, None, None, None),
            items: vec![],
            inventory: None,
            has_quarantine: false,
        };
        assert!(
            !state.apply_inventory_progress(InventoryProgressMessage::returned(
                0,
                "G",
                InventoryCoverage::Unknown
            ))
        );
        state.submit_clean_scan(&tx);
        let WorkerCmd::Analyze {
            drive: letter,
            scan_id: first,
        } = inbox.try_recv().unwrap()
        else {
            panic!("missing inert Analyze request");
        };
        assert_eq!(letter, "G");
        assert!(state.pending_inventory_observation().is_none());
        assert!(
            !state.apply_inventory_progress(InventoryProgressMessage::returned(
                first,
                "H",
                InventoryCoverage::Unknown
            ))
        );
        assert!(
            !state.apply_inventory_progress(InventoryProgressMessage::counted(
                first,
                "G",
                InventoryCoverage::Unknown,
                12,
                345
            ))
        );
        assert!(
            state.apply_inventory_progress(InventoryProgressMessage::returned(
                first,
                "G",
                InventoryCoverage::Unknown
            ))
        );
        assert!(
            state.apply_inventory_progress(InventoryProgressMessage::counted(
                first,
                "G",
                InventoryCoverage::Partial,
                12,
                345
            ))
        );
        assert_eq!(
            state.pending_inventory_observation(),
            Some(&InventoryObservation::Counted {
                coverage: InventoryCoverage::Partial,
                observed_files: 12,
                observed_logical_bytes: 345,
            })
        );
        assert!(state.cleaner_busy);
        assert!(
            state.completed_clean_scan.is_none()
                && state.summary.is_none()
                && state.inventory.is_none()
        );
        state.begin_safe_preview();
        assert!(state.pending_clean.is_none());
        assert!(state.selected_safe_paths.is_empty());
        state.apply_event(result(first, "G"));
        assert_eq!(state.completed_clean_scan, Some(first));
        assert!(state.pending_inventory_observation().is_none());
        assert!(
            !state.apply_inventory_progress(InventoryProgressMessage::returned(
                first,
                "G",
                InventoryCoverage::Unknown
            ))
        );

        // An enqueue rejection never opens the observation latch.
        let (closed_tx, closed_rx) = std::sync::mpsc::channel();
        drop(closed_rx);
        state.submit_clean_scan(&closed_tx);
        let failed = state.clean_scan_id;
        assert_ne!(failed, first);
        assert!(!state.cleaner_busy);
        assert!(state.pending_clean_scan_drive().is_none());
        assert!(state.pending_inventory_observation().is_none());
        assert!(
            !state.apply_inventory_progress(InventoryProgressMessage::returned(
                failed,
                "G",
                InventoryCoverage::Unknown
            ))
        );

        state.submit_clean_scan(&tx);
        let WorkerCmd::Analyze {
            scan_id: second, ..
        } = inbox.try_recv().unwrap()
        else {
            panic!("missing inert Analyze request");
        };
        assert!(
            !state.apply_inventory_progress(InventoryProgressMessage::returned(
                first,
                "G",
                InventoryCoverage::Unknown
            ))
        );
        assert!(
            state.apply_inventory_progress(InventoryProgressMessage::returned(
                second,
                "G",
                InventoryCoverage::Partial
            ))
        );
        // Explicit synthetic failure/cancellation/disconnect retirement; this is
        // not a new selected-Analyze cancel operation and changes no busy/action gate.
        assert!(state.retire_inventory_progress());
        assert!(state.cleaner_busy && state.pending_clean_scan_drive() == Some("G"));
        assert!(state.pending_inventory_observation().is_none());
        assert!(
            !state.apply_inventory_progress(InventoryProgressMessage::counted(
                second,
                "G",
                InventoryCoverage::Partial,
                1,
                2
            ))
        );
        assert!(state.completed_clean_scan.is_none() && state.selected_safe_paths.is_empty());
        state.apply_event(result(second, "G"));

        state.submit_clean_scan(&tx);
        let WorkerCmd::Analyze { scan_id: lost, .. } = inbox.try_recv().unwrap() else {
            panic!("missing inert Analyze request");
        };
        assert!(
            state.apply_inventory_progress(InventoryProgressMessage::returned(
                lost,
                "G",
                InventoryCoverage::Unknown
            ))
        );
        state.apply_event(WorkerEvent::Drives(vec![drive("H")]));
        assert_eq!(state.cleaner_drive, "H");
        assert!(state.pending_inventory_observation().is_none());
        assert!(
            !state.apply_inventory_progress(InventoryProgressMessage::counted(
                lost,
                "G",
                InventoryCoverage::Unknown,
                9,
                99
            ))
        );
        state.apply_event(WorkerEvent::Drives(vec![drive("G"), drive("H")]));
        assert!(state.pending_inventory_observation().is_none());
        assert!(
            !state.apply_inventory_progress(InventoryProgressMessage::returned(
                lost,
                "G",
                InventoryCoverage::Unknown
            ))
        );
        state.apply_event(result(lost, "G"));
        assert!(state.pending_inventory_observation().is_none());
        assert!(state.completed_clean_scan.is_none());
        println!("INVENTORY_PROGRESS_LIFECYCLE terminal_retires=true failed_enqueue_refuses=true new_epoch_refuses_prior=true retired_same_epoch_refuses_late=true drive_loss_retires=true existing_action_state_unchanged=true no_worker_executed=true");
    }

    #[test]
    fn overview_receipt_does_not_replace_cleaner_coverage_after_drive_fallback() {
        use crate::fast_overview::{VolumeResult, VolumeStatus};
        use fadda_core::{ScanCompletenessReport, ScanMode};

        let drive = |letter: &str| NativeDriveInfo {
            letter: letter.into(),
            label: "Synthetic".into(),
            drive_type: "SSD".into(),
            filesystem: "NTFS".into(),
            total_bytes: 4096,
            free_bytes: 2048,
            used_bytes: 2048,
            is_system_drive: false,
        };
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.apply_event(WorkerEvent::Initialized {
            drives: vec![drive("D"), drive("C")],
            has_quarantine: false,
            settings: FaddaSettings::default(),
        });
        assert_eq!(state.cleaner_drive, "D");
        state.fast_overview = OverviewState::synthetic_demo();
        let overview_c = |state: &AppState| {
            state
                .fast_overview
                .rows()
                .find(|row| row.letter == b'C')
                .map(|row| row.status)
        };
        let names_only = overview_c(&state);
        assert!(matches!(
            names_only,
            Some(VolumeStatus::Done(VolumeResult::Complete {
                identity_name_rows: 1..,
                ..
            }))
        ));
        assert!(state.summary.is_none() && state.completed_clean_scan.is_none());

        let report = ScanCompletenessReport {
            scan_mode: ScanMode::WalkFallback,
            base_index_mode: ScanMode::WalkFallback,
            target_root: r"D:\".into(),
            indexed_dirs: 2,
            permission_denied_dirs: 1,
            walk_directory_iteration_errors: Some(0),
            walk_entry_metadata_errors: Some(2),
            ..Default::default()
        };
        let partial_notice = report.arabic_status_line();
        assert!(partial_notice.contains("مجلدات لم تُفحص: 1"));
        assert!(partial_notice.contains("أخطاء قراءة خصائص المدخلات: 2"));
        assert!(partial_notice.contains("التخصيص غير مقاس"));
        assert!(!partial_notice.contains('%'));
        let scan_id = state.begin_clean_scan();
        state.cleaner_busy = true;
        let analyzed_d = || WorkerEvent::Analyzed {
            drive: "D".into(),
            scan_id,
            summary: UiSummary::from_items(&[], 4, false, None, None, Some(partial_notice.clone())),
            items: vec![],
            inventory: None,
            has_quarantine: false,
        };
        state.apply_event(analyzed_d());
        assert_eq!(state.completed_clean_scan, Some(scan_id));
        assert_eq!(
            state
                .summary
                .as_ref()
                .and_then(|sum| sum.completeness_notice_ar.as_deref()),
            Some(partial_notice.as_str()),
        );
        assert_eq!(overview_c(&state), names_only);

        // Losing the selected drive exercises the portable fallback reducer,
        // not the Windows-only drive picker.
        state.apply_event(WorkerEvent::Drives(vec![drive("C")]));
        assert_eq!(state.cleaner_drive, "C");
        assert!(state.summary.is_none() && state.completed_clean_scan.is_none());
        state.apply_event(analyzed_d());
        assert!(state.summary.is_none() && state.completed_clean_scan.is_none());
        assert_eq!(overview_c(&state), names_only);
    }

    #[test]
    fn duplicate_retention_intent_retires_only_local_plan_on_possible_mutation_receipts() {
        use crate::duplicate_review::{DuplicateReview, MatchGroup};
        for operation in 0..3 {
            let mut state = AppState::demo_preview(r"G:\Fixture".into(), false);
            state.tab = ActiveTab::Cleaner;
            state.cleaner_subtab = CleanerSubTab::Duplicates;
            let paths = vec![
                PathBuf::from(r"G:\Fixture\original.bin"),
                PathBuf::from(r"G:\Fixture\copy.bin"),
            ];
            assert!(state.duplicate_review.select(paths.clone()));
            let request = state.duplicate_review.begin().unwrap();
            let report = DuplicateReview {
                groups: vec![MatchGroup {
                    input_numbers: vec![1, 2],
                    logical_bytes_per_file: 2 * 1024 * 1024,
                }],
                accepted_inputs: 2,
                ..Default::default()
            };
            assert!(state
                .duplicate_review
                .finish(request.id, Ok(report.clone())));
            let offer = state.duplicate_review.retention_offer(1).unwrap();
            assert!(state.duplicate_review.apply_retention_intent(offer.intent));
            let old_key = state.duplicate_review.retention_offer(1).unwrap().intent;
            let result = ActionResult::Err("synthetic possibly-partial operation receipt".into());
            let drives = state.drives.clone();
            let event = match operation {
                0 => WorkerEvent::DeletedSafe {
                    result,
                    drives,
                    has_quarantine: false,
                },
                1 => WorkerEvent::QuarantinedSmart {
                    result,
                    drives,
                    has_quarantine: false,
                },
                _ => WorkerEvent::Undone {
                    result,
                    drives,
                    has_quarantine: false,
                },
            };
            state.apply_event(event); // pure event, no worker or mutation
            assert!(state.duplicate_review.retention_offer(1).is_none());
            assert!(!state.duplicate_review.apply_retention_intent(old_key));
            assert_eq!(state.duplicate_review.paths(), paths.as_slice());
            assert_eq!(state.duplicate_review.outcome(), Some(&Ok(report)));
        }
        println!("LOCAL_RETENTION_MUTATION_RECEIPTS synthetic_error_receipts=3 intent_retired=true historical_report_and_paths_unchanged=true no_worker_or_mutation=true");
    }

    #[test]
    fn smart_selection_projection_keeps_current_order_and_denies_ambiguous_scope() {
        let fixture = || {
            let mut state = smart_selection_fixture(vec![
                smart_selection_fixture_finding("third", 7),
                smart_selection_fixture_finding("first", 11),
                smart_selection_fixture_finding("second", 13),
            ]);
            state
                .selected_smart_ids
                .extend(["second".into(), "third".into()]);
            state
        };
        let mut state = fixture();
        let selection = state.smart_selection_projection();
        assert!(state.can_submit_smart_selection(&selection));
        let SmartSelectionProjection::Current {
            rows,
            logical_bytes,
        } = selection
        else {
            panic!("current selection");
        };
        assert_eq!(logical_bytes, 20);
        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            ["third", "second"]
        );
        assert_eq!(rows[0].path, PathBuf::from("synthetic-third"));
        assert_eq!(rows[1].path, PathBuf::from("synthetic-second"));
        state.selected_smart_ids.clear();
        assert!(matches!(
            state.smart_selection_projection(),
            SmartSelectionProjection::Empty
        ));

        for case in 0..10 {
            let mut state = fixture();
            match case {
                0 => state.completed_clean_scan = None,
                1 => state.clean_scan_id = state.clean_scan_id.wrapping_add(1),
                2 => state.summary = None,
                3 => state.inventory.as_mut().unwrap().drive_letter = "H".into(),
                4 => state.drives.clear(),
                5 => {
                    state.selected_smart_ids.insert("unmatched".into());
                }
                6 => {
                    state.inventory.as_mut().unwrap().smart_findings[1].id = "third".into();
                }
                7 => {
                    state.inventory.as_mut().unwrap().smart_findings[2].path =
                        PathBuf::from("synthetic-third");
                }
                8 => {
                    state.inventory.as_mut().unwrap().smart_findings[2].category =
                        fadda_core::SmartFileCategory::ObservationOnly;
                }
                _ => state.inventory.as_mut().unwrap().smart_findings[2].size_bytes = u64::MAX,
            }
            let selection = state.smart_selection_projection();
            assert!(
                matches!(selection, SmartSelectionProjection::Invalid),
                "{case}"
            );
            assert!(!state.can_submit_smart_selection(&selection), "{case}");
        }
        let mut state = fixture();
        state.cleaner_busy = true;
        assert!(matches!(
            state.smart_selection_projection(),
            SmartSelectionProjection::Current {
                logical_bytes: 20,
                ..
            }
        ));
        assert!(!state.can_submit_smart_selection(&state.smart_selection_projection()));
        state.cleaner_busy = false;
        state.tab = ActiveTab::Settings;
        assert!(!state.can_submit_smart_selection(&state.smart_selection_projection()));
    }

    #[test]
    fn smart_selection_projection_never_includes_unrendered_or_unrecorded_rows() {
        let mut state = smart_selection_fixture(
            (0..151)
                .map(|i| smart_selection_fixture_finding(&format!("row-{i}"), 1))
                .collect(),
        );
        assert_eq!(state.smart_display_rows().count(), 150);
        assert!(state.smart_display_has_more());
        state.selected_smart_ids.insert("row-149".into());
        assert!(matches!(
            state.smart_selection_projection(),
            SmartSelectionProjection::Current {
                logical_bytes: 1,
                ..
            }
        ));
        state.selected_smart_ids.insert("row-150".into());
        assert!(matches!(
            state.smart_selection_projection(),
            SmartSelectionProjection::Invalid
        ));

        let mut folder = smart_selection_fixture_finding("folder", 9);
        folder.is_dir = true;
        let mut state = smart_selection_fixture(vec![
            folder,
            smart_selection_fixture_finding("old-file", 10),
        ]);
        state.inventory.as_mut().unwrap().file_candidate_coverage =
            fadda_core::FileCandidateCoverage::RequiresFullAnalysis;
        state.selected_smart_ids.insert("folder".into());
        assert!(matches!(
            state.smart_selection_projection(),
            SmartSelectionProjection::Current {
                logical_bytes: 9,
                ..
            }
        ));
        state.selected_smart_ids.insert("old-file".into());
        assert!(matches!(
            state.smart_selection_projection(),
            SmartSelectionProjection::Invalid
        ));
    }

    #[test]
    fn partial_smart_quarantine_invalidates_stale_inventory() {
        let mut state = AppState::demo_preview(r"G:\Fadda".into(), false);
        state.inventory = Some(DriveInventoryReport::default());
        state.apply_event(WorkerEvent::QuarantinedSmart {
            result: ActionResult::Ok("تم نقل عنصر وتخطّي آخر".into()),
            drives: state.drives.clone(),
            has_quarantine: true,
        });
        assert!(state.inventory.is_none());
        assert!(state.analyzed_items.is_empty());
        assert!(state.cleaner_status.unwrap().text.contains("أعد الفحص"));
    }

    #[test]
    fn tree_projection_rejects_stale_counts_after_navigation_or_reanalysis() {
        let mut state = AppState::new(r"G:\FaddaData".into(), true, false, false);
        state.cleaner_drive = "G".into();
        state.inventory = Some(DriveInventoryReport {
            drive_letter: "G".into(),
            top_dirs_tracked_count: Some(151),
            file_candidate_coverage: fadda_core::FileCandidateCoverage::RecordedBounded {
                retained: 151,
            },
            ..Default::default()
        });
        state.show_root_tree();
        assert_eq!(state.tree_tracked_count, Some(151));

        let next_id = |state: &mut AppState, parent_frn| {
            let WorkerCmd::TreeChildren { request_id, .. } =
                state.request_tree_children(parent_frn)
            else {
                unreachable!()
            };
            request_id
        };
        let reply = |request_id, tracked_count| WorkerEvent::TreeChildrenLoaded {
            request_id,
            projection: TreeChildrenProjection {
                tracked_count: Some(tracked_count),
                rows: Vec::new(),
            },
        };
        let first = next_id(&mut state, 10);
        let second = next_id(&mut state, 20);
        state.apply_event(reply(first, 193));
        assert!(state.tree_loading && state.tree_tracked_count.is_none());
        state.apply_event(reply(second, 0));
        assert!(!state.tree_loading);
        assert_eq!(state.tree_tracked_count, Some(0));
        let stale = next_id(&mut state, 10);
        state.show_root_tree();
        state.apply_event(reply(stale, 17));
        assert_eq!(state.tree_tracked_count, Some(151));
        let stale = next_id(&mut state, 10);
        state.begin_clean_scan();
        state.apply_event(reply(stale, 17));
        assert!(!state.tree_loading && state.tree_tracked_count.is_none());
    }

    #[test]
    fn undo_invalidates_same_drive_review_until_fresh_analysis() {
        use fadda_core::{SmartFileCategory, SmartFinding};

        let analysis = |scan_id, id: &str| {
            let path = PathBuf::from(format!(r"G:\{id}.tmp"));
            WorkerEvent::Analyzed {
                drive: "G".into(),
                scan_id,
                summary: UiSummary::from_items(&[], 1, false, None, None, None),
                items: vec![],
                inventory: Some(DriveInventoryReport {
                    drive_letter: "G".into(),
                    file_candidate_coverage: fadda_core::FileCandidateCoverage::RecordedBounded {
                        retained: 1,
                    },
                    smart_findings: vec![SmartFinding {
                        id: id.into(),
                        path: path.clone(),
                        name: id.into(),
                        size_bytes: 4096,
                        file_count: 1,
                        age_days: 8,
                        category: SmartFileCategory::TempOrCache,
                        reason_ar: "ملف مؤقت اختباري".into(),
                        is_dir: false,
                        review_origin: fadda_core::SmartReviewOrigin::Unavailable,
                        selected: false,
                    }],
                    top_dirs: vec![TreeNodeSummary {
                        frn: 22,
                        parent_frn: 5,
                        name: id.into(),
                        full_path: path,
                        size_bytes: 4096,
                        pct_of_drive: None,
                        file_count: 1,
                        is_dir: false,
                        mtime_secs: 0,
                    }],
                    ..Default::default()
                }),
                has_quarantine: true,
            }
        };

        for (result, tone, more_to_undo) in [
            (
                ActionResult::Ok("تم الاسترجاع".into()),
                StatusTone::Success,
                false,
            ),
            (
                ActionResult::Err("تعذّر إكمال الاسترجاع".into()),
                StatusTone::Error,
                true,
            ),
        ] {
            let mut state = AppState::demo_preview(r"G:\Fadda".into(), false);
            state.cleaner_drive = "G".into();
            state.cleaner_subtab = CleanerSubTab::Smart;
            let old = state.begin_clean_scan();
            state.apply_event(analysis(old, "old"));
            assert_eq!(state.completed_clean_scan, Some(old));
            assert_eq!(
                state.inventory.as_ref().unwrap().smart_findings[0].id,
                "old"
            );
            assert_eq!(state.tree_nodes.len(), 1);
            state.selected_smart_ids.insert("old".into());
            state.tree_stack.push((22, "old".into()));
            state.cleaner_busy = true;

            state.apply_event(WorkerEvent::Undone {
                result,
                drives: state.drives.clone(),
                has_quarantine: more_to_undo,
            });
            assert_eq!(state.cleaner_drive, "G");
            assert!(!state.cleaner_busy);
            assert_eq!(state.can_undo, more_to_undo);
            assert!(state.inventory.is_none() && state.summary.is_none());
            assert!(state.tree_nodes.is_empty() && state.tree_stack.is_empty());
            assert!(state.selected_smart_ids.is_empty());
            assert!(state.completed_clean_scan.is_none());
            let status = state.cleaner_status.as_ref().unwrap();
            assert_eq!(status.tone, tone);
            assert!(status.text.contains("أعد الفحص"));

            state.apply_event(analysis(old, "old"));
            assert!(state.inventory.is_none() && state.selected_smart_ids.is_empty());
            let fresh = state.begin_clean_scan();
            state.apply_event(analysis(fresh, "new"));
            assert_eq!(state.completed_clean_scan, Some(fresh));
            assert_eq!(state.inventory.unwrap().smart_findings[0].id, "new");
            assert!(state.selected_smart_ids.is_empty());
        }
    }

    #[test]
    fn deleted_safe_respects_real_quarantine_and_error_tone() {
        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, true);
        st.apply_event(WorkerEvent::Initialized {
            drives: vec![],
            has_quarantine: true,
            settings: FaddaSettings::default(),
        });
        assert!(st.can_undo, "startup must detect existing quarantine slots");

        // Error during delete keeps items and shows Error tone, never fake green
        st.apply_event(WorkerEvent::DeletedSafe {
            result: ActionResult::Err("تعذّر حذف الملفات".into()),
            drives: vec![],
            has_quarantine: false,
        });
        assert!(!st.can_undo);
        assert_eq!(
            st.cleaner_status.as_ref().map(|b| b.tone),
            Some(StatusTone::Error)
        );
    }

    #[test]
    fn demo_recovery_captions_disclose_that_no_content_was_read() {
        let state = AppState::demo_preview(r"G:\FaddaData".into(), true);
        let report = state.undelete_report.expect("demo Recovery report");
        assert_eq!(report.scope_note_ar, "نتائج تجريبية للعرض؛ لم يُفحص أي قرص.");
        assert!(!report.files.is_empty());
        for row in report.files {
            assert!(matches!(row.payload, PayloadLocation::Missing));
            assert_eq!(row.note_ar, "بيانات تجريبية للعرض؛ لم يُقرأ محتوى الملف.");
        }
    }

    #[test]
    fn undelete_filter_accepts_exact_ntfs_and_fat_category_names() {
        use UndeleteCategoryFilter::{Archives, Audio, Documents, Images, Video};
        for (filter, accepted, unrelated) in [
            (Images, ["iMaGe", "Images"], "Photos"),
            (Documents, ["DoCuMeNt", "Documents"], "Documentation"),
            (Archives, ["aRcHiVe", "Archives"], "Backup"),
            (Video, ["video", "VIDEO"], "Movies"),
            (Audio, ["audio", "AUDIO"], "Sounds"),
        ] {
            for category in accepted {
                assert!(
                    filter.matches(category),
                    "{filter:?} should match {category}"
                );
                assert!(!filter.matches(&format!(" {category}")));
                assert!(!filter.matches(&format!("{category}-extra")));
            }
            assert!(!filter.matches(unrelated));
        }
    }

    fn assert_same_undelete_projection(old: &[&DeletedFileEntry], new: &[&DeletedFileEntry]) {
        assert_eq!(old.len(), new.len());
        for (before, after) in old.iter().zip(new) {
            // Equal textual IDs alone would miss a change of the first
            // matching duplicate. Compare the actual immutable entry.
            assert!(std::ptr::eq(*before, *after));
        }
    }

    #[test]
    fn undelete_split_projection_preserves_first_eligible_entry_and_cap() {
        let mut state = AppState::demo_preview("synthetic".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_source_drive = "C".into();
        let seed = state.undelete_report.as_ref().unwrap().files[0].clone();
        let row =
            |id: &str, name: &str, category: &str, drive: &str, recoverability| DeletedFileEntry {
                id: id.into(),
                name: name.into(),
                category: category.into(),
                source_drive: drive.into(),
                original_path: Some(format!("recorded/{name}")),
                recoverability,
                ..seed.clone()
            };
        let recoverable = Recoverability::Recoverable;
        let partial = Recoverability::PartiallyOverwritten;
        let unavailable = Recoverability::Unrecoverable;
        let mut rows = vec![
            row("same", "foreign", "image", "Z", recoverable),
            row("same", "unavailable", "image", "C", unavailable),
            row("same", "video-first", "Video", "C", partial),
            row("same", "image-first", "Images", "c", recoverable),
            row("same", "image-later", "image", "C", recoverable),
            row("CASE", "upper", "Documents", "C", recoverable),
            row("case", "lower", "document", "c", partial),
            row("", "empty-first", "Audio", "C", recoverable),
            row("", "empty-later", "Audio", "C", partial),
            row("ع", "unicode", "Archives", "C", recoverable),
            row("ع\u{0651}", "unicode-mark", "archive", "C", partial),
        ];
        for category in ["image", "DoCuMeNtS", "Video", "Audio", "Archives", "other"] {
            for i in 0..=UNDELETE_VISIBLE_CAP {
                let id = format!("{category}-{i:03}");
                rows.push(row(&id, &id, category, "C", recoverable));
                if i % 7 == 0 {
                    rows.push(row(&id, "later-duplicate", category, "c", partial));
                }
            }
        }
        state.undelete_report.as_mut().unwrap().files = rows;
        state.selected_undelete_ids = state
            .undelete_report
            .as_ref()
            .unwrap()
            .files
            .iter()
            .step_by(13)
            .map(|entry| entry.id.clone())
            .collect();
        state.selected_undelete_ids.insert("stale-selection".into());
        let selected = state.selected_undelete_ids.clone();
        state.undelete_preview_id = Some("same".into());

        for filter in UndeleteCategoryFilter::ALL {
            state.undelete_filter = filter;
            let old: Vec<_> = state.qa_undelete_owned_projection(filter).collect();
            let actual: Vec<_> = state.visible_undelete_entries().collect();
            assert_same_undelete_projection(&old, &actual);
            assert_eq!(actual.len(), UNDELETE_VISIBLE_CAP);
            if filter == UndeleteCategoryFilter::All || filter == UndeleteCategoryFilter::Video {
                assert_eq!(actual[0].name, "video-first");
            } else if filter == UndeleteCategoryFilter::Images {
                assert_eq!(actual[0].name, "image-first");
            } else if filter == UndeleteCategoryFilter::Documents {
                assert_eq!(actual[0].id, "CASE");
                assert_eq!(actual[1].id, "case");
            } else if filter == UndeleteCategoryFilter::Audio {
                assert_eq!(actual[0].name, "empty-first");
            } else if filter == UndeleteCategoryFilter::Archives {
                assert_eq!(actual[0].id, "ع");
                assert_eq!(actual[1].id, "ع\u{0651}");
            }
            let selected_old: Vec<_> = old
                .into_iter()
                .filter(|entry| selected.contains(&entry.id))
                .collect();
            let dispatch = state.undelete_entries_to_recover();
            assert_eq!(dispatch.len(), selected_old.len());
            for (before, after) in selected_old.iter().zip(&dispatch) {
                assert_eq!(before.id, after.id);
                assert_eq!(before.name, after.name);
                assert_eq!(before.original_path, after.original_path);
                assert_eq!(before.source_drive, after.source_drive);
                assert_eq!(before.recoverability, after.recoverability);
            }
            assert_eq!(state.selected_undelete_ids, selected);
            assert_eq!(state.undelete_preview_id.as_deref(), Some("same"));

            // Generic busy still uses the projection for display, but retains
            // the existing refusal to dispatch selected entries.
            state.undelete_activity = Some(UndeleteActivity::DiskHealth);
            let old: Vec<_> = state.qa_undelete_owned_projection(filter).collect();
            let actual: Vec<_> = state.visible_undelete_entries().collect();
            assert_same_undelete_projection(&old, &actual);
            assert!(state.undelete_entries_to_recover().is_empty());
            assert_eq!(state.selected_undelete_ids, selected);
            state.undelete_activity = None;
        }

        state.undelete_report.as_mut().unwrap().drive_letter = "Z".into();
        for filter in UndeleteCategoryFilter::ALL {
            state.undelete_filter = filter;
            let old: Vec<_> = state.qa_undelete_owned_projection(filter).collect();
            let actual: Vec<_> = state.visible_undelete_entries().collect();
            assert!(old.is_empty());
            assert_same_undelete_projection(&old, &actual);
            assert!(state.undelete_entries_to_recover().is_empty());
        }
        state.undelete_report = None;
        let old: Vec<_> = state
            .qa_undelete_owned_projection(UndeleteCategoryFilter::All)
            .collect();
        let actual: Vec<_> = state
            .undelete_entries_for_filter(UndeleteCategoryFilter::All)
            .collect();
        assert_same_undelete_projection(&old, &actual);
        assert!(actual.is_empty());
        assert_eq!(state.selected_undelete_ids, selected);
    }

    // Count the original owned-ID insertion attempts separately; no counting
    // or wrapper collecting internally in timed projection samples.
    fn qa_undelete_owned_id_clone_attempts(
        state: &AppState,
        filter: UndeleteCategoryFilter,
    ) -> usize {
        let mut seen = HashSet::new();
        let mut attempts = 0;
        let _count = state
            .scoped_undelete_report()
            .into_iter()
            .flat_map(|report| report.files.iter())
            .filter(|entry| {
                entry
                    .source_drive
                    .eq_ignore_ascii_case(&state.undelete_source_drive)
                    && entry.recoverability != Recoverability::Unrecoverable
                    && filter.matches(&entry.category)
                    && {
                        attempts += 1;
                        seen.insert(entry.id.clone())
                    }
            })
            .take(UNDELETE_VISIBLE_CAP)
            .count();
        attempts
    }

    fn qa_undelete_projection_sample<'a, I>(make: impl FnOnce() -> I, expected: usize) -> u128
    where
        I: Iterator<Item = &'a DeletedFileEntry>,
    {
        use std::hint::black_box;
        use std::time::Instant;

        let start = Instant::now();
        let rows: Vec<_> = black_box(make().collect());
        let elapsed = start.elapsed().as_nanos();
        assert_eq!(rows.len(), expected);
        black_box(rows);
        elapsed
    }

    #[test]
    fn undelete_split_projection_matched_release_gate() {
        use std::hint::black_box;

        const FRESH_ROWS: usize = 25_000;
        const LARGE_ROWS: usize = 100_000;
        const WARMUP_PAIRS: usize = 12;
        const SAMPLES: usize = 66;

        struct Case {
            family: &'static str,
            shape: &'static str,
            filter: UndeleteCategoryFilter,
            rows: usize,
            expected: usize,
            clones: usize,
        }
        let case = |family, shape, filter, rows, expected, clones| Case {
            family,
            shape,
            filter,
            rows,
            expected,
            clones,
        };
        let images = UndeleteCategoryFilter::Images;
        let cap = UNDELETE_VISIBLE_CAP;
        let mut cases = vec![
            case("prior", "small", images, 3, 3, 3),
            case("prior", "dense", images, LARGE_ROWS, cap, cap),
            case("prior", "sparse", images, LARGE_ROWS, 3, 3),
            case("prior", "none", images, LARGE_ROWS, 0, 0),
            case("prior", "duplicates", images, LARGE_ROWS, 12, LARGE_ROWS),
        ];
        for filter in UndeleteCategoryFilter::ALL {
            cases.extend([
                case("fresh", "dense", filter, FRESH_ROWS, cap, cap),
                case("fresh", "late", filter, FRESH_ROWS, 3, 3),
                case("fresh", "none-drive", filter, FRESH_ROWS, 0, 0),
                case("fresh", "none-unavailable", filter, FRESH_ROWS, 0, 0),
                case(
                    "fresh",
                    "mixed-duplicates",
                    filter,
                    FRESH_ROWS,
                    12,
                    FRESH_ROWS / 2,
                ),
            ]);
            if filter != UndeleteCategoryFilter::All {
                cases.push(case("fresh", "none-category", filter, FRESH_ROWS, 0, 0));
            }
        }
        assert_eq!(cases.len(), 40);

        let mut state = AppState::demo_preview("synthetic".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_source_drive = "C".into();
        let seed = state.undelete_report.as_ref().unwrap().files[0].clone();
        let selected = state.selected_undelete_ids.clone();
        let mut regressions = 0;
        for case in &cases {
            state.undelete_filter = case.filter;
            let category = match case.filter {
                UndeleteCategoryFilter::All => "Documents",
                UndeleteCategoryFilter::Images => "iMaGe",
                UndeleteCategoryFilter::Documents => "DoCuMeNtS",
                UndeleteCategoryFilter::Video => "vIdEo",
                UndeleteCategoryFilter::Audio => "aUdIo",
                UndeleteCategoryFilter::Archives => "aRcHiVe",
            };
            state.undelete_report.as_mut().unwrap().files = (0..case.rows)
                .map(|i| {
                    let mut entry = seed.clone();
                    let (id, accepted_category) = if case.family == "prior" {
                        (
                            if case.shape == "duplicates" {
                                i % 12
                            } else {
                                i
                            },
                            if matches!(case.shape, "small" | "dense" | "duplicates")
                                || (case.shape == "sparse" && i >= case.rows - 3)
                            {
                                "Images"
                            } else {
                                "Documents"
                            },
                        )
                    } else {
                        (
                            if case.shape == "mixed-duplicates" {
                                (i / 4) % 12
                            } else {
                                i
                            },
                            category,
                        )
                    };
                    entry.id = format!("mft-{id:06}");
                    entry.category = accepted_category.into();
                    if case.family == "fresh" {
                        // Vary competing metadata without changing identity.
                        entry.name = format!("synthetic-{i:06}");
                        if case.shape == "none-drive" {
                            entry.source_drive = "Z".into();
                        } else if case.shape == "none-unavailable" {
                            entry.recoverability = Recoverability::Unrecoverable;
                        } else if case.shape == "none-category" {
                            entry.category = "not-a-recognized-category".into();
                        } else if case.shape == "late" && i < case.rows - 3 {
                            match i % 3 {
                                0 => entry.source_drive = "Z".into(),
                                1 => entry.recoverability = Recoverability::Unrecoverable,
                                _ if case.filter == UndeleteCategoryFilter::All => {
                                    entry.source_drive = "Z".into();
                                }
                                _ => entry.category = "not-a-recognized-category".into(),
                            }
                        } else if case.shape == "mixed-duplicates" {
                            match i % 4 {
                                0 => entry.source_drive = "Z".into(),
                                1 => entry.recoverability = Recoverability::Unrecoverable,
                                2 => entry.source_drive = "c".into(),
                                _ => entry.recoverability = Recoverability::PartiallyOverwritten,
                            }
                        }
                    }
                    entry
                })
                .collect();

            // Exact accepted reference, order and cap, not ID text only.
            let owned: Vec<_> = state.qa_undelete_owned_projection(case.filter).collect();
            let split: Vec<_> = state.undelete_entries_for_filter(case.filter).collect();
            assert_eq!(owned.len(), case.expected);
            assert_eq!(
                qa_undelete_owned_id_clone_attempts(&state, case.filter),
                case.clones
            );
            assert_same_undelete_projection(&owned, &split);
            if case.shape == "mixed-duplicates" {
                let report = state.scoped_undelete_report().unwrap();
                for (ordinal, row) in owned.iter().enumerate() {
                    assert!(std::ptr::eq(*row, &report.files[ordinal * 4 + 2]));
                }
            }
            assert_eq!(state.selected_undelete_ids, selected);

            // Both methods return opaque iterators; identical generic
            // collect/timer source and runtime filter/state black-boxed before
            // each timer. Alternate the pair order throughout.
            let measure = |legacy| {
                let st = black_box(&state);
                let filter = black_box(st.undelete_filter);
                if legacy {
                    qa_undelete_projection_sample(
                        || st.qa_undelete_owned_projection(filter),
                        case.expected,
                    )
                } else {
                    qa_undelete_projection_sample(
                        || st.undelete_entries_for_filter(filter),
                        case.expected,
                    )
                }
            };
            let mut baseline = Vec::with_capacity(SAMPLES);
            let mut optimized = Vec::with_capacity(SAMPLES);
            let mut wins = 0;
            let mut losses = 0;
            for i in 0..(WARMUP_PAIRS + SAMPLES) {
                let (old, new) = if i % 2 == 0 {
                    (measure(true), measure(false))
                } else {
                    let new = measure(false);
                    (measure(true), new)
                };
                if i >= WARMUP_PAIRS {
                    baseline.push(old);
                    optimized.push(new);
                    wins += usize::from(new < old);
                    losses += usize::from(new > old);
                }
            }
            baseline.sort_unstable();
            optimized.sort_unstable();
            let old = baseline[SAMPLES / 2];
            let new = optimized[SAMPLES / 2];
            // Predeclared material regression: >=10% slower median and at
            // least 75% of paired samples slower. Keep every case in output.
            let material = old > 0 && new * 100 >= old * 110 && losses * 4 >= SAMPLES * 3;
            regressions += usize::from(material);
            println!(
                "SPLIT_PROJECTION_METRIC family={} filter={:?} shape={} report_rows={} projected={} legacy_clone_attempts={} warmups={WARMUP_PAIRS} pairs={SAMPLES} owned_median_ns={old} split_median_ns={new} split_wins={wins} split_losses={losses} material_regression={material}",
                case.family,
                case.filter,
                case.shape,
                case.rows,
                case.expected,
                case.clones,
            );
        }
        println!(
            "SPLIT_PROJECTION_SUMMARY cases={} material_regressions={regressions}",
            cases.len(),
        );
        assert_eq!(regressions, 0, "predeclared material projection regression");
    }

    #[test]
    fn undelete_dispatch_is_exactly_the_rendered_filter_projection_and_not_the_report() {
        use crate::layout::{build_scene, DrawCmd, UiAction};

        let mut st = AppState::demo_preview(r"G:\FaddaData".into(), true);
        st.tab = ActiveTab::Undelete;
        let report = st.undelete_report.as_mut().unwrap();
        let seed = report.files[0].clone();
        let make = |id: String, category: &str, source_drive: &str| DeletedFileEntry {
            name: id.clone(),
            id,
            category: category.into(),
            source_drive: source_drive.into(),
            ..seed.clone()
        };
        report.files = (0..=UNDELETE_VISIBLE_CAP)
            .map(|index| {
                let category = if index % 2 == 0 {
                    "document"
                } else {
                    "DoCuMeNtS"
                };
                make(format!("document-{index:03}"), category, "C")
            })
            .collect();
        report
            .files
            .insert(0, make("wrong-drive".into(), "document", "X"));
        report.files.push(make("image".into(), "image", "C"));

        st.set_undelete_filter(UndeleteCategoryFilter::Documents);
        st.toggle_undelete_entry("document-250".into());
        st.toggle_undelete_entry("wrong-drive".into());
        assert!(st.selected_undelete_ids.is_empty());
        st.toggle_visible_undelete_entries();
        assert_eq!(st.selected_undelete_ids.len(), UNDELETE_VISIBLE_CAP);
        // Even stale internal IDs cannot make anything outside the scene actionable.
        st.selected_undelete_ids.extend([
            "document-250".into(),
            "wrong-drive".into(),
            "image".into(),
        ]);
        let selected = st.undelete_entries_to_recover();
        assert_eq!(selected.len(), UNDELETE_VISIBLE_CAP);
        assert_eq!(selected.first().unwrap().id, "document-000");
        assert_eq!(selected.last().unwrap().id, "document-249");
        assert!(selected.iter().all(|entry| entry.source_drive == "C"));

        let scene = build_scene(&st, 1060.0, 720.0, None, None);
        let drawn = |needle: &str| {
            scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text.contains(needle)))
        };
        assert!(drawn("للمراجعة: 250 (حد العرض)"));
        assert!(!drawn("250 من 253"));
        assert!(drawn("حفظ (250)"));
        assert!(drawn("document-249"));
        assert!(!drawn("document-250"));
        assert!(!drawn("wrong-drive"));

        st.undelete_preview_id = Some("document-000".into());
        st.set_undelete_filter(UndeleteCategoryFilter::Images);
        assert!(st.undelete_preview_id.is_none());
        assert!(st.undelete_entries_to_recover().is_empty());
        let images = build_scene(&st, 1060.0, 720.0, None, None);
        assert!(images
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == "image")));
        st.toggle_visible_undelete_entries();
        let selected = st.undelete_entries_to_recover();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].id, "image");
        st.toggle_visible_undelete_entries();
        assert!(st.undelete_entries_to_recover().is_empty());

        st.undelete_report.as_mut().unwrap().drive_letter = "X".into();
        st.selected_undelete_ids.insert("image".into());
        let mismatched = build_scene(&st, 1060.0, 720.0, None, None);
        assert!(!mismatched
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::RunUndeleteRecover));
        assert!(st.undelete_entries_to_recover().is_empty());
    }

    #[test]
    fn recovery_recorded_text_observed_same_id_change_retires_local_binding() {
        use RecoveryTextCommand::*;

        let mut st = AppState::demo_preview("synthetic".into(), true);
        st.tab = ActiveTab::Undelete;
        st.undelete_subtab = UndeleteSubTab::Recovery;
        let report = st.undelete_report.as_mut().unwrap();
        let id = report.files[0].id.clone();
        let raw = format!("relative\\{}ع\u{0651}tail", "x".repeat(260));
        let changed = raw.replace("tail", "TAIL");
        report.files[0].original_path = Some(raw.clone());
        let selected = st.selected_undelete_ids.clone();
        assert!(st.toggle_undelete_preview(id.clone()));
        let open = st.recovery_text_action(Open).unwrap();
        assert!(st.apply_recovery_text_action(&open));
        let next = st.recovery_text_action(Next).unwrap();
        assert!(st.apply_recovery_text_action(&next));
        assert!(!st.apply_recovery_text_action(&next));
        let first = st.recovery_text_action(First).unwrap();
        assert!(st.apply_recovery_text_action(&first));
        assert!(!st.apply_recovery_text_action(&next));
        let back = st.recovery_text_action(Back).unwrap();
        assert!(st.apply_recovery_text_action(&back));
        assert!(!st.apply_recovery_text_action(&open));
        let reopen = st.recovery_text_action(Open).unwrap();
        assert!(st.apply_recovery_text_action(&reopen));
        let stale = st.recovery_text_action(Next).unwrap();
        assert_eq!(st.selected_undelete_ids, selected);

        // Same ID, byte length and page count. Equality is of exact raw text.
        st.undelete_report.as_mut().unwrap().files[0].original_path = Some(changed);
        assert!(!st.can_recovery_text_action(&stale));
        st.retire_stale_recovery_text();
        st.undelete_report.as_mut().unwrap().files[0].original_path = Some(raw);
        assert!(!st.apply_recovery_text_action(&stale));
        assert!(st.recovery_text_action(Open).is_none());
        assert_eq!(st.undelete_preview_id.as_deref(), Some(id.as_str()));
        assert_eq!(st.selected_undelete_ids, selected);

        assert!(st.toggle_undelete_preview(id.clone()));
        assert!(st.toggle_undelete_preview(id.clone()));
        let fresh = st.recovery_text_action(Open).unwrap();
        assert_ne!(fresh.revision, reopen.revision);
        assert!(st.apply_recovery_text_action(&fresh));
        assert!(!st.apply_recovery_text_action(&stale));

        let current = st.recovery_text_action(Next).unwrap();
        st.set_navigation_view(ActiveTab::Settings, st.transfer_subtab);
        assert!(!st.apply_recovery_text_action(&current));
        assert!(st.undelete_preview_id.is_none());
        assert_eq!(st.selected_undelete_ids, selected);
    }

    #[test]
    fn undelete_discards_a_stale_source_or_mismatched_scan_response() {
        let mut st = AppState::demo_preview(r"G:\FaddaData".into(), true);
        st.tab = ActiveTab::Undelete;
        let old_report = st.undelete_report.as_ref().unwrap().clone();
        st.undelete_preview_id = Some("mft-1042".into());
        st.undelete_activity = Some(UndeleteActivity::Scan {
            source_drive: "C".into(),
        });

        st.set_undelete_source_drive("X".into());
        assert!(st.selected_undelete_ids.is_empty());
        assert!(st.undelete_preview_id.is_none());
        st.apply_event(WorkerEvent::UndeleteScanned(Ok(old_report.clone())));
        assert!(!st.undelete_busy());
        assert!(st.undelete_report.is_none());
        assert!(st.undelete_entries_to_recover().is_empty());

        st.undelete_activity = Some(UndeleteActivity::Scan {
            source_drive: "X".into(),
        });
        st.apply_event(WorkerEvent::UndeleteScanned(Ok(old_report)));
        assert!(!st.undelete_busy());
        assert!(st.undelete_report.is_none());
        assert_eq!(st.undelete_status.as_ref().unwrap().tone, StatusTone::Error);
    }

    #[test]
    fn undelete_save_reports_the_submitted_destination_without_claiming_integrity() {
        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, false);
        st.undelete_activity = Some(UndeleteActivity::Save {
            destination: PathBuf::from(r"G:\Submitted"),
            selected_source_letter: None,
        });
        st.undelete_dest_dir = r"D:\Different".into();

        st.apply_event(WorkerEvent::UndeleteRecovered {
            ok_cnt: 1,
            uncertain_cnt: 0,
            fail_cnt: 0,
            first_error: None,
            single_saved_name: None,
        });

        assert!(!st.undelete_busy());
        let text = &st.undelete_status.as_ref().unwrap().text;
        assert!(!text.contains(r"G:\Submitted"));
        assert!(!text.contains(r"D:\Different"));
        assert_eq!(
            st.visible_recovery_save_details()
                .unwrap()
                .destination
                .as_deref(),
            Some(Path::new(r"G:\Submitted"))
        );
        assert!(text.contains("نسخة مستخرجة"));
        assert!(text.contains("ما اتقارنتش بالأصل"));
    }

    #[test]
    fn undelete_mixed_save_does_not_imply_an_original_match() {
        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, false);
        st.undelete_activity = Some(UndeleteActivity::Save {
            destination: PathBuf::from(r"G:\Submitted"),
            selected_source_letter: None,
        });
        st.apply_event(WorkerEvent::UndeleteRecovered {
            ok_cnt: 1,
            uncertain_cnt: 0,
            fail_cnt: 1,
            first_error: Some("synthetic write error".into()),
            single_saved_name: None,
        });
        let status = st.undelete_status.unwrap();
        assert_eq!(status.tone, StatusTone::Warning);
        assert!(status.text.contains("نسخة مستخرجة"));
        assert!(status.text.contains("ما اتقارنتش بالأصل"));
        assert!(status.text.contains("تعذّر حفظ 1"));
    }

    #[test]
    fn undelete_successful_uncertain_extraction_keeps_warning() {
        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, false);
        st.undelete_activity = Some(UndeleteActivity::Save {
            destination: PathBuf::from(r"G:\Submitted"),
            selected_source_letter: None,
        });
        let uncertain = RecoveryOutcome {
            entry_id: "synthetic-partial".into(),
            output_path: PathBuf::from(r"G:\Submitted\notes.txt"),
            bytes_written: 19,
            sha256: String::new(),
            recoverability: Recoverability::PartiallyOverwritten,
            message_ar: "unused test placeholder".into(),
        };
        st.apply_event(summarize_undelete_saves([Ok(uncertain.clone())]));
        let status = st.undelete_status.as_ref().unwrap();
        assert_eq!(status.tone, StatusTone::Warning);
        assert!(status.text.contains("اتحفظت 1 نسخة"));
        assert!(status.text.contains("منها 1 جزئية أو غير مؤكدة"));
        assert!(status.text.contains("ما اتقارنتش بالأصل"));
        assert!(!status.text.contains(r"G:\Submitted"));
        assert!(!status.text.contains("تعذّر حفظ"));

        st.undelete_activity = Some(UndeleteActivity::Save {
            destination: PathBuf::from(r"G:\Submitted"),
            selected_source_letter: None,
        });
        st.apply_event(summarize_undelete_saves([
            Ok(uncertain),
            Err("synthetic write failure".into()),
        ]));
        let mixed = st.undelete_status.as_ref().unwrap();
        assert_eq!(mixed.tone, StatusTone::Warning);
        assert!(mixed.text.contains("منها 1 جزئية أو غير مؤكدة"));
        assert!(mixed.text.contains("تعذّر حفظ 1"));
        assert_eq!(
            st.visible_recovery_save_details()
                .unwrap()
                .first_error
                .as_deref(),
            Some("synthetic write failure")
        );
    }

    #[test]
    fn undelete_saved_name_is_from_the_current_single_success_only() {
        use crate::layout::{build_scene, DrawCmd};

        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, false);
        st.tab = ActiveTab::Undelete;
        let submitted = r"G:\Intended";
        let save = |entry_id: &str, name: &str| RecoveryOutcome {
            entry_id: entry_id.into(),
            output_path: PathBuf::from("unexported-parent").join(name),
            bytes_written: 19,
            sha256: String::new(),
            recoverability: Recoverability::Recoverable,
            message_ar: "unused synthetic outcome".into(),
        };
        let renamed = save("notes.txt", "notes_1.txt");
        let start = |state: &mut AppState| {
            state.undelete_activity = Some(UndeleteActivity::Save {
                destination: PathBuf::from(submitted),
                selected_source_letter: None,
            });
        };
        let rendered = |state: &AppState, expected: &str| {
            build_scene(state, 640.0, 720.0, None, None)
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == expected))
        };

        start(&mut st);
        st.apply_event(summarize_undelete_saves([
            Ok(renamed.clone()),
            Err("synthetic write failure".into()),
        ]));
        assert!(rendered(&st, "اسم النسخة المحفوظة"));
        assert!(rendered(&st, "notes_1.txt"));
        assert!(!rendered(&st, "notes.txt"));
        assert!(!rendered(&st, &renamed.output_path.to_string_lossy()));
        assert_eq!(
            st.undelete_status.as_ref().unwrap().tone,
            StatusTone::Warning
        );
        assert!(rendered(&st, "synthetic write failure"));

        start(&mut st);
        assert!(!rendered(&st, "notes_1.txt"));
        st.apply_event(summarize_undelete_saves([
            Ok(save("other.txt", "other.txt")),
            Err("another synthetic write failure".into()),
        ]));
        assert!(rendered(&st, "other.txt"));
        assert!(!rendered(&st, "notes_1.txt"));

        start(&mut st);
        st.apply_event(summarize_undelete_saves([
            Ok(renamed.clone()),
            Ok(save("other.txt", "other.txt")),
        ]));
        assert!(!rendered(&st, "اسم النسخة المحفوظة"));
        assert!(!rendered(&st, "notes_1.txt"));
        assert!(!rendered(&st, "other.txt"));

        // An outcome with no active Save must not replace even the prior summary.
        let prior_status = st.undelete_status.clone();
        st.apply_event(summarize_undelete_saves([Ok(renamed)]));
        assert_eq!(st.undelete_status, prior_status);
        assert!(!rendered(&st, "اسم النسخة المحفوظة"));
    }

    #[test]
    fn recovery_save_selected_source_letter_is_frozen_at_request_not_current_picker() {
        let destination = PathBuf::from(r"G:\Submitted");
        for (raw, expected) in [
            ("c", Some('C')),
            ("Z", Some('Z')),
            ("", None),
            ("C:", None),
            ("AB", None),
            ("1", None),
            ("ع", None),
            (" C", None),
        ] {
            assert_eq!(
                UndeleteActivity::save_request(destination.clone(), raw),
                UndeleteActivity::Save {
                    destination: destination.clone(),
                    selected_source_letter: expected,
                }
            );
        }
        for ok in [false, true] {
            let mut state = AppState::demo_preview("synthetic".into(), false);
            state.undelete_source_drive = "C".into();
            state.note_undelete_enqueue(
                UndeleteActivity::save_request(destination.clone(), &state.undelete_source_drive),
                true,
            );
            state.set_undelete_source_drive("H".into());
            assert!(state.undelete_report.is_none());
            assert_eq!(
                state.undelete_activity,
                Some(UndeleteActivity::Save {
                    destination: destination.clone(),
                    selected_source_letter: Some('C'),
                })
            );
            // A different terminal cannot retire the typed accepted request.
            state.apply_event(WorkerEvent::UndeleteScanned(Err("wrong reply".into())));
            assert!(matches!(
                state.undelete_activity,
                Some(UndeleteActivity::Save {
                    selected_source_letter: Some('C'),
                    ..
                })
            ));
            state.apply_event(WorkerEvent::UndeleteRecovered {
                ok_cnt: usize::from(ok),
                uncertain_cnt: 0,
                fail_cnt: usize::from(!ok),
                first_error: (!ok).then(|| "synthetic failure".into()),
                single_saved_name: ok.then(|| "synthetic-name".into()),
            });
            let receipt = state
                .visible_recovery_save_details()
                .expect("bound receipt");
            assert_eq!(receipt.selected_source_letter, Some('C'));
            assert_eq!(receipt.destination.as_ref(), Some(&destination));
            assert_eq!(state.undelete_source_drive, "H");
            assert!(state.undelete_report.is_none());
            let prior_status = state.undelete_status.clone();
            state.apply_event(WorkerEvent::UndeleteRecovered {
                ok_cnt: 0,
                uncertain_cnt: 0,
                fail_cnt: 9,
                first_error: Some("unbound".into()),
                single_saved_name: None,
            });
            assert_eq!(state.undelete_status, prior_status);
            let receipt = state.visible_recovery_save_details().unwrap();
            assert_eq!(receipt.selected_source_letter, Some('C'));
            assert_eq!(receipt.destination.as_ref(), Some(&destination));

            state.note_undelete_enqueue(
                UndeleteActivity::Scan {
                    source_drive: "H".into(),
                },
                true,
            );
            assert!(state.visible_recovery_save_details().is_none());
            state.apply_event(WorkerEvent::UndeleteScanned(Err("new scan".into())));
            assert!(state.recovery_save_details.is_none());
        }

        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.undelete_source_drive = "H".into();
        state.note_undelete_enqueue(
            UndeleteActivity::save_request(destination.clone(), "invalid"),
            false,
        );
        assert!(!state.undelete_busy());
        assert!(state.visible_recovery_save_details().is_none());
        state.note_undelete_enqueue(
            UndeleteActivity::save_request(destination.clone(), "invalid"),
            true,
        );
        state.apply_event(WorkerEvent::UndeleteRecovered {
            ok_cnt: 0,
            uncertain_cnt: 0,
            fail_cnt: 1,
            first_error: Some("synthetic failure".into()),
            single_saved_name: None,
        });
        let receipt = state.visible_recovery_save_details().unwrap();
        assert_eq!(receipt.selected_source_letter, None);
        assert_eq!(receipt.destination, Some(destination));
    }

    #[test]
    fn undelete_save_reply_cannot_replace_an_unbound_or_other_typed_activity() {
        use crate::layout::{build_scene, DrawCmd};

        let unrelated = [
            None,
            Some(UndeleteActivity::Scan {
                source_drive: "C".into(),
            }),
            Some(UndeleteActivity::DiskHealth),
            Some(UndeleteActivity::VaultSnapshot),
            Some(UndeleteActivity::ByteBackup {
                source_drive: "C".into(),
            }),
        ];
        for activity in unrelated {
            let mut st = AppState::demo_preview("synthetic".into(), true);
            st.tab = ActiveTab::Undelete;
            st.undelete_subtab = UndeleteSubTab::Recovery;
            st.undelete_activity = activity.clone();
            let status = Some(StatusBanner {
                tone: StatusTone::Info,
                text: "synthetic current status".into(),
            });
            st.undelete_status = status.clone();
            let selected = st.selected_undelete_ids.clone();
            assert!(!selected.is_empty());
            let initial = st.undelete_report.as_ref().unwrap().files.len();
            for (ok_cnt, uncertain_cnt, fail_cnt) in [(2, 0, 0), (1, 1, 1), (0, 0, 2)] {
                st.apply_event(WorkerEvent::UndeleteRecovered {
                    ok_cnt,
                    uncertain_cnt,
                    fail_cnt,
                    first_error: Some("unbound synthetic error".into()),
                    single_saved_name: Some("unbound-synthetic.txt".into()),
                });
                assert_eq!(st.undelete_activity, activity);
                assert_eq!(st.undelete_status, status);
                assert_eq!(st.selected_undelete_ids, selected);
                assert_eq!(st.undelete_report.as_ref().unwrap().files.len(), initial);
                assert!(st.recovery_save_details.is_none());
                let scene = build_scene(&st, 640.0, 460.0, None, None);
                assert!(!scene.cmds.iter().any(|cmd| matches!(cmd,
                    DrawCmd::Text { text, .. }
                        if text.contains("اتحفظت ") || text.contains("تعذّر حفظ ")
                            || text.contains("unbound-synthetic.txt")
                            || text.contains("unbound synthetic error")
                )));
            }
        }
    }

    #[test]
    fn undelete_unbound_save_reply_preserves_a_prior_bound_receipt() {
        let mut st = AppState::demo_preview("synthetic".into(), true);
        st.undelete_activity = Some(UndeleteActivity::Save {
            destination: PathBuf::from(r"G:\Submitted"),
            selected_source_letter: None,
        });
        st.apply_event(WorkerEvent::UndeleteRecovered {
            ok_cnt: 1,
            uncertain_cnt: 1,
            fail_cnt: 1,
            first_error: Some("prior synthetic error".into()),
            single_saved_name: Some("prior-synthetic.txt".into()),
        });
        let saved_status = st.undelete_status.clone();
        let saved_details = st.recovery_save_details.clone().unwrap();
        let selected = st.selected_undelete_ids.clone();
        assert!(!selected.is_empty());
        assert_eq!(
            saved_details.destination.as_deref(),
            Some(Path::new(r"G:\Submitted"))
        );
        assert_eq!(
            saved_details.single_saved_name.as_deref(),
            Some("prior-synthetic.txt")
        );
        st.undelete_activity = Some(UndeleteActivity::Scan {
            source_drive: "C".into(),
        });
        st.apply_event(WorkerEvent::UndeleteRecovered {
            ok_cnt: 3,
            uncertain_cnt: 0,
            fail_cnt: 0,
            first_error: None,
            single_saved_name: None,
        });
        assert_eq!(
            st.undelete_activity,
            Some(UndeleteActivity::Scan {
                source_drive: "C".into(),
            })
        );
        assert_eq!(st.undelete_status, saved_status);
        assert_eq!(st.selected_undelete_ids, selected);
        let after = st.recovery_save_details.as_ref().unwrap();
        assert_eq!(after.status, saved_details.status);
        assert_eq!(after.destination, saved_details.destination);
        assert_eq!(after.single_saved_name, saved_details.single_saved_name);
        assert_eq!(after.first_error, saved_details.first_error);
        assert!(st.visible_recovery_save_details().is_none());
    }

    #[test]
    fn undelete_recovery_surfaces_exact_error_detail() {
        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, false);
        st.undelete_activity = Some(UndeleteActivity::Save {
            destination: PathBuf::from(r"G:\Submitted"),
            selected_source_letter: None,
        });
        st.selected_undelete_ids
            .insert("synthetic-selection".into());
        st.apply_event(WorkerEvent::UndeleteRecovered {
            ok_cnt: 0,
            uncertain_cnt: 0,
            fail_cnt: 2,
            first_error: Some("Access denied on \\\\.\\C:".into()),
            single_saved_name: None,
        });
        let banner = st.undelete_status.as_ref().expect("banner set");
        assert_eq!(banner.tone, StatusTone::Error);
        assert!(!banner.text.contains("Access denied"));
        let details = st.visible_recovery_save_details().unwrap();
        assert!(details
            .first_error
            .as_deref()
            .unwrap()
            .contains("Access denied"));
        assert_eq!(
            details.destination.as_deref(),
            Some(Path::new(r"G:\Submitted"))
        );
        assert!(st.selected_undelete_ids.contains("synthetic-selection"));
        assert!(!st.undelete_busy());
    }

    #[test]
    fn accepted_tree_rows_compact_only_large_backing_exact() {
        use fadda_core::FileCandidateCoverage;
        let unit = std::mem::size_of::<TreeNodeSummary>();
        let floor = 1_048_576;
        let owners = |rows: &[TreeNodeSummary]| {
            rows.iter()
                .map(|r| {
                    [
                        r.name.as_ptr() as usize,
                        r.name.capacity(),
                        r.full_path.as_os_str().as_encoded_bytes().as_ptr() as usize,
                        r.full_path.capacity(),
                    ]
                })
                .collect::<Vec<_>>()
        };
        let mut passed = 0;
        for (capacity, len, known, all_files, pack) in [
            (32usize, 19usize, true, false, false),
            (4096, 150, true, false, false),
            (131_072, 150, true, false, true),
            (131_072, 150, false, false, true),
            (131_072, 150, false, true, true),
        ] {
            let mut state = AppState::new("fabricated".into(), false, false, false);
            state.cleaner_drive = "G".into();
            state.inventory = Some(DriveInventoryReport {
                drive_letter: "G".into(),
                file_candidate_coverage: if known {
                    FileCandidateCoverage::RecordedBounded { retained: 150 }
                } else {
                    FileCandidateCoverage::RequiresFullAnalysis
                },
                ..Default::default()
            });
            state.tree_stack.push((10, "fabricated-parent".into()));
            state.selected_smart_ids.insert("inert-selection".into());
            let stack = state.tree_stack.clone();
            let selection = state.selected_smart_ids.clone();
            let WorkerCmd::TreeChildren { request_id, .. } = state.request_tree_children(10) else {
                unreachable!()
            };
            let mut rows = Vec::with_capacity(capacity);
            for i in 0..len {
                let is_dir = !all_files && i.is_multiple_of(2);
                rows.push(TreeNodeSummary {
                    frn: if is_dir { 10 + i as u64 } else { 0 },
                    parent_frn: 10,
                    name: format!("fabricated-{i}"),
                    full_path: PathBuf::from(format!("fabricated-مسار-{i}")),
                    size_bytes: i as u64 + 1,
                    pct_of_drive: if i.is_multiple_of(3) {
                        None
                    } else {
                        Some(i as f32)
                    },
                    file_count: 1,
                    is_dir,
                    mtime_secs: i as u64,
                });
            }
            let cap = rows.capacity();
            let ptr = rows.as_ptr();
            let expected: Vec<_> = rows.iter().filter(|r| r.is_dir || known).cloned().collect();
            let expected_owners: Vec<_> = rows
                .iter()
                .filter(|r| r.is_dir || known)
                .map(|r| {
                    [
                        r.name.as_ptr() as usize,
                        r.name.capacity(),
                        r.full_path.as_os_str().as_encoded_bytes().as_ptr() as usize,
                        r.full_path.capacity(),
                    ]
                })
                .collect();
            assert_eq!((cap - expected.len()) * unit >= floor, pack);
            state.apply_event(WorkerEvent::TreeChildrenLoaded {
                request_id,
                projection: TreeChildrenProjection {
                    rows,
                    tracked_count: Some(len),
                },
            });
            assert_eq!(state.tree_nodes, expected);
            for (a, b) in state.tree_nodes.iter().zip(&expected) {
                assert_eq!(a.full_path.as_os_str(), b.full_path.as_os_str());
                assert_eq!(
                    a.pct_of_drive.map(f32::to_bits),
                    b.pct_of_drive.map(f32::to_bits)
                );
            }
            assert_eq!(owners(&state.tree_nodes), expected_owners);
            assert_eq!(state.tree_tracked_count, known.then_some(len));
            assert!(!state.tree_loading);
            assert_eq!(state.tree_stack, stack);
            assert_eq!(state.selected_smart_ids, selection);
            if pack {
                assert!(state.tree_nodes.capacity() < cap);
                assert_ne!(state.tree_nodes.as_ptr(), ptr);
            } else {
                assert_eq!(state.tree_nodes.capacity(), cap);
                assert_eq!(state.tree_nodes.as_ptr(), ptr);
            }
            let accepted_cap = state.tree_nodes.capacity();
            let accepted_ptr = state.tree_nodes.as_ptr();
            state.apply_event(WorkerEvent::TreeChildrenLoaded {
                request_id,
                projection: TreeChildrenProjection {
                    rows: Vec::new(),
                    tracked_count: Some(0),
                },
            });
            assert_eq!(state.tree_nodes, expected);
            assert_eq!(state.tree_nodes.capacity(), accepted_cap);
            assert_eq!(state.tree_nodes.as_ptr(), accepted_ptr);
            assert_eq!(owners(&state.tree_nodes), expected_owners);
            assert_eq!(state.tree_tracked_count, known.then_some(len));
            assert!(!state.tree_loading);
            passed += 1;
        }
        assert_eq!(passed, 5);
        println!("TREE_RETAINED_PRODUCT_GATE cases={passed}/5 exact_filter_order_coverage=true moved_owners=true stale_ignored=true no_worker=true");
    }

    #[test]
    fn local_drive_reset_releases_only_large_empty_analyzed_backing() {
        let unit = std::mem::size_of::<AnalyzedItem>();
        let floor = 1_048_576usize;
        let large = floor.div_ceil(unit) + 1;
        let owners = |rows: &[AnalyzedItem]| {
            rows.iter()
                .map(|row| {
                    (
                        row.path.as_os_str().as_encoded_bytes().as_ptr() as usize,
                        row.reason_ar.as_ptr() as usize,
                        row.rule_id.as_ref().unwrap().as_ptr() as usize,
                    )
                })
                .collect::<Vec<_>>()
        };
        let mut passed = 0;
        for (cap, route, is_initial, retire, release) in [
            (large, 0usize, false, true, true),
            (large, 1, false, true, true),
            (large, 2, true, true, true),
            (32, 0, false, true, false),
            (large, 2, false, false, false),
        ] {
            let mut state = AppState::new("fabricated".into(), false, false, false);
            state.cleaner_drive = "G".into();
            state.undelete_source_drive = "C".into();
            state.appmove_target_drive = "D".into();
            state.analyzed_items = Vec::with_capacity(cap);
            for i in 0..2 {
                state.analyzed_items.push(AnalyzedItem {
                    path: PathBuf::from(format!("fabricated-row-{i}")),
                    size_bytes: 1_048_576,
                    file_count: 1,
                    tier: VerdictTier::Review,
                    rule_id: Some("fixture_rule".into()),
                    owner_app: None,
                    reason_ar: "مراجعة تجريبية".into(),
                    reason_en: "synthetic".into(),
                    ai: None,
                    netref: fadda_core::NetRefVerdict::default(),
                    selected: false,
                });
            }
            state.summary = Some(UiSummary::from_items(
                &state.analyzed_items,
                0,
                false,
                None,
                None,
                None,
            ));
            state.tree_stack.push((10, "fabricated-parent".into()));
            state.tree_loading = true;
            state.tree_tracked_count = Some(1);
            let selected_path = PathBuf::from("fabricated-selection");
            state.selected_safe_paths.insert(selected_path);
            state.completed_clean_scan = Some(7);
            state.selected_smart_ids.insert("inert-selection".into());
            let before_owners = owners(&state.analyzed_items);
            let rows = format!("{:?}", state.analyzed_items);
            let summary = format!("{:?}", state.summary);
            let before_cap = state.analyzed_items.capacity();
            let before_ptr = state.analyzed_items.as_ptr();
            let request = state.tree_request_id;
            let smart = state.selected_smart_ids.clone();
            let drives = match route {
                0 => Vec::new(),
                1 => vec![archive_test_drive("C"), archive_test_drive("D")],
                _ => vec![
                    archive_test_drive("C"),
                    archive_test_drive("G"),
                    archive_test_drive("D"),
                ],
            };
            state.apply_drives(drives, is_initial);
            assert_eq!(state.selected_smart_ids, smart);
            if retire {
                assert!(state.analyzed_items.is_empty());
                assert!(state.summary.is_none());
                assert!(state.tree_stack.is_empty() && state.tree_nodes.is_empty());
                assert!(state.selected_safe_paths.is_empty());
                assert_eq!(state.completed_clean_scan, None);
                assert_eq!(state.tree_request_id, request.wrapping_add(1));
                assert!(!state.tree_loading);
                assert_eq!(state.tree_tracked_count, None);
                if release {
                    assert!(before_cap * unit >= floor);
                    assert_eq!(state.analyzed_items.capacity(), 0);
                } else {
                    assert!(before_cap * unit < floor);
                    assert_eq!(state.analyzed_items.capacity(), before_cap);
                    assert_eq!(state.analyzed_items.as_ptr(), before_ptr);
                }
            } else {
                assert_eq!(state.analyzed_items.len(), 2);
                assert_eq!(state.analyzed_items.capacity(), before_cap);
                assert_eq!(state.analyzed_items.as_ptr(), before_ptr);
                assert_eq!(format!("{:?}", state.analyzed_items), rows);
                assert_eq!(format!("{:?}", state.summary), summary);
                assert_eq!(owners(&state.analyzed_items), before_owners);
                assert_eq!(state.tree_request_id, request);
                assert!(state.tree_loading);
                assert_eq!(state.tree_tracked_count, Some(1));
                assert_eq!(state.completed_clean_scan, Some(7));
                assert_eq!(state.selected_safe_paths.len(), 1);
            }
            passed += 1;
        }
        assert_eq!(passed, 5);
        println!("ANALYZED_LOCAL_RESET_GATE cases={passed}/5 exact_retirement=true nonretired_owners=true small_unchanged=true no_worker=true");
    }
}
