//! Cross-platform UI state, backend trait, and asynchronous worker protocol for Fadda.
//!
//! All disk, MFT, USN, registry, move, and undelete work runs on a dedicated worker thread
//! so the Win32 + Direct2D UI thread stays 100% responsive and idles at 0% CPU.

use crate::UiSummary;
use fadda_core::{drives::NativeDriveInfo, AnalyzedItem, FaddaSettings, VerdictTier};
use fadda_mover::{DetectedApp, MoveOutcome};
use fadda_undelete::{
    DeletedFileEntry, PayloadLocation, Recoverability, RecoveryOutcome, ScanSource,
    UndeleteScanReport,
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

/// Backend interface connecting the pure-Rust native GUI to the real Rust engines.
pub trait DesktopGuiBackend: Send {
    fn list_drives(&mut self) -> Vec<NativeDriveInfo>;
    fn storage_root_display(&self) -> String;
    fn has_quarantine_items(&self) -> bool;
    fn on_analyze(&mut self, drive_letter: &str) -> (UiSummary, Vec<AnalyzedItem>);
    fn on_delete_safe(&mut self) -> ActionResult;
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Cleaner,
    AppMove,
    Undelete,
    Settings,
}

impl ActiveTab {
    pub const ALL: [ActiveTab; 4] = [
        ActiveTab::Cleaner,
        ActiveTab::AppMove,
        ActiveTab::Undelete,
        ActiveTab::Settings,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Cleaner => 0,
            Self::AppMove => 1,
            Self::Undelete => 2,
            Self::Settings => 3,
        }
    }

    pub fn label_ar(self) -> &'static str {
        match self {
            Self::Cleaner => "تنظيف القرص",
            Self::AppMove => "نقل البرامج",
            Self::Undelete => "استعادة المحذوف",
            Self::Settings => "الإعدادات",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Cleaner => "cleaner",
            Self::AppMove => "appmove",
            Self::Undelete => "undelete",
            Self::Settings => "settings",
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

pub enum WorkerCmd {
    Init,
    RefreshDrives,
    Analyze(String),
    DeleteSafe,
    Undo,
    DiscoverApps,
    MoveApp {
        source_path: PathBuf,
        app_name: String,
        target_drive: String,
    },
    RestoreApp(String),
    UndeleteQuick(String),
    UndeleteDeep(String),
    UndeleteRecover {
        entries: Vec<DeletedFileEntry>,
        dest_dir: PathBuf,
    },
    UpdateSettings {
        refpack_enabled: bool,
        live_query_opt_in: bool,
    },
}

pub enum WorkerEvent {
    Initialized {
        drives: Vec<NativeDriveInfo>,
        has_quarantine: bool,
    },
    Drives(Vec<NativeDriveInfo>),
    Analyzed {
        summary: UiSummary,
        items: Vec<AnalyzedItem>,
        has_quarantine: bool,
    },
    DeletedSafe {
        result: ActionResult,
        drives: Vec<NativeDriveInfo>,
        has_quarantine: bool,
    },
    Undone {
        result: ActionResult,
        drives: Vec<NativeDriveInfo>,
        has_quarantine: bool,
    },
    AppsDiscovered(Vec<DetectedApp>),
    AppMoved {
        result: Result<MoveOutcome, String>,
        apps: Vec<DetectedApp>,
        drives: Vec<NativeDriveInfo>,
    },
    AppRestored {
        result: Result<MoveOutcome, String>,
        apps: Vec<DetectedApp>,
        drives: Vec<NativeDriveInfo>,
    },
    UndeleteScanned(Result<UndeleteScanReport, String>),
    UndeleteRecovered {
        ok_cnt: usize,
        fail_cnt: usize,
        first_error: Option<String>,
    },
}

pub fn spawn_worker<F>(
    mut backend: Box<dyn DesktopGuiBackend>,
    notify_ui: F,
) -> (Sender<WorkerCmd>, Receiver<WorkerEvent>)
where
    F: Fn() + Send + 'static,
{
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
    let (evt_tx, evt_rx) = mpsc::channel::<WorkerEvent>();

    std::thread::spawn(move || {
        while let Ok(cmd) = cmd_rx.recv() {
            let evt = match cmd {
                WorkerCmd::Init => {
                    let drives = backend.list_drives();
                    let has_quarantine = backend.has_quarantine_items();
                    Some(WorkerEvent::Initialized {
                        drives,
                        has_quarantine,
                    })
                }
                WorkerCmd::RefreshDrives => Some(WorkerEvent::Drives(backend.list_drives())),
                WorkerCmd::Analyze(drive) => {
                    let (summary, mut items) = backend.on_analyze(&drive);
                    items.retain(|i| matches!(i.tier, VerdictTier::Safe));
                    items.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                    let has_quarantine = backend.has_quarantine_items();
                    Some(WorkerEvent::Analyzed {
                        summary,
                        items,
                        has_quarantine,
                    })
                }
                WorkerCmd::DeleteSafe => {
                    let result = backend.on_delete_safe();
                    let drives = backend.list_drives();
                    let has_quarantine = backend.has_quarantine_items();
                    Some(WorkerEvent::DeletedSafe {
                        result,
                        drives,
                        has_quarantine,
                    })
                }
                WorkerCmd::Undo => {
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
                    let mut apps = backend.discover_apps(None);
                    apps.retain(|a| a.is_movable || a.is_moved);
                    apps.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                    Some(WorkerEvent::AppsDiscovered(apps))
                }
                WorkerCmd::MoveApp {
                    source_path,
                    app_name,
                    target_drive,
                } => {
                    let result = backend.move_app(&source_path, &app_name, &target_drive);
                    let mut apps = backend.discover_apps(None);
                    apps.retain(|a| a.is_movable || a.is_moved);
                    apps.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                    let drives = backend.list_drives();
                    Some(WorkerEvent::AppMoved {
                        result,
                        apps,
                        drives,
                    })
                }
                WorkerCmd::RestoreApp(id) => {
                    let result = backend.restore_app(&id);
                    let mut apps = backend.discover_apps(None);
                    apps.retain(|a| a.is_movable || a.is_moved);
                    apps.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                    let drives = backend.list_drives();
                    Some(WorkerEvent::AppRestored {
                        result,
                        apps,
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
                WorkerCmd::UndeleteRecover { entries, dest_dir } => {
                    let mut ok_cnt = 0usize;
                    let mut fail_cnt = 0usize;
                    let mut first_error: Option<String> = None;
                    for entry in &entries {
                        match backend.undelete_recover(entry, &dest_dir) {
                            Ok(_) => ok_cnt += 1,
                            Err(err) => {
                                fail_cnt += 1;
                                if first_error.is_none() {
                                    first_error = Some(err);
                                }
                            }
                        }
                    }
                    Some(WorkerEvent::UndeleteRecovered {
                        ok_cnt,
                        fail_cnt,
                        first_error,
                    })
                }
                WorkerCmd::UpdateSettings {
                    refpack_enabled,
                    live_query_opt_in,
                } => {
                    let s = backend.settings();
                    s.refpack_enabled = refpack_enabled;
                    s.live_query_opt_in = live_query_opt_in;
                    None
                }
            };
            if let Some(ev) = evt {
                let _ = evt_tx.send(ev);
                notify_ui();
            }
        }
    });

    (cmd_tx, evt_rx)
}

/// Complete UI state rendered by the Direct2D layout engine.
#[derive(Debug, Clone)]
pub struct AppState {
    pub tab: ActiveTab,
    pub theme: ThemeMode,
    pub is_elevated: bool,
    pub storage_root_display: String,
    pub refpack_enabled: bool,
    pub live_query_opt_in: bool,

    pub drives: Vec<NativeDriveInfo>,
    pub drives_loaded: bool,
    pub drives_busy: bool,

    // Cleaner
    pub cleaner_drive: String,
    pub cleaner_busy: bool,
    pub summary: Option<UiSummary>,
    pub analyzed_items: Vec<AnalyzedItem>,
    pub expanded_item_idx: Option<usize>,
    pub confirm_clean: bool,
    pub can_undo: bool,
    pub cleaner_status: Option<StatusBanner>,

    // AppMove
    pub apps: Vec<DetectedApp>,
    pub apps_loaded: bool,
    pub apps_busy: bool,
    pub appmove_target_drive: String,
    pub pending_move_idx: Option<usize>,
    pub appmove_status: Option<StatusBanner>,

    // Undelete
    pub undelete_source_drive: String,
    pub undelete_dest_dir: String,
    pub undelete_busy: bool,
    pub undelete_report: Option<UndeleteScanReport>,
    pub selected_undelete_ids: HashSet<String>,
    pub undelete_status: Option<StatusBanner>,

    // Global banner / scroll / spinner animation phase
    pub global_banner: Option<StatusBanner>,
    pub scroll_offsets: [f32; 4],
    pub anim_tick: u32,
}

impl AppState {
    pub fn new(
        storage_root_display: String,
        refpack_enabled: bool,
        live_query_opt_in: bool,
        is_elevated: bool,
    ) -> Self {
        Self {
            tab: ActiveTab::Cleaner,
            theme: ThemeMode::Light,
            is_elevated,
            storage_root_display,
            refpack_enabled,
            live_query_opt_in,
            drives: Vec::new(),
            drives_loaded: false,
            drives_busy: true,
            cleaner_drive: "C".into(),
            cleaner_busy: false,
            summary: None,
            analyzed_items: Vec::new(),
            expanded_item_idx: None,
            confirm_clean: false,
            can_undo: false,
            cleaner_status: None,
            apps: Vec::new(),
            apps_loaded: false,
            apps_busy: false,
            appmove_target_drive: "G".into(),
            pending_move_idx: None,
            appmove_status: None,
            undelete_source_drive: "C".into(),
            undelete_dest_dir: r"G:\FaddaRecovered".into(),
            undelete_busy: false,
            undelete_report: None,
            selected_undelete_ids: HashSet::new(),
            undelete_status: None,
            global_banner: None,
            scroll_offsets: [0.0; 4],
            anim_tick: 0,
        }
    }

    pub fn is_any_busy(&self) -> bool {
        self.drives_busy || self.cleaner_busy || self.apps_busy || self.undelete_busy
    }

    pub fn current_scroll(&self) -> f32 {
        self.scroll_offsets[self.tab.index()]
    }

    pub fn set_current_scroll(&mut self, offset: f32) {
        self.scroll_offsets[self.tab.index()] = offset.max(0.0);
    }

    pub fn apply_drives(&mut self, drives: Vec<NativeDriveInfo>, is_initial: bool) {
        self.drives = drives;
        self.drives_loaded = true;
        self.drives_busy = false;
        if self.drives.is_empty() {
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

        if is_initial || !has_letter(&self.cleaner_drive) {
            self.cleaner_drive = sys_letter.clone();
        }
        if is_initial || !has_letter(&self.undelete_source_drive) {
            self.undelete_source_drive = sys_letter;
        }
        if is_initial || !has_letter(&self.appmove_target_drive) {
            self.appmove_target_drive = default_non_c_drive(&self.drives, &self.cleaner_drive);
        }
        if is_initial {
            let safe_dst = default_non_c_drive(&self.drives, &self.undelete_source_drive);
            self.undelete_dest_dir = format!(r"{safe_dst}:\FaddaRecovered");
        }
    }

    pub fn apply_event(&mut self, ev: WorkerEvent) {
        match ev {
            WorkerEvent::Initialized {
                drives,
                has_quarantine,
            } => {
                self.apply_drives(drives, true);
                self.can_undo = has_quarantine;
            }
            WorkerEvent::Drives(drives) => {
                self.apply_drives(drives, false);
            }
            WorkerEvent::Analyzed {
                summary,
                items,
                has_quarantine,
            } => {
                self.cleaner_busy = false;
                self.confirm_clean = false;
                self.expanded_item_idx = None;
                self.cleaner_status = None;
                self.summary = Some(summary);
                self.analyzed_items = items;
                self.can_undo = has_quarantine;
            }
            WorkerEvent::DeletedSafe {
                result,
                drives,
                has_quarantine,
            } => {
                self.cleaner_busy = false;
                self.confirm_clean = false;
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
            WorkerEvent::Undone {
                result,
                drives,
                has_quarantine,
            } => {
                self.cleaner_busy = false;
                self.cleaner_status = Some(StatusBanner::from_action(&result));
                self.can_undo = has_quarantine;
                self.apply_drives(drives, false);
            }
            WorkerEvent::AppsDiscovered(apps) => {
                self.apps_busy = false;
                self.apps_loaded = true;
                self.apps = apps;
                self.pending_move_idx = None;
            }
            WorkerEvent::AppMoved {
                result,
                apps,
                drives,
            } => {
                self.apps_busy = false;
                self.pending_move_idx = None;
                self.apps = apps;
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
                apps,
                drives,
            } => {
                self.apps_busy = false;
                self.apps = apps;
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
                self.undelete_busy = false;
                self.selected_undelete_ids.clear();
                match res {
                    Ok(rep) => {
                        self.undelete_status = Some(StatusBanner {
                            tone: StatusTone::Info,
                            text: format!(
                                "اكتمل الفحص ({} ms) — قابل للاستعادة: {} • جزئي: {}",
                                rep.elapsed_ms, rep.recoverable_count, rep.partial_count
                            ),
                        });
                        self.undelete_report = Some(rep);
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
                fail_cnt,
                first_error,
            } => {
                self.undelete_busy = false;
                if ok_cnt > 0 && fail_cnt == 0 {
                    self.selected_undelete_ids.clear();
                    self.undelete_status = Some(StatusBanner {
                        tone: StatusTone::Success,
                        text: format!(
                            "تمت استعادة {ok_cnt} ملف بنجاح إلى {}",
                            self.undelete_dest_dir
                        ),
                    });
                } else if ok_cnt > 0 && fail_cnt > 0 {
                    let detail = first_error
                        .as_deref()
                        .map(|e| format!(" — {e}"))
                        .unwrap_or_default();
                    self.undelete_status = Some(StatusBanner {
                        tone: StatusTone::Warning,
                        text: format!("تمت استعادة {ok_cnt} ملف وتعذّر {fail_cnt}{detail}"),
                    });
                } else {
                    let detail =
                        first_error.unwrap_or_else(|| "تأكد من الصلاحيات وقرص الحفظ المختلف".into());
                    self.undelete_status = Some(StatusBanner {
                        tone: StatusTone::Error,
                        text: format!("تعذّرت استعادة {fail_cnt} ملف: {detail}"),
                    });
                }
            }
        }
    }

    pub fn set_undelete_source_drive(&mut self, drive: String) {
        self.undelete_source_drive = drive.clone();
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
                category: "Development".into(),
                drive_letter: "C".into(),
                original_drive_letter: "C".into(),
                install_path: PathBuf::from(
                    r"C:\Users\User\AppData\Local\Programs\Microsoft VS Code",
                ),
                size_bytes: 1_240 * 1024 * 1024,
                file_count: 4920,
                is_movable: true,
                block_reason_ar: None,
                is_moved: false,
                moved_to_path: None,
                moved_at: None,
                junction_active: false,
                is_running: false,
            },
            DetectedApp {
                id: "blender".into(),
                name: "Blender 4.2".into(),
                publisher: "Blender Foundation".into(),
                category: "Design".into(),
                drive_letter: "G".into(),
                original_drive_letter: "C".into(),
                install_path: PathBuf::from(r"C:\Program Files\Blender Foundation\Blender 4.2"),
                size_bytes: 980 * 1024 * 1024,
                file_count: 2340,
                is_movable: false,
                block_reason_ar: None,
                is_moved: true,
                moved_to_path: Some(PathBuf::from(r"G:\FaddaApps\Blender 4.2")),
                moved_at: Some("2026-12-01".into()),
                junction_active: true,
                is_running: false,
            },
            DetectedApp {
                id: "obs".into(),
                name: "OBS Studio".into(),
                publisher: "OBS Project".into(),
                category: "Media".into(),
                drive_letter: "C".into(),
                original_drive_letter: "C".into(),
                install_path: PathBuf::from(r"C:\Program Files\obs-studio"),
                size_bytes: 465 * 1024 * 1024,
                file_count: 1120,
                is_movable: true,
                block_reason_ar: None,
                is_moved: false,
                moved_to_path: None,
                moved_at: None,
                junction_active: false,
                is_running: false,
            },
        ];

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
                note_ar: "جميع القطاعات سليمة".into(),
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
                note_ar: "جميع القطاعات سليمة".into(),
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
                note_ar: "تم الكتابة فوق 5% من القطاعات".into(),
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
            scope_note_ar: "فحص للقراءة فقط لسجل NTFS $MFT".into(),
        });
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn deleted_safe_respects_real_quarantine_and_error_tone() {
        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, true);
        st.apply_event(WorkerEvent::Initialized {
            drives: vec![],
            has_quarantine: true,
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
    fn undelete_recovery_surfaces_exact_error_detail() {
        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, false);
        st.apply_event(WorkerEvent::UndeleteRecovered {
            ok_cnt: 0,
            fail_cnt: 2,
            first_error: Some("Access denied on \\\\.\\C:".into()),
        });
        let banner = st.undelete_status.as_ref().expect("banner set");
        assert_eq!(banner.tone, StatusTone::Error);
        assert!(banner.text.contains("Access denied"));
    }
}
