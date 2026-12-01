//! Pure-Rust Native Windows Desktop GUI (`egui` / `eframe`) for Fadda.
//!
//! Fast, non-blocking macOS-style interface:
//! - All disk/registry/scan/move operations run on a background worker thread so the UI never freezes.
//! - Automatic smart filtering: only actionable safe items and movable apps are shown.
//! - Native Windows UAC elevation support (`runas`) built in.

use crate::arabic_rtl::shape_arabic_rtl as ar;
use crate::UiSummary;
use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Vec2};
use fadda_core::{drives::NativeDriveInfo, AnalyzedItem, FaddaSettings, VerdictTier};
use fadda_mover::{DetectedApp, MoveOutcome};
use fadda_undelete::{
    validate_recovery_destination, DeletedFileEntry, Recoverability, RecoveryOutcome,
    UndeleteScanReport,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

#[cfg(windows)]
#[allow(clippy::upper_case_acronyms)]
mod win_elevation {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    type HANDLE = *mut core::ffi::c_void;
    type BOOL = i32;
    type DWORD = u32;
    type HWND = *mut core::ffi::c_void;
    type HINSTANCE = *mut core::ffi::c_void;

    const TOKEN_QUERY: DWORD = 0x0008;
    const TOKEN_ELEVATION_CLASS: DWORD = 20;
    const SW_SHOWNORMAL: i32 = 1;

    #[repr(C)]
    struct TokenElevation {
        token_is_elevated: DWORD,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> HANDLE;
        fn CloseHandle(h: HANDLE) -> BOOL;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(
            process_handle: HANDLE,
            desired_access: DWORD,
            token_handle: *mut HANDLE,
        ) -> BOOL;
        fn GetTokenInformation(
            token_handle: HANDLE,
            token_information_class: DWORD,
            token_information: *mut core::ffi::c_void,
            token_information_length: DWORD,
            return_length: *mut DWORD,
        ) -> BOOL;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: HWND,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> HINSTANCE;
    }

    fn to_wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn is_elevated() -> bool {
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevation = TokenElevation {
                token_is_elevated: 0,
            };
            let mut ret_len: DWORD = 0;
            let ok = GetTokenInformation(
                token,
                TOKEN_ELEVATION_CLASS,
                (&mut elevation as *mut TokenElevation).cast(),
                std::mem::size_of::<TokenElevation>() as DWORD,
                &mut ret_len,
            );
            CloseHandle(token);
            ok != 0 && elevation.token_is_elevated != 0
        }
    }

    pub fn relaunch_as_admin() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let verb = to_wide(OsStr::new("runas"));
        let file = to_wide(exe.as_os_str());
        let rc = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            ) as isize
        };
        if rc > 32 {
            Ok(())
        } else {
            Err("تم إلغاء صلاحية المسؤول".into())
        }
    }
}

#[cfg(not(windows))]
mod win_elevation {
    pub fn is_elevated() -> bool {
        false
    }
    pub fn relaunch_as_admin() -> Result<(), String> {
        Err("متاح على Windows فقط".into())
    }
}

#[derive(Clone, Copy)]
struct Palette {
    bg: Color32,
    toolbar: Color32,
    card: Color32,
    border: Color32,
    hairline: Color32,
    track: Color32,
    pill_active: Color32,
    ink: Color32,
    muted: Color32,
    blue: Color32,
    safe_bg: Color32,
    safe_fg: Color32,
    review_bg: Color32,
    review_fg: Color32,
    danger_bg: Color32,
    danger_fg: Color32,
    ghost_bg: Color32,
}

impl Palette {
    fn light() -> Self {
        Self {
            bg: Color32::from_rgb(245, 245, 247),
            toolbar: Color32::from_rgb(251, 251, 253),
            card: Color32::WHITE,
            border: Color32::from_rgb(229, 229, 234),
            hairline: Color32::from_rgb(235, 235, 240),
            track: Color32::from_rgb(236, 236, 240),
            pill_active: Color32::WHITE,
            ink: Color32::from_rgb(24, 24, 27),
            muted: Color32::from_rgb(113, 113, 122),
            blue: Color32::from_rgb(0, 122, 255),
            safe_bg: Color32::from_rgb(232, 248, 236),
            safe_fg: Color32::from_rgb(26, 135, 58),
            review_bg: Color32::from_rgb(255, 244, 229),
            review_fg: Color32::from_rgb(184, 98, 0),
            danger_bg: Color32::from_rgb(253, 236, 236),
            danger_fg: Color32::from_rgb(209, 43, 43),
            ghost_bg: Color32::from_rgb(242, 242, 247),
        }
    }

    fn dark() -> Self {
        Self {
            bg: Color32::from_rgb(28, 28, 30),
            toolbar: Color32::from_rgb(34, 34, 36),
            card: Color32::from_rgb(44, 44, 46),
            border: Color32::from_rgb(58, 58, 60),
            hairline: Color32::from_rgb(54, 54, 58),
            track: Color32::from_rgb(50, 50, 54),
            pill_active: Color32::from_rgb(72, 72, 76),
            ink: Color32::from_rgb(245, 245, 247),
            muted: Color32::from_rgb(152, 152, 157),
            blue: Color32::from_rgb(10, 132, 255),
            safe_bg: Color32::from_rgb(28, 56, 38),
            safe_fg: Color32::from_rgb(64, 212, 110),
            review_bg: Color32::from_rgb(64, 48, 24),
            review_fg: Color32::from_rgb(255, 179, 64),
            danger_bg: Color32::from_rgb(68, 30, 32),
            danger_fg: Color32::from_rgb(255, 92, 88),
            ghost_bg: Color32::from_rgb(56, 56, 60),
        }
    }
}

fn card_frame(p: Palette) -> egui::Frame {
    egui::Frame::none()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(Rounding::same(16.0))
        .inner_margin(egui::Margin::same(0.0))
}

fn hairline(ui: &mut egui::Ui, p: Palette) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.hairline);
}

fn pill_primary(label: &str, p: Palette, enabled: bool) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(ar(label))
            .size(13.5)
            .strong()
            .color(if enabled { Color32::WHITE } else { p.muted }),
    )
    .fill(if enabled { p.blue } else { p.track })
    .stroke(Stroke::NONE)
    .rounding(Rounding::same(18.0))
    .min_size(Vec2::new(104.0, 34.0))
}

fn pill_ghost(label: &str, p: Palette) -> egui::Button<'static> {
    egui::Button::new(RichText::new(ar(label)).size(13.5).color(p.ink))
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(Rounding::same(18.0))
        .min_size(Vec2::new(88.0, 34.0))
}

fn pill_small(label: &str, bg: Color32, fg: Color32) -> egui::Button<'static> {
    egui::Button::new(RichText::new(ar(label)).size(12.0).strong().color(fg))
        .fill(bg)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(14.0))
        .min_size(Vec2::new(56.0, 26.0))
}

fn badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    egui::Frame::none()
        .fill(bg)
        .rounding(Rounding::same(10.0))
        .inner_margin(egui::Margin::symmetric(9.0, 3.0))
        .show(ui, |ui| {
            ui.label(RichText::new(ar(text)).size(11.0).strong().color(fg));
        });
}

fn app_avatar(ui: &mut egui::Ui, letter: &str, category: &str) {
    let color = match category {
        "game" => Color32::from_rgb(124, 58, 237),
        "creative" => Color32::from_rgb(236, 72, 153),
        "dev" => Color32::from_rgb(0, 122, 255),
        _ => Color32::from_rgb(52, 199, 89),
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, Rounding::same(7.0), color);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        letter,
        egui::FontId::proportional(13.0),
        Color32::WHITE,
    );
}

fn toggle_switch(ui: &mut egui::Ui, on: &mut bool, p: Palette) -> egui::Response {
    let desired = Vec2::new(38.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let how_on = ui.ctx().animate_bool_responsive(resp.id, *on);
    let bg = if *on { p.safe_fg } else { p.border };
    let r = rect.height() * 0.5;
    ui.painter().rect_filled(rect, Rounding::same(r), bg);
    let cx = egui::lerp((rect.left() + r)..=(rect.right() - r), how_on);
    let center = egui::pos2(cx, rect.center().y);
    ui.painter().circle_filled(center, r - 2.5, Color32::WHITE);
    resp
}

fn rtl_row<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), ui.spacing().interact_size.y),
        egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
        content,
    )
    .inner
}

// Diagnostic captures come from this application's own rendered framebuffer,
// never the user's screen. BMP avoids adding any image encoder/runtime.
fn save_framebuffer(path: &Path, image: &egui::ColorImage) -> std::io::Result<()> {
    use std::io::Write;
    let width = image.size[0] as u32;
    let height = image.size[1] as u32;
    let size = width * height * 4;
    let mut file = std::fs::File::create(path)?;
    file.write_all(b"BM")?;
    file.write_all(&(54 + size).to_le_bytes())?;
    file.write_all(&[0; 4])?;
    file.write_all(&54u32.to_le_bytes())?;
    file.write_all(&40u32.to_le_bytes())?;
    file.write_all(&width.to_le_bytes())?;
    file.write_all(&height.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?;
    file.write_all(&32u16.to_le_bytes())?;
    file.write_all(&[0; 24])?;
    for row in image.pixels.chunks_exact(width as usize).rev() {
        for pixel in row {
            file.write_all(&[pixel.b(), pixel.g(), pixel.r(), 255])?;
        }
    }
    Ok(())
}

/// Backend interface connecting the native `egui/eframe` GUI to the real Rust engines.
pub trait DesktopGuiBackend: Send {
    fn list_drives(&mut self) -> Vec<NativeDriveInfo>;
    fn storage_root_display(&self) -> String;
    fn on_analyze(&mut self, drive_letter: &str) -> (UiSummary, Vec<AnalyzedItem>);
    fn on_delete_safe(&mut self) -> String;
    fn on_undo(&mut self) -> String;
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

enum WorkerCmd {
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

enum WorkerEvent {
    Drives(Vec<NativeDriveInfo>),
    Analyzed {
        summary: UiSummary,
        items: Vec<AnalyzedItem>,
    },
    DeletedSafe {
        msg: String,
        drives: Vec<NativeDriveInfo>,
    },
    Undone {
        msg: String,
        drives: Vec<NativeDriveInfo>,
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
    },
}

fn spawn_worker(
    mut backend: Box<dyn DesktopGuiBackend>,
    ctx: egui::Context,
) -> (Sender<WorkerCmd>, Receiver<WorkerEvent>) {
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
    let (evt_tx, evt_rx) = mpsc::channel::<WorkerEvent>();

    std::thread::spawn(move || {
        while let Ok(cmd) = cmd_rx.recv() {
            let evt = match cmd {
                WorkerCmd::RefreshDrives => Some(WorkerEvent::Drives(backend.list_drives())),
                WorkerCmd::Analyze(drive) => {
                    let (summary, mut items) = backend.on_analyze(&drive);
                    items.retain(|i| matches!(i.tier, VerdictTier::Safe));
                    items.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                    Some(WorkerEvent::Analyzed { summary, items })
                }
                WorkerCmd::DeleteSafe => {
                    let msg = backend.on_delete_safe();
                    let drives = backend.list_drives();
                    Some(WorkerEvent::DeletedSafe { msg, drives })
                }
                WorkerCmd::Undo => {
                    let msg = backend.on_undo();
                    let drives = backend.list_drives();
                    Some(WorkerEvent::Undone { msg, drives })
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
                    for entry in &entries {
                        match backend.undelete_recover(entry, &dest_dir) {
                            Ok(_) => ok_cnt += 1,
                            Err(_) => fail_cnt += 1,
                        }
                    }
                    Some(WorkerEvent::UndeleteRecovered { ok_cnt, fail_cnt })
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
                ctx.request_repaint();
            }
        }
    });

    (cmd_tx, evt_rx)
}

struct FaddaDesktopApp {
    cmd_tx: Sender<WorkerCmd>,
    evt_rx: Receiver<WorkerEvent>,
    storage_root_display: String,
    refpack_enabled: bool,
    live_query_opt_in: bool,

    tab: ActiveTab,
    dark_mode: bool,
    elevated: bool,
    toast_msg: Option<String>,
    drives: Vec<NativeDriveInfo>,

    // Cleaner state
    cleaner_drive: String,
    cleaner_busy: bool,
    can_undo: bool,
    summary: Option<UiSummary>,
    analyzed_items: Vec<AnalyzedItem>,
    expanded_item_idx: Option<usize>,
    confirm_delete_open: bool,
    cleaner_status: Option<String>,

    // AppMove state
    appmove_target_drive: String,
    apps_busy: bool,
    apps: Vec<DetectedApp>,
    apps_loaded: bool,
    pending_move_idx: Option<usize>,
    appmove_status: Option<String>,

    // Undelete state
    undelete_source_drive: String,
    undelete_dest_dir: String,
    undelete_busy: bool,
    undelete_category_filter: String,
    undelete_report: Option<UndeleteScanReport>,
    selected_undelete_ids: HashSet<String>,
    undelete_status: Option<String>,

    // Diagnostic framebuffer capture (opt-in via env var)
    capture_dir: Option<PathBuf>,
    capture_index: usize,
    capture_frames: u32,
    capture_requested: bool,
}

impl FaddaDesktopApp {
    fn new(cc: &eframe::CreationContext<'_>, mut backend: Box<dyn DesktopGuiBackend>) -> Self {
        configure_fonts(&cc.egui_ctx);
        apply_palette(&cc.egui_ctx, Palette::light(), false);

        let storage_root_display = backend.storage_root_display();
        let refpack_enabled = backend.settings().refpack_enabled;
        let live_query_opt_in = backend.settings().live_query_opt_in;
        let drives = backend.list_drives();
        let default_target = default_non_c_drive(&drives, "C");
        let default_recover_dir = format!("{default_target}:\\FaddaRecovered");

        let (cmd_tx, evt_rx) = spawn_worker(backend, cc.egui_ctx.clone());

        Self {
            cmd_tx,
            evt_rx,
            storage_root_display,
            refpack_enabled,
            live_query_opt_in,
            tab: ActiveTab::Cleaner,
            dark_mode: false,
            elevated: win_elevation::is_elevated(),
            toast_msg: None,
            drives,
            cleaner_drive: "C".into(),
            cleaner_busy: false,
            can_undo: false,
            summary: None,
            analyzed_items: Vec::new(),
            expanded_item_idx: None,
            confirm_delete_open: false,
            cleaner_status: None,
            appmove_target_drive: default_target,
            apps_busy: false,
            apps: Vec::new(),
            apps_loaded: false,
            pending_move_idx: None,
            appmove_status: None,
            undelete_source_drive: "C".into(),
            undelete_dest_dir: default_recover_dir,
            undelete_busy: false,
            undelete_category_filter: "all".into(),
            undelete_report: None,
            selected_undelete_ids: HashSet::new(),
            undelete_status: None,
            capture_dir: std::env::var_os("FADDA_GUI_CAPTURE_DIR")
                .map(PathBuf::from)
                .filter(|p| !fadda_core::StorageRootResolver::is_c_drive(p)),
            capture_index: 0,
            capture_frames: 0,
            capture_requested: false,
        }
    }

    fn poll_worker(&mut self) {
        while let Ok(evt) = self.evt_rx.try_recv() {
            match evt {
                WorkerEvent::Drives(drives) => {
                    self.drives = drives;
                }
                WorkerEvent::Analyzed { summary, items } => {
                    self.cleaner_busy = false;
                    self.cleaner_status = None;
                    self.summary = Some(summary);
                    self.analyzed_items = items;
                    self.expanded_item_idx = None;
                    self.confirm_delete_open = false;
                }
                WorkerEvent::DeletedSafe { msg, drives } => {
                    self.cleaner_busy = false;
                    self.cleaner_status = Some(msg);
                    self.can_undo = true;
                    self.analyzed_items.clear();
                    self.summary = None;
                    self.drives = drives;
                }
                WorkerEvent::Undone { msg, drives } => {
                    self.cleaner_busy = false;
                    self.cleaner_status = Some(msg);
                    self.can_undo = false;
                    self.drives = drives;
                }
                WorkerEvent::AppsDiscovered(apps) => {
                    self.apps_busy = false;
                    self.apps_loaded = true;
                    self.apps = apps;
                }
                WorkerEvent::AppMoved {
                    result,
                    apps,
                    drives,
                } => {
                    self.apps_busy = false;
                    self.apps = apps;
                    self.drives = drives;
                    self.appmove_status = Some(match result {
                        Ok(out) => out.message_ar,
                        Err(e) => e,
                    });
                }
                WorkerEvent::AppRestored {
                    result,
                    apps,
                    drives,
                } => {
                    self.apps_busy = false;
                    self.apps = apps;
                    self.drives = drives;
                    self.appmove_status = Some(match result {
                        Ok(out) => out.message_ar,
                        Err(e) => e,
                    });
                }
                WorkerEvent::UndeleteScanned(res) => {
                    self.undelete_busy = false;
                    self.selected_undelete_ids.clear();
                    match res {
                        Ok(rep) => {
                            self.undelete_status = Some(format!("{} ملف", rep.files.len()));
                            self.undelete_report = Some(rep);
                        }
                        Err(e) => {
                            self.undelete_status = Some(e);
                        }
                    }
                }
                WorkerEvent::UndeleteRecovered { ok_cnt, fail_cnt } => {
                    self.undelete_busy = false;
                    self.undelete_status = Some(if fail_cnt == 0 {
                        format!("تمت استعادة {ok_cnt} ملف")
                    } else {
                        format!("تمت استعادة {ok_cnt} وفشل {fail_cnt}")
                    });
                }
            }
        }
    }

    fn palette(&self) -> Palette {
        if self.dark_mode {
            Palette::dark()
        } else {
            Palette::light()
        }
    }

    fn trigger_elevation(&mut self, ctx: &egui::Context) {
        match win_elevation::relaunch_as_admin() {
            Ok(()) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(msg) => {
                self.toast_msg = Some(msg);
            }
        }
    }

    fn render_top_nav(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let p = self.palette();
        let (bar_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), egui::Sense::hover());
        ui.painter().rect_filled(bar_rect, 0.0, p.toolbar);
        ui.painter().line_segment(
            [bar_rect.left_bottom(), bar_rect.right_bottom()],
            Stroke::new(1.0_f32, p.hairline),
        );

        // Left zone: macOS traffic lights + theme & admin pills
        let left_rect = egui::Rect::from_min_max(
            egui::pos2(bar_rect.left() + 16.0, bar_rect.top()),
            egui::pos2(bar_rect.left() + 260.0, bar_rect.bottom()),
        );
        ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(left_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                for c in [
                    Color32::from_rgb(255, 95, 87),
                    Color32::from_rgb(254, 188, 46),
                    Color32::from_rgb(40, 200, 64),
                ] {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(11.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 5.5, c);
                    ui.add_space(2.0);
                }
                ui.add_space(10.0);
                let theme_lbl = if self.dark_mode {
                    "فاتح"
                } else {
                    "داكن"
                };
                if ui.add(pill_small(theme_lbl, p.ghost_bg, p.ink)).clicked() {
                    self.dark_mode = !self.dark_mode;
                    apply_palette(ctx, self.palette(), self.dark_mode);
                }
                if !self.elevated {
                    ui.add_space(4.0);
                    if ui
                        .add(pill_small("مسؤول", p.review_bg, p.review_fg))
                        .on_hover_text(ar("تشغيل بصلاحية المسؤول"))
                        .clicked()
                    {
                        self.trigger_elevation(ctx);
                    }
                }
            },
        );

        // Exact horizontal center: macOS segmented control
        let seg_w = 382.0_f32;
        let seg_h = 33.0_f32;
        let center_rect = egui::Rect::from_center_size(bar_rect.center(), Vec2::new(seg_w, seg_h));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(center_rect), |ui| {
            egui::Frame::none()
                .fill(p.track)
                .rounding(Rounding::same(10.0))
                .inner_margin(egui::Margin::same(3.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let tabs = [
                            (ActiveTab::Settings, "الإعدادات"),
                            (ActiveTab::Undelete, "الاستعادة"),
                            (ActiveTab::AppMove, "نقل البرامج"),
                            (ActiveTab::Cleaner, "تنظيف"),
                        ];
                        for (t, label) in tabs {
                            let selected = self.tab == t;
                            let btn = egui::Button::new(
                                RichText::new(ar(label)).size(13.0).color(if selected {
                                    p.ink
                                } else {
                                    p.muted
                                }),
                            )
                            .fill(if selected {
                                p.pill_active
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(if selected {
                                Stroke::new(0.5_f32, p.border)
                            } else {
                                Stroke::NONE
                            })
                            .rounding(Rounding::same(7.5))
                            .min_size(Vec2::new(92.0, 27.0));
                            if ui.add(btn).clicked() {
                                self.tab = t;
                                self.toast_msg = None;
                                if t == ActiveTab::AppMove && !self.apps_loaded && !self.apps_busy {
                                    self.apps_busy = true;
                                    let _ = self.cmd_tx.send(WorkerCmd::DiscoverApps);
                                }
                            }
                        }
                    });
                });
        });

        // Right zone: Brand title + status dot
        let right_rect = egui::Rect::from_min_max(
            egui::pos2(bar_rect.right() - 180.0, bar_rect.top()),
            egui::pos2(bar_rect.right() - 16.0, bar_rect.bottom()),
        );
        ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(right_rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                ui.label(RichText::new(ar("فضّي")).size(15.5).strong().color(p.ink));
                ui.add_space(4.0);
                let dot_color = if self.elevated { p.safe_fg } else { p.blue };
                let (r, _) = ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, dot_color);
            },
        );
    }

    fn render_drive_strip(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let p = self.palette();
        if self.drives.is_empty() {
            let pill_w = if self.elevated { 250.0_f32 } else { 355.0_f32 };
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - pill_w) * 0.5).max(0.0));
                egui::Frame::none()
                    .fill(p.track)
                    .rounding(Rounding::same(18.0))
                    .inner_margin(egui::Margin::symmetric(14.0, 6.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if !self.elevated
                                && ui
                                    .add(pill_small("تشغيل كمسؤول", p.blue, Color32::WHITE))
                                    .clicked()
                            {
                                self.trigger_elevation(ctx);
                            }
                            if ui.add(pill_small("تحديث", p.card, p.ink)).clicked() {
                                let _ = self.cmd_tx.send(WorkerCmd::RefreshDrives);
                            }
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(ar("الأقراص غير متاحة حالياً"))
                                    .size(12.5)
                                    .color(p.muted),
                            );
                        });
                    });
            });
            return;
        }

        let strip_w = (self.drives.len() as f32 * 114.0 + 8.0).min(ui.available_width());
        ui.horizontal(|ui| {
            ui.add_space(((ui.available_width() - strip_w) * 0.5).max(0.0));
            egui::Frame::none()
                .fill(p.track)
                .rounding(Rounding::same(12.0))
                .inner_margin(egui::Margin::same(4.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let drives_snapshot = self.drives.clone();
                        for drive in &drives_snapshot {
                            let active = self.cleaner_drive == drive.letter;
                            let chip = egui::Frame::none()
                                .fill(if active {
                                    p.pill_active
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(if active {
                                    Stroke::new(0.5_f32, p.border)
                                } else {
                                    Stroke::NONE
                                })
                                .rounding(Rounding::same(9.0))
                                .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                                .show(ui, |ui| {
                                    ui.set_width(90.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{}:", drive.letter))
                                                .size(12.5)
                                                .strong()
                                                .color(p.ink),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format_bytes_human(
                                                        drive.free_bytes,
                                                    ))
                                                    .size(10.5)
                                                    .color(p.muted),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(3.0);
                                    let fraction = if drive.total_bytes == 0 {
                                        0.0
                                    } else {
                                        (drive.used_bytes as f32 / drive.total_bytes as f32)
                                            .clamp(0.0, 1.0)
                                    };
                                    let (bar_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(90.0, 3.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        bar_rect,
                                        Rounding::same(1.5),
                                        p.border,
                                    );
                                    let fill_rect = egui::Rect::from_min_size(
                                        bar_rect.min,
                                        Vec2::new(bar_rect.width() * fraction, 3.0),
                                    );
                                    let bar_color =
                                        if fraction > 0.88 { p.danger_fg } else { p.blue };
                                    ui.painter().rect_filled(
                                        fill_rect,
                                        Rounding::same(1.5),
                                        bar_color,
                                    );
                                });
                            let resp = ui.interact(
                                chip.response.rect,
                                ui.id().with(("drive_chip", &drive.letter)),
                                egui::Sense::click(),
                            );
                            if resp.clicked() && !self.cleaner_busy {
                                self.cleaner_drive = drive.letter.clone();
                                self.summary = None;
                                self.analyzed_items.clear();
                                self.expanded_item_idx = None;
                                self.confirm_delete_open = false;
                                self.cleaner_status = None;
                            }
                        }
                    });
                });
        });
    }

    fn render_cleaner_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.palette();

        // Hero card
        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(28.0);
                ui.label(RichText::new(ar("قابل للتنظيف")).size(12.5).color(p.muted));
                ui.add_space(6.0);

                if self.cleaner_busy {
                    ui.add(egui::Spinner::new().size(34.0).color(p.blue));
                    ui.add_space(6.0);
                    ui.label(RichText::new(ar("جارٍ الفحص...")).size(13.0).color(p.muted));
                } else {
                    let total = self
                        .summary
                        .as_ref()
                        .map(|s| format_bytes_human(s.safe_bytes))
                        .unwrap_or_else(|| "0 MB".into());
                    ui.label(RichText::new(total).size(44.0).strong().color(
                        if self.summary.is_some() {
                            p.ink
                        } else {
                            p.muted
                        },
                    ));
                }

                if let Some(ref status) = self.cleaner_status {
                    ui.add_space(4.0);
                    ui.label(RichText::new(ar(status)).size(12.5).color(p.safe_fg));
                }

                ui.add_space(18.0);
                let safe_count = self.summary.as_ref().map(|s| s.safe_count).unwrap_or(0);
                let can_scan = !self.drives.is_empty() && !self.cleaner_busy;
                let can_clean = safe_count > 0 && !self.cleaner_busy;
                let row_w = if self.can_undo { 312.0 } else { 212.0 };
                ui.horizontal(|ui| {
                    ui.add_space(((ui.available_width() - row_w) * 0.5).max(0.0));

                    if self.can_undo {
                        if ui
                            .add_enabled(!self.cleaner_busy, pill_ghost("تراجع", p))
                            .clicked()
                        {
                            self.cleaner_busy = true;
                            let _ = self.cmd_tx.send(WorkerCmd::Undo);
                        }
                        ui.add_space(8.0);
                    }
                    if ui.add_enabled(can_scan, pill_ghost("فحص", p)).clicked() {
                        self.cleaner_busy = true;
                        self.cleaner_status = None;
                        let _ = self
                            .cmd_tx
                            .send(WorkerCmd::Analyze(self.cleaner_drive.clone()));
                    }
                    ui.add_space(8.0);
                    if ui
                        .add_enabled(can_clean, pill_primary("نظّف الآن", p, can_clean))
                        .clicked()
                    {
                        self.confirm_delete_open = true;
                    }
                });
                ui.add_space(28.0);
            });
        });

        // Clean inline confirmation strip
        if self.confirm_delete_open {
            if let Some(ref s) = self.summary {
                ui.add_space(12.0);
                egui::Frame::none()
                    .fill(p.danger_bg)
                    .stroke(Stroke::new(1.0_f32, p.danger_fg.linear_multiply(0.35)))
                    .rounding(Rounding::same(14.0))
                    .inner_margin(egui::Margin::symmetric(18.0, 12.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        rtl_row(ui, |ui| {
                            ui.label(
                                RichText::new(ar(&format!(
                                    "تنظيف {} عنصر ({})؟ يمكن التراجع لاحقاً.",
                                    s.safe_count,
                                    format_bytes_human(s.safe_bytes)
                                )))
                                .size(13.5)
                                .strong()
                                .color(p.danger_fg),
                            );
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    if ui.add(pill_small("إلغاء", p.card, p.ink)).clicked() {
                                        self.confirm_delete_open = false;
                                    }
                                    ui.add_space(6.0);
                                    if ui
                                        .add(pill_small("تأكيد", p.danger_fg, Color32::WHITE))
                                        .clicked()
                                    {
                                        self.confirm_delete_open = false;
                                        self.cleaner_busy = true;
                                        let _ = self.cmd_tx.send(WorkerCmd::DeleteSafe);
                                    }
                                },
                            );
                        });
                    });
            }
        }

        // Cleanable items card (auto-filtered to safe cleanable items only — no Review clutter)
        ui.add_space(16.0);
        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());

            if self.cleaner_busy {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    ui.label(
                        RichText::new(ar("جارٍ تحليل الملفات المؤقتة والكاش..."))
                            .size(13.5)
                            .color(p.muted),
                    );
                    ui.add_space(48.0);
                });
            } else if self.summary.is_none() {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    ui.label(
                        RichText::new(ar("اضغط «فحص» للبحث عن الملفات الزائدة"))
                            .size(14.0)
                            .color(p.muted),
                    );
                    ui.add_space(12.0);
                    let can_scan = !self.drives.is_empty();
                    if ui
                        .add_enabled(can_scan, pill_primary("فحص", p, can_scan))
                        .clicked()
                    {
                        self.cleaner_busy = true;
                        let _ = self
                            .cmd_tx
                            .send(WorkerCmd::Analyze(self.cleaner_drive.clone()));
                    }
                    ui.add_space(48.0);
                });
            } else if self.analyzed_items.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    ui.label(RichText::new(ar("جهازك نظيف")).size(14.5).color(p.safe_fg));
                    ui.add_space(48.0);
                });
            } else {
                let mut toggle_expand: Option<usize> = None;
                for (idx, item) in self.analyzed_items.iter().enumerate() {
                    if idx > 0 {
                        hairline(ui, p);
                    }
                    let expanded = self.expanded_item_idx == Some(idx);
                    egui::Frame::none()
                        .inner_margin(egui::Margin::symmetric(18.0, 12.0))
                        .show(ui, |ui| {
                            rtl_row(ui, |ui| {
                                let name = item
                                    .path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or_else(|| item.path.to_str().unwrap_or(""));
                                let lbl = egui::Label::new(
                                    RichText::new(ar(name)).size(13.5).color(p.ink),
                                )
                                .truncate()
                                .sense(egui::Sense::click());
                                if ui.add(lbl).clicked() {
                                    toggle_expand = Some(idx);
                                }
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(format_bytes_human(item.size_bytes))
                                                .size(13.0)
                                                .color(p.muted),
                                        );
                                    },
                                );
                            });
                            if expanded {
                                ui.add_space(4.0);
                                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                                    ui.label(
                                        RichText::new(item.path.to_string_lossy().as_ref())
                                            .size(11.0)
                                            .color(p.muted),
                                    );
                                });
                            }
                        });
                }
                if let Some(idx) = toggle_expand {
                    self.expanded_item_idx = if self.expanded_item_idx == Some(idx) {
                        None
                    } else {
                        Some(idx)
                    };
                }
            }
        });
    }

    fn render_appmove_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.palette();

        // Compact top bar: target drive pills + refresh
        rtl_row(ui, |ui| {
            ui.label(RichText::new(ar("انقل إلى:")).size(13.0).color(p.muted));
            ui.add_space(6.0);
            let drives_snapshot = self.drives.clone();
            if drives_snapshot.is_empty() {
                badge(
                    ui,
                    &format!("{}:", self.appmove_target_drive),
                    p.track,
                    p.muted,
                );
            } else {
                egui::Frame::none()
                    .fill(p.track)
                    .rounding(Rounding::same(9.0))
                    .inner_margin(egui::Margin::same(3.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for d in &drives_snapshot {
                                let active = self.appmove_target_drive == d.letter;
                                let b = egui::Button::new(
                                    RichText::new(format!("{}:", d.letter))
                                        .size(12.0)
                                        .color(if active { p.ink } else { p.muted }),
                                )
                                .fill(if active {
                                    p.pill_active
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(Stroke::NONE)
                                .rounding(Rounding::same(6.5))
                                .min_size(Vec2::new(40.0, 24.0));
                                if ui.add(b).clicked() {
                                    self.appmove_target_drive = d.letter.clone();
                                }
                            }
                        });
                    });
            }

            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(!self.apps_busy, pill_ghost("تحديث", p))
                    .clicked()
                {
                    self.apps_busy = true;
                    self.pending_move_idx = None;
                    self.appmove_status = None;
                    let _ = self.cmd_tx.send(WorkerCmd::DiscoverApps);
                }
            });
        });

        if let Some(ref msg) = self.appmove_status {
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(ar(msg)).size(12.5).color(p.muted));
            });
        }

        // Inline confirmation card
        if let Some(idx) = self.pending_move_idx {
            if let Some(app) = self.apps.get(idx).cloned() {
                ui.add_space(10.0);
                egui::Frame::none()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0_f32, p.blue))
                    .rounding(Rounding::same(14.0))
                    .inner_margin(egui::Margin::symmetric(18.0, 12.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        rtl_row(ui, |ui| {
                            ui.label(
                                RichText::new(ar(&format!(
                                    "نقل {} ({}) من {}: إلى {}:؟",
                                    app.name,
                                    format_bytes_human(app.size_bytes),
                                    app.drive_letter,
                                    self.appmove_target_drive
                                )))
                                .size(13.5)
                                .strong()
                                .color(p.ink),
                            );
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    if ui.add(pill_small("إلغاء", p.track, p.ink)).clicked() {
                                        self.pending_move_idx = None;
                                    }
                                    ui.add_space(6.0);
                                    if ui
                                        .add(pill_small("تأكيد", p.blue, Color32::WHITE))
                                        .clicked()
                                    {
                                        self.pending_move_idx = None;
                                        self.apps_busy = true;
                                        let _ = self.cmd_tx.send(WorkerCmd::MoveApp {
                                            source_path: app.install_path,
                                            app_name: app.name,
                                            target_drive: self.appmove_target_drive.clone(),
                                        });
                                    }
                                },
                            );
                        });
                    });
            }
        }

        // Apps table card (movable apps only, sorted largest first)
        ui.add_space(12.0);
        let mut restore_id: Option<String> = None;
        let mut request_move_idx: Option<usize> = None;

        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Frame::none()
                .inner_margin(egui::Margin::symmetric(18.0, 10.0))
                .show(ui, |ui| {
                    rtl_row(ui, |ui| {
                        ui.label(RichText::new(ar("البرنامج")).size(12.0).color(p.muted));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add_space(76.0);
                            ui.label(RichText::new(ar("الحجم")).size(12.0).color(p.muted));
                            ui.add_space(34.0);
                            ui.label(RichText::new(ar("القرص")).size(12.0).color(p.muted));
                        });
                    });
                });
            hairline(ui, p);

            if self.apps_busy {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    ui.add(egui::Spinner::new().size(28.0).color(p.blue));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(ar("جارٍ البحث عن البرامج القابلة للنقل..."))
                            .size(13.5)
                            .color(p.muted),
                    );
                    ui.add_space(48.0);
                });
            } else if self.apps.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    ui.label(
                        RichText::new(ar(if self.apps_loaded {
                            "لا توجد برامج قابلة للنقل"
                        } else {
                            "اضغط تحديث لعرض البرامج"
                        }))
                        .size(14.0)
                        .color(p.muted),
                    );
                    if !self.apps_loaded {
                        ui.add_space(12.0);
                        if ui.add(pill_primary("تحديث", p, true)).clicked() {
                            self.apps_busy = true;
                            let _ = self.cmd_tx.send(WorkerCmd::DiscoverApps);
                        }
                    }
                    ui.add_space(48.0);
                });
            } else {
                for (i, app) in self.apps.iter().enumerate() {
                    if i > 0 {
                        hairline(ui, p);
                    }
                    egui::Frame::none()
                        .inner_margin(egui::Margin::symmetric(18.0, 11.0))
                        .show(ui, |ui| {
                            rtl_row(ui, |ui| {
                                let initial = app
                                    .name
                                    .chars()
                                    .next()
                                    .map(|c| c.to_ascii_uppercase().to_string())
                                    .unwrap_or_else(|| "A".into());
                                app_avatar(ui, &initial, &app.category);
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(ar(&app.name)).size(13.5).color(p.ink),
                                    )
                                    .truncate(),
                                );
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        if app.is_moved {
                                            if ui
                                                .add(pill_small("رجّع", p.safe_bg, p.safe_fg))
                                                .clicked()
                                            {
                                                restore_id = Some(app.id.clone());
                                            }
                                        } else if app
                                            .drive_letter
                                            .eq_ignore_ascii_case(&self.appmove_target_drive)
                                        {
                                            badge(ui, "هنا", p.track, p.muted);
                                        } else if ui
                                            .add(pill_small("انقل", p.ghost_bg, p.blue))
                                            .clicked()
                                        {
                                            request_move_idx = Some(i);
                                        }
                                        ui.add_space(16.0);
                                        ui.label(
                                            RichText::new(format_bytes_human(app.size_bytes))
                                                .size(13.0)
                                                .color(p.muted),
                                        );
                                        ui.add_space(20.0);
                                        badge(
                                            ui,
                                            &format!("{}:", app.drive_letter),
                                            p.track,
                                            p.muted,
                                        );
                                    },
                                );
                            });
                        });
                }
            }
        });

        if let Some(idx) = request_move_idx {
            self.pending_move_idx = Some(idx);
        }
        if let Some(id) = restore_id {
            self.apps_busy = true;
            let _ = self.cmd_tx.send(WorkerCmd::RestoreApp(id));
        }
    }

    fn render_undelete_tab(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let p = self.palette();
        let dest_check = validate_recovery_destination(
            &self.undelete_source_drive,
            Path::new(&self.undelete_dest_dir),
        );

        // Hero card
        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);

                ui.horizontal(|ui| {
                    let row_w = 500.0_f32.min(ui.available_width() - 32.0);
                    ui.add_space(((ui.available_width() - row_w) * 0.5).max(0.0));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.undelete_dest_dir)
                            .desired_width(210.0)
                            .margin(egui::Margin::symmetric(10.0, 6.0)),
                    );
                    ui.label(RichText::new(ar("الحفظ في:")).size(12.5).color(p.muted));
                    ui.add_space(16.0);

                    egui::Frame::none()
                        .fill(p.track)
                        .rounding(Rounding::same(9.0))
                        .inner_margin(egui::Margin::same(3.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                let letters: Vec<String> = if self.drives.is_empty() {
                                    vec!["C".into(), "D".into(), "E".into(), "G".into()]
                                } else {
                                    self.drives.iter().map(|d| d.letter.clone()).collect()
                                };
                                for letter in letters {
                                    let active = self.undelete_source_drive == letter;
                                    let b = egui::Button::new(
                                        RichText::new(format!("{letter}:"))
                                            .size(12.0)
                                            .color(if active { p.ink } else { p.muted }),
                                    )
                                    .fill(if active {
                                        p.pill_active
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(Stroke::NONE)
                                    .rounding(Rounding::same(6.5))
                                    .min_size(Vec2::new(36.0, 24.0));
                                    if ui.add(b).clicked() {
                                        self.undelete_source_drive = letter;
                                    }
                                }
                            });
                        });
                    ui.label(RichText::new(ar("القرص:")).size(12.5).color(p.muted));
                });

                if let Err(ref msg) = dest_check {
                    ui.add_space(6.0);
                    ui.label(RichText::new(ar(msg)).size(12.0).color(p.danger_fg));
                }

                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let has_sel = !self.selected_undelete_ids.is_empty();
                    let row_w = if has_sel { 340.0 } else { 226.0 };
                    ui.add_space(((ui.available_width() - row_w) * 0.5).max(0.0));

                    if has_sel {
                        let can_rec = dest_check.is_ok() && !self.undelete_busy;
                        let lbl = format!("استعادة ({})", self.selected_undelete_ids.len());
                        if ui
                            .add_enabled(
                                can_rec,
                                egui::Button::new(
                                    RichText::new(ar(&lbl))
                                        .size(13.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(if can_rec { p.safe_fg } else { p.track })
                                .stroke(Stroke::NONE)
                                .rounding(Rounding::same(18.0))
                                .min_size(Vec2::new(108.0, 34.0)),
                            )
                            .clicked()
                        {
                            let dest_dir = PathBuf::from(&self.undelete_dest_dir);
                            let entries: Vec<DeletedFileEntry> = self
                                .undelete_report
                                .as_ref()
                                .map(|r| {
                                    r.files
                                        .iter()
                                        .filter(|f| self.selected_undelete_ids.contains(&f.id))
                                        .cloned()
                                        .collect()
                                })
                                .unwrap_or_default();
                            self.undelete_busy = true;
                            let _ = self
                                .cmd_tx
                                .send(WorkerCmd::UndeleteRecover { entries, dest_dir });
                        }
                        ui.add_space(6.0);
                    }

                    if ui
                        .add_enabled(!self.undelete_busy, pill_ghost("مسح عميق", p))
                        .clicked()
                    {
                        self.undelete_busy = true;
                        self.undelete_status = None;
                        let _ = self
                            .cmd_tx
                            .send(WorkerCmd::UndeleteDeep(self.undelete_source_drive.clone()));
                    }
                    ui.add_space(6.0);
                    if ui
                        .add_enabled(
                            !self.undelete_busy,
                            pill_primary("مسح سريع", p, !self.undelete_busy),
                        )
                        .clicked()
                    {
                        self.undelete_busy = true;
                        self.undelete_status = None;
                        let _ = self
                            .cmd_tx
                            .send(WorkerCmd::UndeleteQuick(self.undelete_source_drive.clone()));
                    }
                });

                if !self.elevated {
                    ui.add_space(12.0);
                    if ui
                        .add(pill_small("تشغيل كمسؤول", p.review_bg, p.review_fg))
                        .clicked()
                    {
                        self.trigger_elevation(ctx);
                    }
                }

                if let Some(ref status) = self.undelete_status {
                    ui.add_space(8.0);
                    ui.label(RichText::new(ar(status)).size(12.5).color(p.muted));
                }

                ui.add_space(22.0);
            });
        });

        // Results card
        ui.add_space(16.0);
        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if self.undelete_busy {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    ui.add(egui::Spinner::new().size(28.0).color(p.blue));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(ar("جارٍ البحث عن الملفات المحذوفة..."))
                            .size(13.5)
                            .color(p.muted),
                    );
                    ui.add_space(48.0);
                });
            } else if let Some(ref rep) = self.undelete_report {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let bar_w = 334.0_f32;
                    ui.add_space(((ui.available_width() - bar_w) * 0.5).max(0.0));
                    egui::Frame::none()
                        .fill(p.track)
                        .rounding(Rounding::same(9.0))
                        .inner_margin(egui::Margin::same(3.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                for (val, lbl) in [
                                    ("archive", "أرشيف"),
                                    ("video", "فيديو"),
                                    ("document", "مستندات"),
                                    ("image", "صور"),
                                    ("all", "الكل"),
                                ] {
                                    let active = self.undelete_category_filter == val;
                                    let b = egui::Button::new(
                                        RichText::new(ar(lbl)).size(12.0).color(if active {
                                            p.ink
                                        } else {
                                            p.muted
                                        }),
                                    )
                                    .fill(if active {
                                        p.pill_active
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(Stroke::NONE)
                                    .rounding(Rounding::same(6.5))
                                    .min_size(Vec2::new(64.0, 24.0));
                                    if ui.add(b).clicked() {
                                        self.undelete_category_filter = val.into();
                                    }
                                }
                            });
                        });
                });
                ui.add_space(10.0);
                hairline(ui, p);

                let files: Vec<&DeletedFileEntry> = rep
                    .files
                    .iter()
                    .filter(|f| {
                        self.undelete_category_filter == "all"
                            || f.category == self.undelete_category_filter
                    })
                    .collect();

                if files.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(44.0);
                        ui.label(RichText::new(ar("لا توجد ملفات")).size(14.0).color(p.muted));
                        ui.add_space(44.0);
                    });
                } else {
                    for (pos, f) in files.iter().enumerate() {
                        if pos > 0 {
                            hairline(ui, p);
                        }
                        let mut checked = self.selected_undelete_ids.contains(&f.id);
                        egui::Frame::none()
                            .inner_margin(egui::Margin::symmetric(18.0, 11.0))
                            .show(ui, |ui| {
                                rtl_row(ui, |ui| {
                                    if ui.checkbox(&mut checked, "").changed() {
                                        if checked {
                                            self.selected_undelete_ids.insert(f.id.clone());
                                        } else {
                                            self.selected_undelete_ids.remove(&f.id);
                                        }
                                    }
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(ar(&f.name)).size(13.5).color(p.ink),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(format_bytes_human(f.size_bytes))
                                                    .size(13.0)
                                                    .color(p.muted),
                                            );
                                            ui.add_space(10.0);
                                            match f.recoverability {
                                                Recoverability::Recoverable => {
                                                    badge(ui, "سليم", p.safe_bg, p.safe_fg)
                                                }
                                                Recoverability::PartiallyOverwritten => {
                                                    badge(ui, "جزئي", p.review_bg, p.review_fg)
                                                }
                                                Recoverability::Unrecoverable => {
                                                    badge(ui, "تالف", p.danger_bg, p.danger_fg)
                                                }
                                            }
                                        },
                                    );
                                });
                            });
                    }
                }
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    ui.label(
                        RichText::new(ar("اختر القرص وابدأ المسح"))
                            .size(14.0)
                            .color(p.muted),
                    );
                    ui.add_space(48.0);
                });
            }
        });
    }

    fn render_settings_tab(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let p = self.palette();
        let elevated = self.elevated;
        let mut ask_elevate = false;
        let mut settings_changed = false;

        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Row 1: Appearance
            egui::Frame::none()
                .inner_margin(egui::Margin::symmetric(20.0, 14.0))
                .show(ui, |ui| {
                    rtl_row(ui, |ui| {
                        ui.label(RichText::new(ar("المظهر")).size(14.0).color(p.ink));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            egui::Frame::none()
                                .fill(p.track)
                                .rounding(Rounding::same(8.0))
                                .inner_margin(egui::Margin::same(2.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        for (dark, lbl) in [(true, "داكن"), (false, "فاتح")]
                                        {
                                            let active = self.dark_mode == dark;
                                            let b = egui::Button::new(
                                                RichText::new(ar(lbl))
                                                    .size(12.0)
                                                    .color(if active { p.ink } else { p.muted }),
                                            )
                                            .fill(if active {
                                                p.pill_active
                                            } else {
                                                Color32::TRANSPARENT
                                            })
                                            .stroke(Stroke::NONE)
                                            .rounding(Rounding::same(6.0))
                                            .min_size(Vec2::new(56.0, 24.0));
                                            if ui.add(b).clicked() {
                                                self.dark_mode = dark;
                                                apply_palette(ctx, self.palette(), self.dark_mode);
                                            }
                                        }
                                    });
                                });
                        });
                    });
                });

            hairline(ui, p);

            // Row 2: Administrator
            egui::Frame::none()
                .inner_margin(egui::Margin::symmetric(20.0, 14.0))
                .show(ui, |ui| {
                    rtl_row(ui, |ui| {
                        ui.label(RichText::new(ar("صلاحية المسؤول")).size(14.0).color(p.ink));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if elevated {
                                badge(ui, "مفعّلة", p.safe_bg, p.safe_fg);
                            } else if ui
                                .add(pill_small("تشغيل كمسؤول", p.blue, Color32::WHITE))
                                .clicked()
                            {
                                ask_elevate = true;
                            }
                        });
                    });
                });

            hairline(ui, p);

            // Row 3: Storage root
            egui::Frame::none()
                .inner_margin(egui::Margin::symmetric(20.0, 14.0))
                .show(ui, |ui| {
                    rtl_row(ui, |ui| {
                        ui.label(RichText::new(ar("مجلد البيانات")).size(14.0).color(p.ink));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(&self.storage_root_display)
                                    .size(12.5)
                                    .color(p.muted),
                            );
                        });
                    });
                });

            hairline(ui, p);

            // Row 4: Refpack
            egui::Frame::none()
                .inner_margin(egui::Margin::symmetric(20.0, 14.0))
                .show(ui, |ui| {
                    rtl_row(ui, |ui| {
                        ui.label(
                            RichText::new(ar("قاعدة التعرف الآمن"))
                                .size(14.0)
                                .color(p.ink),
                        );
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if toggle_switch(ui, &mut self.refpack_enabled, p).changed() {
                                settings_changed = true;
                            }
                        });
                    });
                });

            hairline(ui, p);

            // Row 5: Live query
            egui::Frame::none()
                .inner_margin(egui::Margin::symmetric(20.0, 14.0))
                .show(ui, |ui| {
                    rtl_row(ui, |ui| {
                        ui.label(
                            RichText::new(ar("التحقق السحابي المجهول"))
                                .size(14.0)
                                .color(p.ink),
                        );
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if toggle_switch(ui, &mut self.live_query_opt_in, p).changed() {
                                settings_changed = true;
                            }
                        });
                    });
                });
        });

        ui.add_space(16.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(ar("فضّي 2.0")).size(11.5).color(p.muted));
        });

        if settings_changed {
            let _ = self.cmd_tx.send(WorkerCmd::UpdateSettings {
                refpack_enabled: self.refpack_enabled,
                live_query_opt_in: self.live_query_opt_in,
            });
        }
        if ask_elevate {
            self.trigger_elevation(ctx);
        }
    }

    fn render_content(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let p = self.palette();
        ui.vertical_centered(|ui| {
            ui.set_max_width(820.0);
            ui.scope_builder(
                egui::UiBuilder::new().layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| {
                    if let Some(ref toast) = self.toast_msg.clone() {
                        ui.vertical_centered(|ui| {
                            badge(ui, toast, p.review_bg, p.review_fg);
                        });
                        ui.add_space(10.0);
                    }
                    if self.tab == ActiveTab::Cleaner {
                        self.render_drive_strip(ctx, ui);
                        ui.add_space(18.0);
                    }
                    match self.tab {
                        ActiveTab::Cleaner => self.render_cleaner_tab(ui),
                        ActiveTab::AppMove => self.render_appmove_tab(ui),
                        ActiveTab::Undelete => self.render_undelete_tab(ctx, ui),
                        ActiveTab::Settings => self.render_settings_tab(ctx, ui),
                    }
                },
            );
        });
    }
}

impl eframe::App for FaddaDesktopApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();

        if let Some(dir) = self.capture_dir.clone() {
            let image = ctx.input(|input| {
                input.events.iter().find_map(|event| {
                    if let egui::Event::Screenshot { image, .. } = event {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });
            if let Some(image) = image {
                let names = ["cleaner", "appmove", "undelete", "settings"];
                let result = std::fs::create_dir_all(&dir).and_then(|()| {
                    save_framebuffer(
                        &dir.join(format!("native-{}.bmp", names[self.capture_index])),
                        &image,
                    )
                });
                if let Err(error) = result {
                    let _ = std::fs::write(dir.join("capture-error.txt"), error.to_string());
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                self.capture_index += 1;
                self.capture_frames = 0;
                self.capture_requested = false;
                if self.capture_index == names.len() {
                    let _ = std::fs::write(
                        dir.join("capture-complete.txt"),
                        "Captured four native Rust tabs.",
                    );
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                self.tab = [
                    ActiveTab::Cleaner,
                    ActiveTab::AppMove,
                    ActiveTab::Undelete,
                    ActiveTab::Settings,
                ][self.capture_index];
            }
        }

        let p = self.palette();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::same(0.0)),
            )
            .show(ctx, |ui| {
                self.render_top_nav(ctx, ui);
                egui::Frame::none()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(24.0, 22.0))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("native_page_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| self.render_content(ctx, ui));
                    });
            });

        if self.capture_dir.is_some() {
            self.capture_frames += 1;
            if self.capture_frames >= 5 && !self.capture_requested {
                self.capture_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
            ctx.request_repaint();
        }
    }
}

fn apply_palette(ctx: &egui::Context, p: Palette, dark: bool) {
    ctx.set_visuals(if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    });
    ctx.style_mut(|style| {
        style.visuals.panel_fill = p.bg;
        style.visuals.window_fill = p.card;
        style.visuals.extreme_bg_color = p.ghost_bg;
        style.visuals.override_text_color = Some(p.ink);
        style.visuals.selection.bg_fill = p.blue.linear_multiply(0.2);
        style.visuals.selection.stroke = Stroke::new(1.0_f32, p.blue);
        style.visuals.widgets.inactive.bg_fill = p.ghost_bg;
        style.visuals.widgets.inactive.rounding = Rounding::same(8.0);
        style.visuals.widgets.hovered.rounding = Rounding::same(8.0);
        style.visuals.widgets.active.rounding = Rounding::same(8.0);
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(12.0, 6.0);
    });
}

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for candidate in [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\tahoma.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(candidate) {
            fonts
                .font_data
                .insert("windows_arabic".into(), egui::FontData::from_owned(bytes));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "windows_arabic".into());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("windows_arabic".into());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

/// Launches the pure-Rust native desktop GUI window (`egui/eframe`).
pub fn run_desktop_gui(backend: Box<dyn DesktopGuiBackend>) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1060.0, 720.0])
            .with_min_inner_size([820.0, 560.0])
            .with_title("فضّي"),
        ..Default::default()
    };
    eframe::run_native(
        "Fadda",
        options,
        Box::new(move |cc| Ok(Box::new(FaddaDesktopApp::new(cc, backend)))),
    )
    .map_err(|e| format!("تعذر تشغيل الواجهة: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtl_toolbar_uses_content_height_not_entire_viewport() {
        for (width, height) in [(820.0, 560.0), (1060.0, 720.0)] {
            let ctx = egui::Context::default();
            let mut bounds = egui::Rect::NOTHING;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(width, height),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        bounds = rtl_row(ui, |ui| {
                            let _ = ui.button("Analyze");
                            let _ = ui.button("Delete Safe");
                            ui.min_rect()
                        });
                    });
                },
            );
            assert!(
                bounds.height() < 80.0,
                "toolbar consumed viewport: {bounds:?}"
            );
            assert!(
                bounds.top() < 40.0,
                "toolbar was vertically centered: {bounds:?}"
            );
        }
    }

    #[test]
    fn framebuffer_bmp_has_valid_header_and_pixel_order() {
        let image = egui::ColorImage::new([2, 1], Color32::from_rgb(12, 34, 56));
        let path =
            std::env::temp_dir().join(format!("fadda-framebuffer-{}.bmp", std::process::id()));
        save_framebuffer(&path, &image).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..2], b"BM");
        assert_eq!(bytes.len(), 54 + 2 * 4);
        assert_eq!(&bytes[54..58], &[56, 34, 12, 255]);
        std::fs::remove_file(path).unwrap();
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
                drive_type: "ssd".into(),
                filesystem: "NTFS".into(),
                total_bytes: 128_000_000_000,
                free_bytes: 9_000_000,
                used_bytes: 127_991_000_000,
                is_system_drive: true,
            },
            NativeDriveInfo {
                letter: "G".into(),
                label: "Data".into(),
                drive_type: "hdd".into(),
                filesystem: "NTFS".into(),
                total_bytes: 1_000_000_000_000,
                free_bytes: 600_000_000_000,
                used_bytes: 400_000_000_000,
                is_system_drive: false,
            },
        ];
        assert_eq!(default_non_c_drive(&drives, "C"), "G");
    }
}
