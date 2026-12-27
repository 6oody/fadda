//! Declarative RTL Fluent layout & Direct2D display-list builder for Fadda.
//!
//! Pure cross-platform Rust: computes exact DIP geometry, colors, typography runs,
//! vector icons, and interactive hit-test regions so layout invariants are unit-tested
//! on both Linux and Windows before rendering with Direct2D + DirectWrite.

use crate::archive_path_reader::{
    compact_summary, display_fragment, is_long, ArchivePathCommand, ArchivePathRow,
};
use crate::archive_source_review::{ArchivePathViewer, ARCHIVE_SOURCE_LABELS};
use crate::fast_overview::{OverviewEnd, VolumeResult, VolumeStatus};
use crate::inventory_progress::{InventoryCoverage, InventoryObservation};
use crate::profile_advisory::{AdvisoryError, ObservationRule};
use crate::recovery_recorded_text::{
    recorded_path_summary, RecoveryTextBinding, RECORDED_TEXT_BYTE_BUDGET,
};
use crate::state::{
    format_bytes_human, ActiveTab, AppState, AppSubTab, CleanerSubTab, HomeGoal,
    RecoveryTextAction, RecoveryTextCommand, StatusBanner, StatusTone, ThemeMode, TransferSubTab,
    UndeleteActivity, UndeleteCategoryFilter, UndeleteSubTab, LAN_RECEIVE_PAUSED_AR,
    UNDELETE_VISIBLE_CAP,
};
#[cfg(test)]
use fadda_core::SmartFileCategory;
use fadda_mover::{AppSizeOrigin, AppUsageStatus, DetectedApp};
use fadda_undelete::{validate_recovery_destination, DiskHealthStatus, Recoverability, ScanSource};
#[cfg(any(windows, test))]
use std::ffi::OsString;
use std::path::{Path, PathBuf};
#[cfg(any(windows, test))]
use std::sync::Arc;

pub const SIDEBAR_WIDTH: f32 = 232.0;
pub const CONTENT_MAX_WIDTH: f32 = 840.0;
pub const CONTENT_PAD_X: f32 = 28.0;
pub const CONTENT_PAD_Y: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: 1.0,
        }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub const WHITE: Self = Self::rgb(255, 255, 255);
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub canvas: Color,
    pub sidebar: Color,
    pub card: Color,
    pub card_alt: Color,
    pub border: Color,
    pub hairline: Color,
    pub ink: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
    /// Foreground text on neutral surfaces and tinted badges.
    pub accent_ink: Color,
    /// Solid control backgrounds that carry white labels.
    pub accent_fill: Color,
    pub accent_fill_hover: Color,
    pub accent_soft: Color,
    pub nav_hover: Color,
    pub nav_active: Color,
    pub track: Color,
    pub ghost_bg: Color,
    pub ghost_hover: Color,
    pub success_fg: Color,
    pub success_btn: Color,
    pub success_bg: Color,
    pub warning_fg: Color,
    pub warning_bg: Color,
    pub danger_fg: Color,
    pub danger_bg: Color,
    pub info_fg: Color,
    pub info_bg: Color,
    pub scrollbar: Color,
    pub scrollbar_hover: Color,
}

impl Palette {
    pub fn for_theme(theme: ThemeMode) -> Self {
        match theme {
            ThemeMode::Light => Self {
                canvas: Color::rgb(244, 246, 249),
                sidebar: Color::rgb(255, 255, 255),
                card: Color::rgb(255, 255, 255),
                card_alt: Color::rgb(248, 250, 252),
                border: Color::rgb(226, 232, 240),
                hairline: Color::rgb(236, 240, 245),
                ink: Color::rgb(20, 25, 35),
                muted: Color::rgb(92, 102, 118),
                accent: Color::rgb(15, 108, 189),
                accent_hover: Color::rgb(17, 94, 163),
                accent_ink: Color::rgb(15, 108, 189),
                accent_fill: Color::rgb(15, 108, 189),
                accent_fill_hover: Color::rgb(17, 94, 163),
                accent_soft: Color::rgb(235, 244, 253),
                nav_hover: Color::rgb(243, 246, 250),
                nav_active: Color::rgb(235, 244, 253),
                track: Color::rgb(232, 236, 242),
                ghost_bg: Color::rgb(243, 245, 248),
                ghost_hover: Color::rgb(231, 236, 243),
                success_fg: Color::rgb(14, 122, 62),
                success_btn: Color::rgb(14, 122, 62),
                success_bg: Color::rgb(234, 248, 240),
                warning_fg: Color::rgb(154, 91, 0),
                warning_bg: Color::rgb(255, 246, 229),
                danger_fg: Color::rgb(196, 43, 28),
                danger_bg: Color::rgb(253, 236, 235),
                info_fg: Color::rgb(15, 108, 189),
                info_bg: Color::rgb(235, 244, 253),
                scrollbar: Color::rgba(100, 116, 139, 95),
                scrollbar_hover: Color::rgba(100, 116, 139, 165),
            },
            ThemeMode::Dark => Self {
                canvas: Color::rgb(18, 22, 29),
                sidebar: Color::rgb(24, 29, 38),
                card: Color::rgb(28, 34, 45),
                card_alt: Color::rgb(33, 40, 53),
                border: Color::rgb(46, 56, 73),
                hairline: Color::rgb(39, 47, 62),
                ink: Color::rgb(241, 245, 249),
                muted: Color::rgb(148, 163, 184),
                accent: Color::rgb(37, 118, 224),
                accent_hover: Color::rgb(56, 138, 240),
                accent_ink: Color::rgb(96, 176, 250),
                accent_fill: Color::rgb(26, 106, 201),
                accent_fill_hover: Color::rgb(33, 114, 212),
                accent_soft: Color::rgb(25, 45, 69),
                nav_hover: Color::rgb(34, 42, 56),
                nav_active: Color::rgb(27, 46, 70),
                track: Color::rgb(46, 55, 72),
                ghost_bg: Color::rgb(37, 45, 59),
                ghost_hover: Color::rgb(49, 59, 77),
                success_fg: Color::rgb(61, 214, 140),
                success_btn: Color::rgb(16, 132, 74),
                success_bg: Color::rgb(19, 44, 32),
                warning_fg: Color::rgb(245, 183, 79),
                warning_bg: Color::rgb(49, 37, 16),
                danger_fg: Color::rgb(248, 113, 113),
                danger_bg: Color::rgb(52, 24, 28),
                info_fg: Color::rgb(96, 176, 250),
                info_bg: Color::rgb(24, 43, 66),
                scrollbar: Color::rgba(148, 163, 184, 90),
                scrollbar_hover: Color::rgba(148, 163, 184, 165),
            },
        }
    }

    pub fn tone_colors(&self, tone: StatusTone) -> (Color, Color) {
        match tone {
            StatusTone::Success => (self.success_bg, self.success_fg),
            StatusTone::Info => (self.info_bg, self.info_fg),
            StatusTone::Warning => (self.warning_bg, self.warning_fg),
            StatusTone::Error => (self.danger_bg, self.danger_fg),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }

    pub fn intersect(self, other: Rect) -> Option<Rect> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        if x1 > x0 && y1 > y0 {
            Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextWeight {
    Regular,
    SemiBold,
    Bold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextAlign {
    Right,
    Left,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VAlign {
    Top,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    BrandEmblem,
    Cleaner,
    AppMove,
    Undelete,
    Settings,
    Shield,
    Sun,
    Moon,
    Folder,
    Refresh,
    Check,
    ChevronDown,
    ChevronLeft,
    Spinner(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub enum DrawCmd {
    FillRect {
        rect: Rect,
        color: Color,
    },
    FillRoundedRect {
        rect: Rect,
        radius: f32,
        color: Color,
    },
    StrokeRoundedRect {
        rect: Rect,
        radius: f32,
        width: f32,
        color: Color,
    },
    FillCircle {
        cx: f32,
        cy: f32,
        radius: f32,
        color: Color,
    },
    Line {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        width: f32,
        color: Color,
    },
    Icon {
        kind: IconKind,
        rect: Rect,
        color: Color,
    },
    Text {
        text: String,
        rect: Rect,
        size: f32,
        weight: TextWeight,
        color: Color,
        rtl: bool,
        align: TextAlign,
        valign: VAlign,
        wrap: bool,
    },
    PushClip(Rect),
    PopClip,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiAction {
    SwitchTab(ActiveTab),
    OpenHomeGoal(HomeGoal),
    ToggleHomeTasks,
    ToggleTheme,
    ElevateAdmin,
    RefreshDrives,
    RunFastOverview,
    CancelFastOverview,
    PickAdvisoryProfile,
    RunProfileAdvisory,
    CancelProfileAdvisory,

    // Cleaner (+ WizTree inventory & smart findings)
    SelectCleanerDrive(String),
    SetCleanerSubTab(CleanerSubTab),
    RunAnalyze,
    RequestConfirmClean,
    CancelConfirmClean,
    ConfirmClean,
    RunUndo,
    ToggleExpandItem(usize),
    ToggleSafeItem(usize),
    PickDuplicateFiles,
    VerifyDuplicateFiles,
    SetDuplicateRetentionIntent {
        report_id: u64,
        group_index: usize,
        revision: u64,
        input_number: usize,
        keep: bool,
    },
    SafePagePrevious,
    SafePageNext,
    ToggleSmartFinding(String),
    ToggleSmartSelectAll,
    QuarantineSelectedSmart,
    DrillTreeNode(u64, String),
    TreeGoUp,
    QuarantineTreePath(PathBuf),

    // AppMove + Unused Advisor + Personal Folders
    SetAppSubTab(AppSubTab),
    SelectAppMoveTarget(String),
    RefreshApps,
    RequestMoveApp(usize),
    CancelMoveApp,
    ConfirmMoveApp(usize),
    RestoreApp(String),
    UninstallApp(usize),
    RepairApp(usize),
    MovePersonalFolder(usize),

    // Transfer & Backup Suite (PCTrans Pro)
    SetTransferSubTab(TransferSubTab),
    RefreshTransferHub,
    ReviewArchiveSourcePaths,
    ArchiveSourcePathReader {
        request_id: u64,
        row: ArchivePathRow,
        page: Option<usize>,
        command: ArchivePathCommand,
    },
    ReviewListedArchive {
        generation: u64,
        ordinal: usize,
        open: bool,
    },
    ConfirmArchiveTarget(String),
    CreatePersonalBackup(String),
    RestoreBackup(PathBuf, String),
    StartLanReceive,
    SelectRescueSourceDrive(String),
    ScanOfflineDrive,
    RescueOfflineProfile(usize),
    ToggleRevealKey(String),
    ExportProductKeys,

    // Undelete (Disk Drill Pro)
    SetUndeleteSubTab(UndeleteSubTab),
    SetUndeleteFilter(UndeleteCategoryFilter),
    ToggleUndeletePreview(String),
    RecoveryRecordedText(RecoveryTextAction),
    RefreshDiskHealth,
    RunVaultSnapshot,
    RunByteBackup,
    SelectUndeleteSource(String),
    PickUndeleteFolder,
    QuickSetUndeleteDestDrive(String),
    RunUndeleteQuick,
    RunUndeleteDeep,
    ToggleUndeleteSelect(String),
    ToggleUndeleteSelectAll,
    RunUndeleteRecover,

    // Settings
    ToggleRefpack,
    ToggleLiveQuery,
    SetQuarantineDays(u32),
}

#[derive(Debug, Clone)]
pub struct HitRegion {
    pub rect: Rect,
    pub action: UiAction,
}

#[derive(Debug, Clone)]
pub struct ScrollbarGeometry {
    pub track: Rect,
    pub thumb: Rect,
    pub max_scroll: f32,
}

// A keyboard reading position, not an action or a pointer target.
// Ordinal disambiguates duplicate names/IDs within the accepted report.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SmartEvidenceKey {
    drive: String,
    scan_id: u64,
    ordinal: usize,
    id: String,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone)]
struct SmartEvidenceRow {
    key: SmartEvidenceKey,
    rect: Rect,
}

// The scope is a snapshot of a recorded projection, never file authority.
#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
struct TreeEvidenceScope {
    drive: String,
    scan_id: u64,
    projection_revision: u64,
    stack: Vec<(u64, String)>,
    folders_only: bool,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TreeEvidenceKey {
    scope: Arc<TreeEvidenceScope>,
    ordinal: usize,
    frn: u64,
    parent_frn: u64,
    is_dir: bool,
    name: String,
    path: OsString,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone)]
struct TreeEvidenceRow {
    key: TreeEvidenceKey,
    rect: Rect,
}

// One local Preview control per current projected result. The active
// result uses its evidence-card Close, not a second keyboard stop at the row.
#[derive(Debug, Clone)]
struct RecoveryPreviewTarget {
    hit: HitRegion,
    evidence: Rect,
    close: bool,
}

// A displayed profile position is not source identity or permission to copy.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RescueEvidenceKey {
    selected_drive: String,
    drive: String,
    ordinal: usize,
    id: String,
    username: String,
    folder_label: String,
    source: OsString,
    size_bytes: u64,
    file_count: u64,
    preview: Option<OsString>,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone)]
struct RescueEvidenceRow {
    key: RescueEvidenceKey,
    rect: Rect,
}

// A current recorded Move row is a reading position, never a move command.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AppMoveEvidenceKey {
    target_drive: String,
    ordinal: usize,
    id: String,
    name: String,
    install_path: OsString,
    drive: String,
    secondary: String,
    size_origin: AppSizeOrigin,
    visible_bytes: Option<u64>,
    moved: bool,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone)]
struct AppMoveEvidenceRow {
    key: AppMoveEvidenceKey,
    rect: Rect,
}

#[derive(Debug, Clone)]
pub struct Scene {
    pub width: f32,
    pub height: f32,
    pub content_viewport: Rect,
    advisory_controls: Option<Rect>,
    advisory_status_bottom: Option<f32>,
    pub content_height: f32,
    pub max_scroll: f32,
    pub scroll_offset: f32,
    pub scrollbar: Option<ScrollbarGeometry>,
    pub cmds: Vec<DrawCmd>,
    pub hits: Vec<HitRegion>,
    keyboard_targets: Vec<HitRegion>,
    #[cfg(any(windows, test))]
    smart_evidence_rows: Vec<SmartEvidenceRow>,
    #[cfg(any(windows, test))]
    tree_evidence_rows: Vec<TreeEvidenceRow>,
    #[cfg(any(windows, test))]
    rescue_evidence_rows: Vec<RescueEvidenceRow>,
    #[cfg(any(windows, test))]
    appmove_evidence_rows: Vec<AppMoveEvidenceRow>,
    duplicate_entry: Option<Rect>,
    retention_focus_rows: Vec<(UiAction, Rect)>,
    appmove_confirmation_card: Option<(usize, Rect)>,
    recovery_preview_card: Option<Rect>,
    recovery_preview_openers: Vec<(String, Rect)>,
    recovery_preview_targets: Vec<RecoveryPreviewTarget>,
    archive_path_reader_card: Option<(u64, ArchivePathRow, Rect)>,
    archive_path_reader_openers: Vec<(u64, ArchivePathRow, Rect)>,
    #[cfg(any(windows, test))]
    selected_recovery_source: Option<String>,
}

impl Scene {
    pub fn keyboard_target(&self, action: &UiAction) -> Option<&HitRegion> {
        if matches!(action, UiAction::ToggleUndeletePreview(_)) {
            return self
                .recovery_preview_keyboard_target(action)
                .map(|target| &target.hit);
        }
        self.keyboard_targets.iter().find(|h| &h.action == action)
    }

    fn recovery_preview_keyboard_target(
        &self,
        action: &UiAction,
    ) -> Option<&RecoveryPreviewTarget> {
        self.recovery_preview_targets
            .iter()
            .find(|target| &target.hit.action == action)
    }

    // One logical stop in the existing cycle, before the first local reader
    // control if present, otherwise at wrap. Ordinary target order is unchanged.
    #[cfg(any(windows, test))]
    pub(crate) fn recovery_preview_tab_target(
        &self,
        current: Option<&UiAction>,
        backward: bool,
    ) -> Option<&HitRegion> {
        let group = &self.recovery_preview_targets;
        let entry = group.iter().find(|target| target.close).or_else(|| {
            if backward {
                group.last()
            } else {
                group.first()
            }
        })?;
        let ordinary = &self.keyboard_targets;
        let len = ordinary.len();
        if len == 0 {
            return current.is_none().then_some(&entry.hit);
        }
        let insertion = ordinary
            .iter()
            .position(|target| matches!(target.action, UiAction::RecoveryRecordedText(_)))
            .unwrap_or(len);
        let before = (insertion + len - 1) % len;
        let after = insertion % len;
        if current.is_some_and(|action| self.recovery_preview_keyboard_target(action).is_some()) {
            return ordinary.get(if backward { before } else { after });
        }
        (current == Some(&ordinary[if backward { after } else { before }].action))
            .then_some(&entry.hit)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn step_recovery_preview_target(
        &self,
        current: &UiAction,
        backward: bool,
    ) -> Option<&HitRegion> {
        self.offset_recovery_preview_target(current, backward, 1)
    }

    // Page movement stays within the actual capped projection. The active
    // card Close occupies its original ordinal, but not a result row's height.
    #[cfg(any(windows, test))]
    pub(crate) fn page_recovery_preview_target(
        &self,
        current: &UiAction,
        backward: bool,
    ) -> Option<&HitRegion> {
        let step = self
            .recovery_preview_targets
            .iter()
            .find(|entry| !entry.close && entry.evidence.h.is_finite() && entry.evidence.h > 0.0)
            .map_or(1, |entry| {
                ((self.content_viewport.h - 16.0).max(0.0) / entry.evidence.h)
                    .floor()
                    .max(1.0) as usize
            });
        self.offset_recovery_preview_target(current, backward, step)
    }

    #[cfg(any(windows, test))]
    fn offset_recovery_preview_target(
        &self,
        current: &UiAction,
        backward: bool,
        step: usize,
    ) -> Option<&HitRegion> {
        let group = &self.recovery_preview_targets;
        let index = group
            .iter()
            .position(|entry| &entry.hit.action == current)?;
        let next = if backward {
            index.saturating_sub(step)
        } else {
            index.saturating_add(step).min(group.len() - 1)
        };
        group.get(next).map(|entry| &entry.hit)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn keyboard_focus_overlay(
        &self,
        action: &UiAction,
        theme: ThemeMode,
    ) -> Option<DrawCmd> {
        if matches!(action, UiAction::ToggleUndeletePreview(_))
            && self.keyboard_activation(action, false).is_none()
        {
            return None;
        }
        let target = self.keyboard_target(action)?.rect;
        let filled_focus = match action {
            UiAction::ConfirmClean => true,
            UiAction::SelectUndeleteSource(letter) => self
                .selected_recovery_source
                .as_deref()
                .is_some_and(|selected| selected.eq_ignore_ascii_case(letter)),
            _ => false,
        };
        let (rect, width, color) = if filled_focus {
            // Keep both edges of the stronger ring on the button's solid fill,
            // away from the surrounding card and neighboring controls.
            const INSET: f32 = 2.0;
            (
                Rect::new(
                    target.x + INSET,
                    target.y + INSET,
                    target.w - 2.0 * INSET,
                    target.h - 2.0 * INSET,
                ),
                3.0,
                Color::WHITE,
            )
        } else {
            let color = if theme.is_dark() {
                Color::rgb(147, 197, 253)
            } else {
                Color::rgb(30, 64, 175)
            };
            (target, 2.5, color)
        };
        Some(DrawCmd::StrokeRoundedRect {
            rect,
            radius: 7.0,
            width,
            color,
        })
    }

    /// Reveals both profile actions without assigning or activating focus.
    pub fn reveal_advisory_controls(&self) -> Option<f32> {
        self.reveal_advisory_band(None)
    }

    /// Reveals the review action and status, including the first row of a nonempty result.
    pub fn reveal_advisory_status(&self) -> Option<f32> {
        self.reveal_advisory_band(Some(self.advisory_status_bottom?))
    }

    #[cfg(any(windows, test))]
    pub(crate) fn follows_advisory_status(&self) -> bool {
        self.reveal_advisory_status()
            .is_some_and(|scroll| (scroll - self.scroll_offset).abs() < 0.5)
    }

    fn reveal_advisory_band(&self, status_bottom: Option<f32>) -> Option<f32> {
        let controls = self.advisory_controls?;
        let lower_edge = status_bottom.unwrap_or_else(|| controls.bottom());
        let view_top = self.content_viewport.y + 8.0;
        let view_bottom = self.content_viewport.bottom() - 8.0;
        let delta = if controls.y < view_top {
            controls.y - view_top
        } else if lower_edge > view_bottom {
            lower_edge - view_bottom
        } else {
            0.0
        };
        Some((self.scroll_offset + delta).clamp(0.0, self.max_scroll))
    }

    pub fn next_keyboard_target(
        &self,
        current: Option<&UiAction>,
        backward: bool,
    ) -> Option<&HitRegion> {
        let len = self.keyboard_targets.len();
        if len == 0 {
            return None;
        }
        let index = current.and_then(|action| {
            self.keyboard_targets
                .iter()
                .position(|h| &h.action == action)
        });
        if index.is_none() && self.keyboard_targets[0].action == UiAction::CancelConfirmClean {
            return self.keyboard_targets.first();
        }
        let next = if backward {
            index.map_or(len - 1, |i| if i == 0 { len - 1 } else { i - 1 })
        } else {
            index.map_or(0, |i| (i + 1) % len)
        };
        self.keyboard_targets.get(next)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn smart_evidence_edge(&self, backward: bool) -> Option<&SmartEvidenceKey> {
        let row = if backward {
            self.smart_evidence_rows.last()?
        } else {
            self.smart_evidence_rows.first()?
        };
        Some(&row.key)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn step_smart_evidence(
        &self,
        current: &SmartEvidenceKey,
        backward: bool,
    ) -> Option<&SmartEvidenceKey> {
        let index = self
            .smart_evidence_rows
            .iter()
            .position(|row| &row.key == current)?;
        let next = if backward {
            index.saturating_sub(1)
        } else {
            (index + 1).min(self.smart_evidence_rows.len() - 1)
        };
        Some(&self.smart_evidence_rows[next].key)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn smart_evidence_rect(&self, key: &SmartEvidenceKey) -> Option<Rect> {
        self.smart_evidence_rows
            .iter()
            .find(|row| &row.key == key)
            .map(|row| row.rect)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn reveal_smart_evidence(&self, key: &SmartEvidenceKey) -> Option<f32> {
        let row = self.smart_evidence_rect(key)?;
        let vp = self.content_viewport;
        let delta = if row.y < vp.y + 8.0 {
            row.y - (vp.y + 8.0)
        } else if row.bottom() > vp.bottom() - 8.0 {
            row.bottom() - (vp.bottom() - 8.0)
        } else {
            0.0
        };
        Some((self.scroll_offset + delta).clamp(0.0, self.max_scroll))
    }

    #[cfg(any(windows, test))]
    pub(crate) fn smart_evidence_overlay(
        &self,
        key: &SmartEvidenceKey,
        theme: ThemeMode,
    ) -> Option<DrawCmd> {
        let row = self.smart_evidence_rect(key)?;
        if row.intersect(self.content_viewport) != Some(row) {
            return None;
        }
        // Origin captions occupy y+2..18 and y+44..60; compact text ends at y+120.
        // Keep the 2-DIP stroke in either the 62- or 124-DIP row's perimeter.
        Some(DrawCmd::StrokeRoundedRect {
            rect: Rect::new(row.x + 1.0, row.y + 1.0, row.w - 2.0, row.h - 2.0),
            radius: 6.0,
            width: 2.0,
            color: if theme.is_dark() {
                Color::rgb(147, 197, 253)
            } else {
                Color::rgb(30, 64, 175)
            },
        })
    }

    #[cfg(any(windows, test))]
    pub(crate) fn tree_evidence_edge(&self, backward: bool) -> Option<&TreeEvidenceKey> {
        let row = if backward {
            self.tree_evidence_rows.last()?
        } else {
            self.tree_evidence_rows.first()?
        };
        Some(&row.key)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn step_tree_evidence(
        &self,
        current: &TreeEvidenceKey,
        backward: bool,
    ) -> Option<&TreeEvidenceKey> {
        let index = self
            .tree_evidence_rows
            .iter()
            .position(|row| &row.key == current)?;
        let next = if backward {
            index.saturating_sub(1)
        } else {
            (index + 1).min(self.tree_evidence_rows.len() - 1)
        };
        Some(&self.tree_evidence_rows[next].key)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn tree_evidence_rect(&self, key: &TreeEvidenceKey) -> Option<Rect> {
        self.tree_evidence_rows
            .iter()
            .find(|row| &row.key == key)
            .map(|row| row.rect)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn reveal_tree_evidence(&self, key: &TreeEvidenceKey) -> Option<f32> {
        let row = self.tree_evidence_rect(key)?;
        let vp = self.content_viewport;
        let delta = if row.y < vp.y + 8.0 {
            row.y - (vp.y + 8.0)
        } else if row.bottom() > vp.bottom() - 8.0 {
            row.bottom() - (vp.bottom() - 8.0)
        } else {
            0.0
        };
        Some((self.scroll_offset + delta).clamp(0.0, self.max_scroll))
    }

    #[cfg(any(windows, test))]
    pub(crate) fn tree_evidence_overlay(
        &self,
        key: &TreeEvidenceKey,
        theme: ThemeMode,
    ) -> Option<DrawCmd> {
        let row = self.tree_evidence_rect(key)?;
        if row.intersect(self.content_viewport) != Some(row) {
            return None;
        }
        // The existing 54-DIP row includes both observation and pointer affordances.
        // Reading focus draws only its perimeter and contributes no hit target.
        Some(DrawCmd::StrokeRoundedRect {
            rect: Rect::new(row.x + 1.0, row.y + 1.0, row.w - 2.0, row.h - 2.0),
            radius: 6.0,
            width: 2.0,
            color: if theme.is_dark() {
                Color::rgb(147, 197, 253)
            } else {
                Color::rgb(30, 64, 175)
            },
        })
    }

    #[cfg(any(windows, test))]
    pub(crate) fn rescue_evidence_edge(&self, backward: bool) -> Option<&RescueEvidenceKey> {
        let row = if backward {
            self.rescue_evidence_rows.last()?
        } else {
            self.rescue_evidence_rows.first()?
        };
        Some(&row.key)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn step_rescue_evidence(
        &self,
        current: &RescueEvidenceKey,
        backward: bool,
    ) -> Option<&RescueEvidenceKey> {
        let index = self
            .rescue_evidence_rows
            .iter()
            .position(|row| &row.key == current)?;
        let next = if backward {
            index.saturating_sub(1)
        } else {
            (index + 1).min(self.rescue_evidence_rows.len() - 1)
        };
        Some(&self.rescue_evidence_rows[next].key)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn rescue_evidence_rect(&self, key: &RescueEvidenceKey) -> Option<Rect> {
        self.rescue_evidence_rows
            .iter()
            .find(|row| &row.key == key)
            .map(|row| row.rect)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn reveal_rescue_evidence(&self, key: &RescueEvidenceKey) -> Option<f32> {
        let row = self.rescue_evidence_rect(key)?;
        let vp = self.content_viewport;
        let delta = if row.y < vp.y + 8.0 {
            row.y - (vp.y + 8.0)
        } else if row.bottom() > vp.bottom() - 8.0 {
            row.bottom() - (vp.bottom() - 8.0)
        } else {
            0.0
        };
        Some((self.scroll_offset + delta).clamp(0.0, self.max_scroll))
    }

    #[cfg(any(windows, test))]
    pub(crate) fn rescue_evidence_overlay(
        &self,
        key: &RescueEvidenceKey,
        theme: ThemeMode,
    ) -> Option<DrawCmd> {
        let row = self.rescue_evidence_rect(key)?;
        if row.intersect(self.content_viewport) != Some(row) {
            return None;
        }
        // Keep the full existing row and any recorded destination preview
        // together in view; the reading perimeter contributes no hit target.
        Some(DrawCmd::StrokeRoundedRect {
            rect: Rect::new(row.x + 1.0, row.y + 1.0, row.w - 2.0, row.h - 2.0),
            radius: 6.0,
            width: 2.0,
            color: if theme.is_dark() {
                Color::rgb(147, 197, 253)
            } else {
                Color::rgb(30, 64, 175)
            },
        })
    }

    #[cfg(any(windows, test))]
    pub(crate) fn appmove_evidence_edge(&self, backward: bool) -> Option<&AppMoveEvidenceKey> {
        let row = if backward {
            self.appmove_evidence_rows.last()?
        } else {
            self.appmove_evidence_rows.first()?
        };
        Some(&row.key)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn step_appmove_evidence(
        &self,
        current: &AppMoveEvidenceKey,
        backward: bool,
    ) -> Option<&AppMoveEvidenceKey> {
        let index = self
            .appmove_evidence_rows
            .iter()
            .position(|row| &row.key == current)?;
        let next = if backward {
            index.saturating_sub(1)
        } else {
            (index + 1).min(self.appmove_evidence_rows.len() - 1)
        };
        Some(&self.appmove_evidence_rows[next].key)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn appmove_evidence_rect(&self, key: &AppMoveEvidenceKey) -> Option<Rect> {
        self.appmove_evidence_rows
            .iter()
            .find(|row| &row.key == key)
            .map(|row| row.rect)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn reveal_appmove_evidence(&self, key: &AppMoveEvidenceKey) -> Option<f32> {
        let row = self.appmove_evidence_rect(key)?;
        let vp = self.content_viewport;
        let delta = if row.y < vp.y + 8.0 {
            row.y - (vp.y + 8.0)
        } else if row.bottom() > vp.bottom() - 8.0 {
            row.bottom() - (vp.bottom() - 8.0)
        } else {
            0.0
        };
        Some((self.scroll_offset + delta).clamp(0.0, self.max_scroll))
    }

    #[cfg(any(windows, test))]
    pub(crate) fn appmove_evidence_overlay(
        &self,
        key: &AppMoveEvidenceKey,
        theme: ThemeMode,
    ) -> Option<DrawCmd> {
        let row = self.appmove_evidence_rect(key)?;
        if row.intersect(self.content_viewport) != Some(row) {
            return None;
        }
        // Highlight the full existing 62-DIP row, not its pointer action.
        Some(DrawCmd::StrokeRoundedRect {
            rect: Rect::new(row.x + 1.0, row.y + 1.0, row.w - 2.0, row.h - 2.0),
            radius: 6.0,
            width: 2.0,
            color: if theme.is_dark() {
                Color::rgb(147, 197, 253)
            } else {
                Color::rgb(30, 64, 175)
            },
        })
    }

    // Local keep-intent focus is meaningful only with its identifying
    // original numbered path in view. All other action geometry stays as before.
    fn keyboard_evidence_rect(&self, action: &UiAction) -> Option<Rect> {
        let button = self.keyboard_target(action)?.rect;
        if matches!(action, UiAction::ToggleUndeletePreview(_)) {
            return self
                .recovery_preview_keyboard_target(action)
                .map(|target| target.evidence);
        }
        if matches!(action, UiAction::SetDuplicateRetentionIntent { .. }) {
            self.retention_focus_rows
                .iter()
                .find_map(|(key, row)| (key == action).then_some(*row))
        } else {
            Some(button)
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn reveal_keyboard_target(&self, action: &UiAction) -> Option<f32> {
        let target = self.keyboard_evidence_rect(action)?;
        let vp = self.content_viewport;
        let delta = if target.y < vp.y + 8.0 {
            target.y - (vp.y + 8.0)
        } else if target.bottom() > vp.bottom() - 8.0 {
            target.bottom() - (vp.bottom() - 8.0)
        } else {
            0.0
        };
        Some((self.scroll_offset + delta).clamp(0.0, self.max_scroll))
    }

    #[cfg(any(windows, test))]
    pub(crate) fn overview_replacement_focus(&self, previous: &UiAction) -> Option<UiAction> {
        let preferred = match previous {
            // Keep the chooser focused on return. The user must Tab to the distinct
            // observation button rather than accidentally carrying Enter across dialogs.
            UiAction::PickAdvisoryProfile => UiAction::PickAdvisoryProfile,
            UiAction::CancelFastOverview => UiAction::RunFastOverview,
            UiAction::CancelProfileAdvisory => UiAction::RunProfileAdvisory,
            _ => return None,
        };
        self.keyboard_target(&preferred)
            .or_else(|| self.keyboard_target(&UiAction::PickAdvisoryProfile))
            .map(|target| target.action.clone())
    }

    /// Reveal the Duplicate card without clipping the subtab that selected it.
    /// A visible entry keeps its current scroll, including during verification.
    pub fn reveal_duplicate_entry(&self) -> Option<f32> {
        let card = self.duplicate_entry?;
        let nav_y = self
            .keyboard_target(&UiAction::SetCleanerSubTab(CleanerSubTab::Duplicates))
            .map_or(card.y, |nav| nav.rect.y.min(card.y));
        let top = self.content_viewport.y + 8.0;
        let bottom = self.content_viewport.bottom() - 8.0;
        let delta = if nav_y < top {
            nav_y - top
        } else if card.bottom() > bottom {
            card.bottom() - bottom
        } else {
            0.0
        };
        Some((self.scroll_offset + delta).clamp(0.0, self.max_scroll))
    }

    /// Reveal only the actual rendered inline review for this selected index.
    /// This is scroll geometry, never action eligibility.
    pub fn reveal_appmove_confirmation(&self, idx: usize) -> Option<f32> {
        let (_, card) = self
            .appmove_confirmation_card
            .filter(|(selected, _)| *selected == idx)?;
        let top = self.content_viewport.y + 8.0;
        let bottom = self.content_viewport.bottom() - 8.0;
        let delta = if card.h > bottom - top || card.y < top {
            card.y - top
        } else if card.bottom() > bottom {
            card.bottom() - bottom
        } else {
            0.0
        };
        Some((self.scroll_offset + delta).clamp(0.0, self.max_scroll))
    }

    /// The evidence card and row Preview buttons share a toggle action. Keep
    /// their unclipped geometry independent, so revealing one never activates another.
    pub fn reveal_recovery_preview_card(&self) -> Option<f32> {
        let card = self.recovery_preview_card?;
        let top = self.content_viewport.y + 8.0;
        let bottom = self.content_viewport.bottom() - 8.0;
        let delta = if card.y < top {
            card.y - top
        } else if card.bottom() > bottom {
            card.bottom() - bottom
        } else {
            0.0
        };
        Some((self.scroll_offset + delta).clamp(0.0, self.max_scroll))
    }

    fn recovery_preview_opener(&self, id: &str) -> Option<Rect> {
        self.recovery_preview_openers
            .iter()
            .find(|(row_id, _)| row_id == id)
            .map(|(_, rect)| *rect)
    }

    pub fn recovery_preview_origin_y(&self, id: &str) -> Option<f32> {
        let opener = self.recovery_preview_opener(id)?;
        opener.intersect(self.content_viewport)?;
        Some(opener.y.clamp(
            self.content_viewport.y + 8.0,
            self.content_viewport.bottom() - 8.0 - opener.h,
        ))
    }

    pub fn restore_recovery_preview_row(&self, id: &str, origin_y: f32) -> Option<f32> {
        let opener = self.recovery_preview_opener(id)?;
        let target_y = origin_y.clamp(
            self.content_viewport.y + 8.0,
            self.content_viewport.bottom() - 8.0 - opener.h,
        );
        Some((self.scroll_offset + opener.y - target_y).clamp(0.0, self.max_scroll))
    }

    /// Reveal the actual current reader card/opener within the content pane,
    /// not the whole window. Large cards align at their top and remain scrollable.
    pub fn reveal_archive_path_reader(
        &self,
        request_id: u64,
        row: ArchivePathRow,
        opened: bool,
    ) -> Option<f32> {
        let rect = if opened {
            self.archive_path_reader_card
                .filter(|(generation, source, _)| *generation == request_id && *source == row)?
                .2
        } else {
            self.archive_path_reader_openers
                .iter()
                .find(|(generation, source, _)| *generation == request_id && *source == row)?
                .2
        };
        let top = self.content_viewport.y + 8.0;
        let bottom = self.content_viewport.bottom() - 8.0;
        let delta = if rect.h > bottom - top || rect.y < top {
            rect.y - top
        } else if rect.bottom() > bottom {
            rect.bottom() - bottom
        } else {
            0.0
        };
        Some((self.scroll_offset + delta).clamp(0.0, self.max_scroll))
    }

    /// Keyboard activation requires a current, enabled target fully inside the viewport.
    /// A repeated keydown must never activate a newly focused control.
    pub fn keyboard_activation(&self, focus: &UiAction, repeat: bool) -> Option<UiAction> {
        if repeat {
            return None;
        }
        let r = self.keyboard_evidence_rect(focus)?;
        let vp = self.content_viewport;
        if r.x < vp.x || r.y < vp.y || r.right() > vp.right() || r.bottom() > vp.bottom() {
            return None;
        }
        if let Some(target) = self.recovery_preview_keyboard_target(focus) {
            let button = target.hit.rect;
            if self.hit_test(button.x + button.w * 0.5, button.y + button.h * 0.5) != Some(focus) {
                return None;
            }
        }
        Some(focus.clone())
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<&UiAction> {
        // Reverse order so topmost element wins.
        for h in self.hits.iter().rev() {
            if h.rect.contains(x, y) {
                return Some(&h.action);
            }
        }
        None
    }
}

/// The first pages get a separate allowlist; a newly drawn enabled mouse button
/// in either flow does not thereby gain keyboard execution.
pub(crate) fn first_screen_read_only_key(state: &AppState, action: &UiAction) -> bool {
    match (state.tab, action) {
        (ActiveTab::Undelete, UiAction::SetUndeleteSubTab(UndeleteSubTab::Recovery)) => {
            state.undelete_subtab != UndeleteSubTab::Recovery
        }
        (
            ActiveTab::Undelete,
            UiAction::SelectUndeleteSource(_)
            | UiAction::RunUndeleteQuick
            | UiAction::RunUndeleteDeep
            | UiAction::PickUndeleteFolder,
        ) => state.undelete_subtab == UndeleteSubTab::Recovery && !state.undelete_busy(),
        (ActiveTab::Undelete, UiAction::RecoveryRecordedText(action)) => {
            state.can_recovery_text_action(action)
        }
        (ActiveTab::Undelete, UiAction::ToggleUndeletePreview(id)) => {
            state.undelete_subtab == UndeleteSubTab::Recovery
                && !state.undelete_busy()
                && state
                    .visible_undelete_entries()
                    .any(|entry| &entry.id == id)
        }
        (
            ActiveTab::Transfer,
            UiAction::SetTransferSubTab(
                sub @ (TransferSubTab::BackupRestore | TransferSubTab::LanTransfer),
            ),
        ) => state.transfer_subtab != *sub,
        (ActiveTab::Transfer, UiAction::ReviewArchiveSourcePaths) => {
            state.can_request_archive_source_paths()
        }
        (
            ActiveTab::Transfer,
            UiAction::ArchiveSourcePathReader {
                request_id,
                row,
                page,
                command,
            },
        ) => state.can_archive_path_reader_action(*request_id, *row, *page, *command),
        (
            ActiveTab::Transfer,
            UiAction::ReviewListedArchive {
                generation,
                ordinal,
                open,
            },
        ) => state.can_archive_list_detail_action(*generation, *ordinal, *open),
        (ActiveTab::Transfer, UiAction::RefreshTransferHub) => {
            state.transfer_subtab == TransferSubTab::BackupRestore
                && state.can_refresh_transfer_hub()
        }
        _ => false,
    }
}

fn scoped_keyboard_action(action: &UiAction) -> bool {
    matches!(
        action,
        UiAction::OpenHomeGoal(_)
            | UiAction::ToggleHomeTasks
            | UiAction::RunFastOverview
            | UiAction::CancelFastOverview
            | UiAction::PickAdvisoryProfile
            | UiAction::RunProfileAdvisory
            | UiAction::CancelProfileAdvisory
            | UiAction::SelectCleanerDrive(_)
            | UiAction::SetCleanerSubTab(
                CleanerSubTab::Safe
                    | CleanerSubTab::Smart
                    | CleanerSubTab::Duplicates
                    | CleanerSubTab::Tree
            )
            | UiAction::PickDuplicateFiles
            | UiAction::VerifyDuplicateFiles
            | UiAction::SetDuplicateRetentionIntent { .. }
            | UiAction::RunAnalyze
            | UiAction::RequestConfirmClean
            | UiAction::CancelConfirmClean
            | UiAction::ConfirmClean
            | UiAction::ToggleExpandItem(_)
            | UiAction::ToggleSafeItem(_)
            | UiAction::SafePagePrevious
            | UiAction::SafePageNext
            | UiAction::TreeGoUp
            | UiAction::SetUndeleteSubTab(UndeleteSubTab::Recovery)
            | UiAction::SelectUndeleteSource(_)
            | UiAction::RunUndeleteQuick
            | UiAction::RunUndeleteDeep
            | UiAction::PickUndeleteFolder
            | UiAction::RecoveryRecordedText(_)
            | UiAction::SetTransferSubTab(
                TransferSubTab::BackupRestore | TransferSubTab::LanTransfer
            )
            | UiAction::RefreshTransferHub
            | UiAction::ReviewArchiveSourcePaths
            | UiAction::ArchiveSourcePathReader { .. }
            | UiAction::ReviewListedArchive { .. }
    )
}

struct Builder<'a> {
    p: Palette,
    advisory_controls: Option<Rect>,
    advisory_status_bottom: Option<f32>,
    hovered: Option<&'a UiAction>,
    pressed: Option<&'a UiAction>,
    clip_rect: Option<Rect>,
    cmds: Vec<DrawCmd>,
    hits: Vec<HitRegion>,
    keyboard_targets: Vec<HitRegion>,
    #[cfg(any(windows, test))]
    smart_evidence_rows: Vec<SmartEvidenceRow>,
    #[cfg(any(windows, test))]
    tree_evidence_rows: Vec<TreeEvidenceRow>,
    #[cfg(any(windows, test))]
    rescue_evidence_rows: Vec<RescueEvidenceRow>,
    #[cfg(any(windows, test))]
    appmove_evidence_rows: Vec<AppMoveEvidenceRow>,
    duplicate_entry: Option<Rect>,
    retention_focus_rows: Vec<(UiAction, Rect)>,
    appmove_confirmation_card: Option<(usize, Rect)>,
    recovery_preview_card: Option<Rect>,
    recovery_preview_openers: Vec<(String, Rect)>,
    recovery_preview_targets: Vec<RecoveryPreviewTarget>,
    archive_path_reader_card: Option<(u64, ArchivePathRow, Rect)>,
    archive_path_reader_openers: Vec<(u64, ArchivePathRow, Rect)>,
}

impl<'a> Builder<'a> {
    fn new(p: Palette, hovered: Option<&'a UiAction>, pressed: Option<&'a UiAction>) -> Self {
        Self {
            p,
            advisory_controls: None,
            advisory_status_bottom: None,
            hovered,
            pressed,
            clip_rect: None,
            cmds: Vec::with_capacity(256),
            hits: Vec::with_capacity(48),
            keyboard_targets: Vec::new(),
            #[cfg(any(windows, test))]
            smart_evidence_rows: Vec::new(),
            #[cfg(any(windows, test))]
            tree_evidence_rows: Vec::new(),
            #[cfg(any(windows, test))]
            rescue_evidence_rows: Vec::new(),
            #[cfg(any(windows, test))]
            appmove_evidence_rows: Vec::new(),
            duplicate_entry: None,
            retention_focus_rows: Vec::new(),
            appmove_confirmation_card: None,
            recovery_preview_card: None,
            recovery_preview_openers: Vec::new(),
            recovery_preview_targets: Vec::new(),
            archive_path_reader_card: None,
            archive_path_reader_openers: Vec::new(),
        }
    }

    fn is_hovered(&self, act: &UiAction) -> bool {
        self.hovered == Some(act)
    }

    fn is_pressed(&self, act: &UiAction) -> bool {
        self.pressed == Some(act)
    }

    fn push_hit(&mut self, rect: Rect, action: UiAction) {
        // The scrollable keyboard order must not omit controls below the visible window.
        if scoped_keyboard_action(&action) {
            self.keyboard_targets.push(HitRegion {
                rect,
                action: action.clone(),
            });
        }
        self.push_pointer_hit(rect, action);
    }

    fn push_pointer_hit(&mut self, rect: Rect, action: UiAction) {
        let effective = match self.clip_rect {
            Some(clip) => match rect.intersect(clip) {
                Some(r) => r,
                None => return,
            },
            None => rect,
        };
        self.hits.push(HitRegion {
            rect: effective,
            action,
        });
    }

    fn fill_rounded(&mut self, rect: Rect, radius: f32, color: Color) {
        self.cmds.push(DrawCmd::FillRoundedRect {
            rect,
            radius,
            color,
        });
    }

    fn stroke_rounded(&mut self, rect: Rect, radius: f32, width: f32, color: Color) {
        self.cmds.push(DrawCmd::StrokeRoundedRect {
            rect,
            radius,
            width,
            color,
        });
    }

    fn card(&mut self, rect: Rect) {
        self.fill_rounded(rect, 12.0, self.p.card);
        self.stroke_rounded(rect, 12.0, 1.0, self.p.border);
    }

    fn hairline(&mut self, x0: f32, x1: f32, y: f32) {
        self.cmds.push(DrawCmd::Line {
            x0,
            y0: y,
            x1,
            y1: y,
            width: 1.0,
            color: self.p.hairline,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        text: impl Into<String>,
        rect: Rect,
        size: f32,
        weight: TextWeight,
        color: Color,
        rtl: bool,
        align: TextAlign,
        valign: VAlign,
        wrap: bool,
    ) {
        self.cmds.push(DrawCmd::Text {
            text: text.into(),
            rect,
            size,
            weight,
            color,
            rtl,
            align,
            valign,
            wrap,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn button(
        &mut self,
        rect: Rect,
        label: &str,
        bg: Color,
        bg_hover: Color,
        fg: Color,
        border: Option<Color>,
        enabled: bool,
        action: UiAction,
    ) {
        let hovered = enabled && self.is_hovered(&action);
        let pressed = enabled && self.is_pressed(&action);
        let fill = if !enabled {
            self.p.track
        } else if pressed {
            Color {
                r: (bg_hover.r * 0.90).clamp(0.0, 1.0),
                g: (bg_hover.g * 0.90).clamp(0.0, 1.0),
                b: (bg_hover.b * 0.90).clamp(0.0, 1.0),
                a: bg_hover.a,
            }
        } else if hovered {
            bg_hover
        } else {
            bg
        };
        let text_color = if enabled { fg } else { self.p.muted };
        self.fill_rounded(rect, 9.0, fill);
        if let Some(bc) = border {
            self.stroke_rounded(rect, 9.0, 1.0, if enabled { bc } else { self.p.border });
        }
        self.text(
            label,
            Rect::new(rect.x + 8.0, rect.y, (rect.w - 16.0).max(8.0), rect.h),
            13.0,
            TextWeight::SemiBold,
            text_color,
            true,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
        if enabled {
            self.push_hit(rect, action);
        }
    }

    fn badge(&mut self, rect: Rect, label: &str, bg: Color, fg: Color, rtl: bool) {
        self.fill_rounded(rect, rect.h * 0.5, bg);
        self.text(
            label,
            Rect::new(rect.x + 6.0, rect.y, (rect.w - 12.0).max(8.0), rect.h),
            11.5,
            TextWeight::SemiBold,
            fg,
            rtl,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
    }

    fn status_banner(&mut self, rect: Rect, banner: &StatusBanner) {
        let (bg, fg) = self.p.tone_colors(banner.tone);
        self.fill_rounded(rect, 10.0, bg);
        self.stroke_rounded(rect, 10.0, 1.0, Color { a: 0.35, ..fg });
        self.text(
            &banner.text,
            Rect::new(
                rect.x + 14.0,
                rect.y + 4.0,
                (rect.w - 28.0).max(20.0),
                rect.h - 8.0,
            ),
            12.5,
            TextWeight::SemiBold,
            fg,
            true,
            TextAlign::Right,
            VAlign::Center,
            true,
        );
    }

    fn toggle_switch(&mut self, rect: Rect, on: bool, action: UiAction) {
        let bg = if on { self.p.accent } else { self.p.track };
        self.fill_rounded(rect, rect.h * 0.5, bg);
        let knob_r = (rect.h - 6.0) * 0.5;
        let cx = if on {
            rect.x + rect.w - knob_r - 3.0
        } else {
            rect.x + knob_r + 3.0
        };
        let cy = rect.y + rect.h * 0.5;
        self.cmds.push(DrawCmd::FillCircle {
            cx,
            cy,
            radius: knob_r,
            color: Color::WHITE,
        });
        self.push_hit(rect, action);
    }
}

pub fn build_scene(
    state: &AppState,
    width: f32,
    height: f32,
    hovered: Option<&UiAction>,
    pressed: Option<&UiAction>,
) -> Scene {
    let scroll = state.current_scroll();
    let scene = build_scene_at_scroll(state, width, height, hovered, pressed, scroll);
    if matches!(
        state.tab,
        ActiveTab::Home | ActiveTab::Overview | ActiveTab::Cleaner
    ) && scroll > scene.max_scroll
    {
        // A scope change, compact Cleaner grid or resize can shrink the page.
        // Render and hit-test from the same clamped geometry immediately.
        build_scene_at_scroll(state, width, height, hovered, pressed, scene.max_scroll)
    } else {
        scene
    }
}

fn build_scene_at_scroll(
    state: &AppState,
    width: f32,
    height: f32,
    hovered: Option<&UiAction>,
    pressed: Option<&UiAction>,
    raw_scroll: f32,
) -> Scene {
    let w = width.max(640.0);
    let h = height.max(460.0);
    let shell = neutral_shell_palette(state.theme);
    let p = if state.tab == ActiveTab::Home {
        shell
    } else {
        Palette::for_theme(state.theme)
    };
    let mut b = Builder::new(p, hovered, pressed);

    // Full canvas background
    b.cmds.push(DrawCmd::FillRect {
        rect: Rect::new(0.0, 0.0, w, h),
        color: p.canvas,
    });

    // Right-hand sidebar (RTL navigation rail)
    let sb_x = (w - SIDEBAR_WIDTH).max(0.0);
    let sb_rect = Rect::new(sb_x, 0.0, SIDEBAR_WIDTH, h);
    b.cmds.push(DrawCmd::FillRect {
        rect: sb_rect,
        color: shell.sidebar,
    });
    b.cmds.push(DrawCmd::Line {
        x0: sb_x,
        y0: 0.0,
        x1: sb_x,
        y1: h,
        width: 1.0,
        color: shell.border,
    });

    build_sidebar(&mut b, state, sb_rect, shell);

    // Main content viewport (to the left of the sidebar)
    let vp_w = sb_x;
    let content_viewport = Rect::new(0.0, 0.0, vp_w, h);

    // First compute content height and draw inside clipped, scrolled viewport.
    let col_w = (vp_w - CONTENT_PAD_X * 2.0).clamp(320.0, CONTENT_MAX_WIDTH);
    let col_x = ((vp_w - col_w) * 0.5).max(CONTENT_PAD_X);

    // Build content at y = CONTENT_PAD_Y - raw_scroll, clip to content_viewport.
    b.cmds.push(DrawCmd::PushClip(content_viewport));
    b.clip_rect = Some(content_viewport);

    let start_y = CONTENT_PAD_Y - raw_scroll;
    let mut y = start_y;

    if let Some(ref gb) = state.global_banner {
        b.status_banner(Rect::new(col_x, y, col_w, 42.0), gb);
        y += 54.0;
    }

    y = match state.tab {
        ActiveTab::Home => build_home_tab(&mut b, state.home_more, col_x, y, col_w),
        ActiveTab::Cleaner => build_cleaner_tab(&mut b, state, col_x, y, col_w),
        ActiveTab::AppMove => build_appmove_tab(&mut b, state, col_x, y, col_w),
        ActiveTab::Transfer => build_transfer_tab(&mut b, state, col_x, y, col_w),
        ActiveTab::Undelete => build_undelete_tab(&mut b, state, col_x, y, col_w),
        ActiveTab::Settings => build_settings_tab(&mut b, state, col_x, y, col_w),
        ActiveTab::Overview => build_overview_tab(&mut b, state, col_x, y, col_w),
    };

    let content_height = (y - start_y) + CONTENT_PAD_Y * 2.0;
    let max_scroll = (content_height - h).max(0.0);

    b.clip_rect = None;
    b.cmds.push(DrawCmd::PopClip);

    // Draw subtle vertical scrollbar on the LEFT edge of the RTL content pane when needed.
    let scrollbar = if max_scroll > 1.0 {
        let track_x = 6.0;
        let track_y = 10.0;
        let track_w = 7.0;
        let track_h = (h - 20.0).max(40.0);
        let visible_ratio = (h / content_height).clamp(0.12, 1.0);
        let thumb_h = (track_h * visible_ratio).max(34.0);
        let clamped_scroll = raw_scroll.clamp(0.0, max_scroll);
        let scroll_ratio = clamped_scroll / max_scroll;
        let thumb_y = track_y + (track_h - thumb_h) * scroll_ratio;
        let track = Rect::new(track_x, track_y, track_w, track_h);
        let thumb = Rect::new(track_x, thumb_y, track_w, thumb_h);
        b.fill_rounded(thumb, 3.5, p.scrollbar);
        Some(ScrollbarGeometry {
            track,
            thumb,
            max_scroll,
        })
    } else {
        None
    };

    if state.tab == ActiveTab::Overview {
        b.keyboard_targets.retain(|h| {
            matches!(
                h.action,
                UiAction::RunFastOverview
                    | UiAction::CancelFastOverview
                    | UiAction::PickAdvisoryProfile
                    | UiAction::RunProfileAdvisory
                    | UiAction::CancelProfileAdvisory
            )
        });
    } else if matches!(state.tab, ActiveTab::Undelete | ActiveTab::Transfer) {
        b.keyboard_targets
            .retain(|hit| first_screen_read_only_key(state, &hit.action));
    } else if !matches!(state.tab, ActiveTab::Home | ActiveTab::Cleaner) {
        b.keyboard_targets.clear();
    } else if state.tab == ActiveTab::Cleaner && state.pending_clean.is_some() {
        b.keyboard_targets.retain(|h| {
            matches!(
                h.action,
                UiAction::CancelConfirmClean
                    | UiAction::SafePagePrevious
                    | UiAction::SafePageNext
                    | UiAction::ConfirmClean
            )
        });
        // Start on Cancel and put deliberate confirmation after preview page controls.
        b.keyboard_targets.sort_by_key(|h| match h.action {
            UiAction::CancelConfirmClean => 0,
            UiAction::SafePageNext => 1,
            UiAction::SafePagePrevious => 2,
            _ => 3,
        });
    }

    Scene {
        width: w,
        height: h,
        content_viewport,
        advisory_controls: b.advisory_controls,
        advisory_status_bottom: b.advisory_status_bottom,
        content_height,
        max_scroll,
        scroll_offset: raw_scroll,
        scrollbar,
        cmds: b.cmds,
        hits: b.hits,
        keyboard_targets: b.keyboard_targets,
        #[cfg(any(windows, test))]
        smart_evidence_rows: b.smart_evidence_rows,
        #[cfg(any(windows, test))]
        tree_evidence_rows: b.tree_evidence_rows,
        #[cfg(any(windows, test))]
        rescue_evidence_rows: b.rescue_evidence_rows,
        #[cfg(any(windows, test))]
        appmove_evidence_rows: b.appmove_evidence_rows,
        duplicate_entry: b.duplicate_entry,
        retention_focus_rows: b.retention_focus_rows,
        appmove_confirmation_card: b.appmove_confirmation_card,
        recovery_preview_card: b.recovery_preview_card,
        recovery_preview_openers: b.recovery_preview_openers,
        recovery_preview_targets: b.recovery_preview_targets,
        archive_path_reader_card: b.archive_path_reader_card,
        archive_path_reader_openers: b.archive_path_reader_openers,
        #[cfg(any(windows, test))]
        selected_recovery_source: (state.tab == ActiveTab::Undelete
            && state.undelete_subtab == UndeleteSubTab::Recovery)
            .then(|| state.undelete_source_drive.clone()),
    }
}

// A pending request blocks new specified Cleaner requests only. A held
// report remains an advisory. Neither establishes physical protection.
fn cleaner_recovery_warning_title(state: &AppState) -> Option<&'static str> {
    if state.tab != ActiveTab::Cleaner {
        return None;
    }
    if state.pending_recovery_request() {
        Some("طلبات الحجر والتراجع الجديدة متوقفة")
    } else if state.scoped_undelete_report().is_some() {
        Some("تقرير استرجاع • أجّل التنظيف")
    } else {
        None
    }
}

fn build_sidebar(b: &mut Builder<'_>, state: &AppState, sb: Rect, p: Palette) {
    let pad = 16.0;

    // Brand header (RTL: emblem on the right, title & subtitle to its left)
    let emblem_size = 42.0;
    let emblem_rect = Rect::new(
        sb.right() - pad - emblem_size,
        22.0,
        emblem_size,
        emblem_size,
    );
    b.fill_rounded(emblem_rect, 11.0, p.card_alt);
    b.cmds.push(DrawCmd::Icon {
        kind: IconKind::BrandEmblem,
        rect: Rect::new(
            emblem_rect.x + 8.0,
            emblem_rect.y + 8.0,
            emblem_size - 16.0,
            emblem_size - 16.0,
        ),
        color: p.ink,
    });

    let title_x = sb.x + pad;
    let title_w = (emblem_rect.x - 10.0 - title_x).max(40.0);
    b.text(
        "فضّي",
        Rect::new(title_x, 20.0, title_w, 26.0),
        20.0,
        TextWeight::Bold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "المساحة والملفات",
        Rect::new(title_x, 45.0, title_w, 18.0),
        11.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );

    // The gap between the brand and navigation keeps this advisory visible
    // even when the user scrolls to a Cleaner review or quarantine control.
    // It has no hit target and changes neither navigation nor command admission.
    if let Some(title) = cleaner_recovery_warning_title(state) {
        let warning = Rect::new(sb.x + 12.0, 64.0, sb.w - 24.0, 30.0);
        b.fill_rounded(warning, 7.0, p.warning_bg);
        b.text(
            title,
            Rect::new(warning.x + 6.0, warning.y, warning.w - 12.0, 15.0),
            11.5,
            TextWeight::SemiBold,
            p.warning_fg,
            true,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
        b.text(
            "الكتابة قد تقلل فرص الاسترجاع",
            Rect::new(warning.x + 6.0, warning.y + 15.0, warning.w - 12.0, 15.0),
            11.5,
            TextWeight::Regular,
            p.warning_fg,
            true,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
    }

    // Navigation items
    let mut ny = 96.0;
    let footer_h = 132.0;
    let nav_step = ((sb.h - footer_h - ny - 16.0) / ActiveTab::ALL.len() as f32).clamp(30.0, 50.0);
    let nav_height = nav_step - 6.0;
    for tab in ActiveTab::ALL {
        let act = UiAction::SwitchTab(tab);
        let active = state.tab == tab;
        let hovered = b.is_hovered(&act);
        let item_rect = Rect::new(sb.x + 12.0, ny, sb.w - 24.0, nav_height);

        if active {
            b.fill_rounded(item_rect, 9.0, p.nav_active);
        } else if hovered {
            b.fill_rounded(item_rect, 9.0, p.nav_hover);
        }

        let icon_kind = match tab {
            ActiveTab::Home => IconKind::BrandEmblem,
            ActiveTab::Cleaner => IconKind::Cleaner,
            ActiveTab::AppMove => IconKind::AppMove,
            ActiveTab::Transfer => IconKind::Folder,
            ActiveTab::Undelete => IconKind::Undelete,
            ActiveTab::Settings => IconKind::Settings,
            ActiveTab::Overview => IconKind::Folder,
        };
        let fg = if active { p.accent } else { p.ink };
        let icon_color = if active { p.accent } else { p.muted };

        let icon_rect = Rect::new(
            item_rect.right() - 34.0,
            item_rect.y + (nav_height - 18.0) / 2.0,
            18.0,
            18.0,
        );
        b.cmds.push(DrawCmd::Icon {
            kind: icon_kind,
            rect: icon_rect,
            color: icon_color,
        });

        b.text(
            tab.label_ar(),
            Rect::new(
                item_rect.x + 12.0,
                item_rect.y,
                (icon_rect.x - 10.0 - (item_rect.x + 12.0)).max(40.0),
                item_rect.h,
            ),
            13.5,
            if active {
                TextWeight::SemiBold
            } else {
                TextWeight::Regular
            },
            fg,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );

        b.push_hit(item_rect, act);
        ny += nav_step;
    }

    // Bottom utility controls pinned near bottom of sidebar
    let footer_y = (sb.h - footer_h).max(ny + 16.0);
    b.cmds.push(DrawCmd::Line {
        x0: sb.x + pad,
        y0: footer_y,
        x1: sb.right() - pad,
        y1: footer_y,
        width: 1.0,
        color: p.hairline,
    });

    // Admin status / Elevate button
    let admin_rect = Rect::new(sb.x + 14.0, footer_y + 14.0, sb.w - 28.0, 36.0);
    if matches!(state.tab, ActiveTab::Home | ActiveTab::Overview) {
        b.fill_rounded(admin_rect, 9.0, p.card_alt);
        b.text(
            if state.tab == ActiveTab::Home {
                "اختار المهمة الأول"
            } else {
                "للقراءة فقط • بدون طلب صلاحيات"
            },
            admin_rect,
            11.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
    } else if state.is_elevated {
        b.fill_rounded(admin_rect, 9.0, p.success_bg);
        b.cmds.push(DrawCmd::Icon {
            kind: IconKind::Shield,
            rect: Rect::new(admin_rect.right() - 28.0, admin_rect.y + 10.0, 16.0, 16.0),
            color: p.success_fg,
        });
        b.text(
            "وضع المسؤول مفعّل",
            Rect::new(
                admin_rect.x + 10.0,
                admin_rect.y,
                admin_rect.w - 44.0,
                admin_rect.h,
            ),
            12.0,
            TextWeight::SemiBold,
            p.success_fg,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
    } else {
        let act = UiAction::ElevateAdmin;
        let fill = if b.is_hovered(&act) {
            p.warning_bg
        } else {
            p.card_alt
        };
        b.fill_rounded(admin_rect, 9.0, fill);
        b.stroke_rounded(
            admin_rect,
            9.0,
            1.0,
            Color {
                a: 0.45,
                ..p.warning_fg
            },
        );
        b.cmds.push(DrawCmd::Icon {
            kind: IconKind::Shield,
            rect: Rect::new(admin_rect.right() - 28.0, admin_rect.y + 10.0, 16.0, 16.0),
            color: p.warning_fg,
        });
        b.text(
            "تشغيل كمسؤول",
            Rect::new(
                admin_rect.x + 10.0,
                admin_rect.y,
                admin_rect.w - 44.0,
                admin_rect.h,
            ),
            12.0,
            TextWeight::SemiBold,
            p.warning_fg,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.push_hit(admin_rect, act);
    }

    // Theme toggle button
    let theme_rect = Rect::new(sb.x + 14.0, footer_y + 58.0, sb.w - 28.0, 36.0);
    let theme_act = UiAction::ToggleTheme;
    let theme_bg = if b.is_hovered(&theme_act) {
        p.ghost_hover
    } else {
        p.ghost_bg
    };
    b.fill_rounded(theme_rect, 9.0, theme_bg);
    b.cmds.push(DrawCmd::Icon {
        kind: if state.theme.is_dark() {
            IconKind::Sun
        } else {
            IconKind::Moon
        },
        rect: Rect::new(theme_rect.right() - 28.0, theme_rect.y + 10.0, 16.0, 16.0),
        color: p.muted,
    });
    b.text(
        if state.theme.is_dark() {
            "الوضع الفاتح"
        } else {
            "الوضع الداكن"
        },
        Rect::new(
            theme_rect.x + 10.0,
            theme_rect.y,
            theme_rect.w - 44.0,
            theme_rect.h,
        ),
        12.5,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.push_hit(theme_rect, theme_act);

    // Subtle footer signature
    b.text(
        concat!("v", env!("CARGO_PKG_VERSION")),
        Rect::new(sb.x + 14.0, footer_y + 102.0, sb.w - 28.0, 18.0),
        10.5,
        TextWeight::Regular,
        p.muted,
        false,
        TextAlign::Center,
        VAlign::Center,
        false,
    );
}

fn build_page_header(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    title: &str,
    subtitle: &str,
    left_btn: Option<(&str, bool, UiAction)>,
) -> f32 {
    let p = b.p;
    let btn_reserve = if left_btn.is_some() { 132.0 } else { 0.0 };
    b.text(
        title,
        Rect::new(x + btn_reserve, y, (w - btn_reserve).max(120.0), 30.0),
        22.0,
        TextWeight::Bold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        subtitle,
        Rect::new(
            x + btn_reserve,
            y + 32.0,
            (w - btn_reserve).max(120.0),
            20.0,
        ),
        12.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    if let Some((label, enabled, act)) = left_btn {
        b.button(
            Rect::new(x, y + 6.0, 120.0, 34.0),
            label,
            p.card,
            p.ghost_hover,
            p.ink,
            Some(p.border),
            enabled,
            act,
        );
    }
    y + 66.0
}

/// Home's neutral rail is shared on every page; only Home uses these
/// tokens for its content. Feature palettes and native window controls stay unchanged.
fn neutral_shell_palette(theme: ThemeMode) -> Palette {
    let base = Palette::for_theme(theme);
    match theme {
        ThemeMode::Light => Palette {
            canvas: Color::WHITE,
            sidebar: Color::rgb(245, 247, 247),
            card: Color::rgb(250, 251, 251),
            card_alt: Color::rgb(233, 233, 236),
            border: Color::rgb(221, 222, 226),
            hairline: Color::rgb(226, 226, 230),
            ink: Color::rgb(28, 28, 30),
            muted: Color::rgb(91, 91, 96),
            accent: Color::rgb(18, 102, 99),
            nav_active: Color::rgb(225, 240, 238),
            nav_hover: Color::rgb(230, 230, 233),
            ghost_bg: Color::rgb(233, 233, 236),
            ghost_hover: Color::rgb(242, 242, 245),
            ..base
        },
        ThemeMode::Dark => Palette {
            canvas: Color::rgb(27, 27, 29),
            sidebar: Color::rgb(35, 35, 38),
            card: Color::rgb(40, 40, 43),
            card_alt: Color::rgb(49, 49, 52),
            border: Color::rgb(63, 63, 67),
            hairline: Color::rgb(57, 57, 60),
            ink: Color::rgb(242, 242, 244),
            muted: Color::rgb(176, 176, 183),
            accent: Color::rgb(118, 174, 252),
            nav_active: Color::rgb(45, 60, 81),
            nav_hover: Color::rgb(46, 46, 50),
            ghost_bg: Color::rgb(49, 49, 52),
            ghost_hover: Color::rgb(48, 48, 52),
            ..base
        },
    }
}

#[derive(Clone, Copy)]
struct HomeRow {
    goal: HomeGoal,
    icon: IconKind,
    title: &'static str,
    detail: &'static str,
}

impl HomeRow {
    const fn new(
        goal: HomeGoal,
        icon: IconKind,
        title: &'static str,
        detail: &'static str,
    ) -> Self {
        Self {
            goal,
            icon,
            title,
            detail,
        }
    }
}

const HOME_SPACE: [HomeRow; 2] = [
    HomeRow::new(
        HomeGoal::Clean,
        IconKind::Cleaner,
        "فضّي مساحة",
        "ترشيحات للقرص اللي تختاره.",
    ),
    HomeRow::new(
        HomeGoal::InspectDrives,
        IconKind::Folder,
        "استعرض الأقراص",
        "حصر الأسماء عبر أقراص NTFS الثابتة.",
    ),
];
const HOME_FILES: [HomeRow; 3] = [
    HomeRow::new(
        HomeGoal::RecoverDeleted,
        IconKind::Undelete,
        "دوّر على ملفات اتحذفت",
        "فحص للمحذوف في ويندوز حتى لو برّه فضّي.",
    ),
    HomeRow::new(
        HomeGoal::ArchiveFiles,
        IconKind::Shield,
        "اعمل نسخة أو استعد منها",
        "أرشيف محلي لملفاتك، مش للبرامج.",
    ),
    HomeRow::new(
        HomeGoal::MoveApps,
        IconKind::AppMove,
        "انقل برنامج لقرص تاني",
        "برامج ينفع تتنقل جوّه نفس الجهاز.",
    ),
];
const HOME_MORE: [HomeRow; 8] = [
    HomeRow::new(
        HomeGoal::BrowseIndexedFiles,
        IconKind::Folder,
        "افتح شجرة الملفات",
        "شوف أحجام الملفات المفهرسة.",
    ),
    HomeRow::new(
        HomeGoal::VerifyDuplicates,
        IconKind::Check,
        "تحقّق من الملفات المتكررة",
        "قارن ملفات تختارها بنفسك.",
    ),
    HomeRow::new(
        HomeGoal::MoveFolders,
        IconKind::Folder,
        "انقل مجلد شخصي",
        "زي مجلد التنزيلات أو المستندات.",
    ),
    HomeRow::new(
        HomeGoal::InspectDiskHealth,
        IconKind::Shield,
        "راجع صحة الأقراص",
        "افتح معلومات حالة الأقراص.",
    ),
    HomeRow::new(
        HomeGoal::ProtectFiles,
        IconKind::Shield,
        "افتح أدوات الحماية",
        "خيارات خزنة الملفات وصورة القرص.",
    ),
    HomeRow::new(
        HomeGoal::CopyFromOfflineDisk,
        IconKind::Folder,
        "انسخ ملفات من قرص موصّل",
        "راجع ملفات الجهاز التاني.",
    ),
    HomeRow::new(
        HomeGoal::ProductKeys,
        IconKind::Settings,
        "افتح صفحة مفاتيح المنتجات",
        "عرض وتصدير المفاتيح المتاحة.",
    ),
    HomeRow::new(
        HomeGoal::Settings,
        IconKind::Settings,
        "افتح الإعدادات",
        "اضبط المظهر وخيارات فضّي.",
    ),
];

fn build_home_tab(b: &mut Builder<'_>, show_more: bool, x: f32, y: f32, w: f32) -> f32 {
    let p = b.p;
    b.text(
        "اختار مهمة",
        Rect::new(x + 6.0, y + 3.0, w - 12.0, 33.0),
        24.0,
        TextWeight::Bold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "افتح صفحة المهمة من غير ما تبدأها.",
        Rect::new(x + 6.0, y + 39.0, w - 12.0, 36.0),
        13.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Top,
        true,
    );
    let mut y = y + 80.0;
    for (heading, rows) in [
        ("المساحة والتنظيف", HOME_SPACE.as_slice()),
        ("استعادة ونقل الملفات", HOME_FILES.as_slice()),
    ] {
        b.text(
            heading,
            Rect::new(x + 8.0, y, w - 16.0, 22.0),
            12.5,
            TextWeight::SemiBold,
            p.accent,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        y = build_home_group(b, x, y + 26.0, w, rows) + 12.0;
    }

    let disclosure = Rect::new(x, y, w, 53.0);
    b.card(disclosure);
    let action = UiAction::ToggleHomeTasks;
    if b.is_hovered(&action) || b.is_pressed(&action) {
        b.fill_rounded(disclosure, 12.0, p.ghost_hover);
    }
    b.text(
        "مهام تانية",
        Rect::new(x + 36.0, y + 3.0, w - 50.0, 25.0),
        14.5,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "الملفات المتكررة، حالة الأقراص، والإعدادات.",
        Rect::new(x + 36.0, y + 29.0, w - 50.0, 19.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.cmds.push(DrawCmd::Icon {
        kind: if show_more {
            IconKind::ChevronDown
        } else {
            IconKind::ChevronLeft
        },
        rect: Rect::new(x + 13.0, y + 20.0, 13.0, 13.0),
        color: p.muted,
    });
    b.push_hit(disclosure, action);
    if show_more {
        build_home_group(b, x, disclosure.bottom() + 8.0, w, &HOME_MORE)
    } else {
        disclosure.bottom()
    }
}

fn build_home_group(b: &mut Builder<'_>, x: f32, y: f32, w: f32, rows: &[HomeRow]) -> f32 {
    let p = b.p;
    const ROW_H: f32 = 58.0;
    let group = Rect::new(x, y, w, ROW_H * rows.len() as f32);
    b.card(group);
    for (i, item) in rows.iter().enumerate() {
        let row = Rect::new(x + 3.0, y + i as f32 * ROW_H, w - 6.0, ROW_H);
        let action = UiAction::OpenHomeGoal(item.goal);
        if i > 0 {
            b.hairline(row.x + 34.0, row.right() - 40.0, row.y);
        }
        if b.is_pressed(&action) || b.is_hovered(&action) {
            b.fill_rounded(
                Rect::new(row.x + 2.0, row.y + 3.0, row.w - 4.0, row.h - 6.0),
                7.0,
                p.ghost_hover,
            );
        }
        b.cmds.push(DrawCmd::Icon {
            kind: item.icon,
            rect: Rect::new(row.right() - 32.0, row.y + 19.0, 19.0, 19.0),
            color: p.muted,
        });
        b.cmds.push(DrawCmd::Icon {
            kind: IconKind::ChevronLeft,
            rect: Rect::new(row.x + 12.0, row.y + 23.0, 12.0, 12.0),
            color: p.muted,
        });
        b.text(
            item.title,
            Rect::new(row.x + 32.0, row.y + 4.0, row.w - 75.0, 23.0),
            15.0,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            item.detail,
            Rect::new(row.x + 32.0, row.y + 28.0, row.w - 75.0, 30.0),
            12.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Top,
            true,
        );
        b.push_hit(row, action);
    }
    group.bottom()
}

fn build_overview_tab(b: &mut Builder<'_>, state: &AppState, x: f32, mut y: f32, w: f32) -> f32 {
    let p = b.p;
    let overview = &state.fast_overview;
    let button = if overview.busy() {
        (
            "إيقاف الفحص",
            !overview.cancelling(),
            UiAction::CancelFastOverview,
        )
    } else if overview.worker_disconnected() {
        ("خدمة الفحص غير متاحة", false, UiAction::RunFastOverview)
    } else {
        (
            "افحص الأقراص",
            !state.profile_advisory.busy(),
            UiAction::RunFastOverview,
        )
    };
    y = build_page_header(
        b,
        x,
        y,
        w,
        "نظرة على الأقراص",
        "مساران منفصلان • للقراءة فقط",
        Some(button),
    );
    // Keep the drive rows and profile controls at their existing positions.
    let counts = overview.progress_summary();
    let scope_height = if counts.is_some() { 48.0 } else { 60.0 };
    b.text(
        "فحص الأقراص المحلية الثابتة يعرض أسماء وهويات NTFS فقط. الأحجام والمساحة الفعلية وترشيحات الحذف غير متاحة.",
        Rect::new(x + 12.0, y, w - 24.0, scope_height),
        12.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        true,
    );
    y += scope_height + 12.0;

    let progress = if overview.cancelling() {
        Some((StatusTone::Info, "جارٍ الإيقاف بعد انتهاء طلب ويندوز الجاري"))
    } else if overview.busy() && counts.is_none() {
        Some((StatusTone::Info, "بنحدد حروف الأقراص المحلية الثابتة."))
    } else if overview.busy() {
        Some((
            StatusTone::Info,
            "جارٍ الفحص. النتائج تظهر بعد التحقق من نهايته.",
        ))
    } else {
        overview.end().map(|end| match end {
            OverviewEnd::Complete => (StatusTone::Info, "اكتمل التحقق من سجلات الأسماء والهويات فقط"),
            OverviewEnd::Incomplete if counts.is_some_and(|c| c.unclassified_letters != 0) => {
                (StatusTone::Warning, "نطاق الفحص غير مكتمل.")
            }
            OverviewEnd::Incomplete => (
                StatusTone::Warning,
                "بعض الأقراص لم تكتمل. لا يوجد إجمالي لكل الأقراص.",
            ),
            OverviewEnd::Cancelled => (StatusTone::Info, "توقف الفحص. تُعرض النتائج المؤكدة فقط."),
            OverviewEnd::NoVolumes => (StatusTone::Info, "لم يُعثر على أقراص محلية ثابتة بحروف"),
            OverviewEnd::DiscoveryUnavailable => {
                (StatusTone::Warning, "تعذّر تشغيل خدمة حصر الأقراص")
            }
            OverviewEnd::WorkerDisconnected => (
                StatusTone::Warning,
                "انقطع الاتصال بخدمة الفحص. تُعرض النتائج المؤكدة فقط.",
            ),
        })
    };
    if let Some((tone, message)) = progress {
        let (text, height) = if let Some(counts) = counts {
            use std::fmt::Write;

            // A compact status banner must not hide coverage limits behind
            // its trailing counters. Keep exactly the accepted count labels
            // and values, reserving a separate line for each visible count.
            let compact_counts = w < 600.0;
            let separator = if compact_counts { "\n" } else { " • " };
            let mut count_lines = 1;
            let mut text = format!("{message}\nأقراص تأكد فحصها: {}", counts.confirmed);
            for (label, count) in [
                ("قيد الفحص", counts.scanning),
                ("في الانتظار", counts.waiting),
                ("بلا نتيجة مؤكدة", counts.unconfirmed),
                ("حروف مكررة", counts.duplicate_letters),
                ("حروف لم يتحدد نوعها", counts.unclassified_letters),
            ] {
                if count != 0 {
                    let _ = write!(text, "{separator}{label}: {count}");
                    count_lines += 1;
                }
            }
            // Allow two wrapped lines for the status message itself.
            let height = if compact_counts {
                (8.0 + 18.0 * (count_lines + 2) as f32).max(60.0)
            } else {
                60.0
            };
            (text, height)
        } else {
            (message.into(), 48.0)
        };
        b.status_banner(Rect::new(x, y, w, height), &StatusBanner { tone, text });
        y += height + 12.0;
    }

    for row in overview.rows() {
        let rect = Rect::new(x, y, w, 64.0);
        b.card(rect);
        let drive_rect = Rect::new(rect.right() - 52.0, rect.y + 14.0, 39.0, 33.0);
        b.fill_rounded(drive_rect, 7.0, p.accent_soft);
        b.text(
            format!("{}:", char::from(row.letter)),
            drive_rect,
            13.0,
            TextWeight::Bold,
            p.accent,
            false,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
        let label = row.label.as_deref().unwrap_or("قرص محلي");
        b.text(
            label,
            Rect::new(x + 12.0, y + 5.0, w - 76.0, 24.0),
            13.0,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        let (text, color) = match row.status {
            VolumeStatus::Waiting => ("في الانتظار".into(), p.muted),
            VolumeStatus::Scanning => ("جارٍ التحقق من سجلات القرص".into(), p.accent),
            VolumeStatus::Interrupted => ("توقف قبل اكتمال الفحص".into(), p.muted),
            VolumeStatus::NotScanned => ("لم يُفحص".into(), p.muted),
            VolumeStatus::Done(VolumeResult::Complete {
                identity_name_rows,
                elapsed_ms,
            }) => (
                format!(
                    "{} سجل اسم وهوية • {:.2} ثانية • نهاية مؤكدة",
                    identity_name_rows,
                    elapsed_ms as f64 / 1_000.0
                ),
                p.ink,
            ),
            VolumeStatus::Done(VolumeResult::Unavailable { reason, elapsed_ms }) => (
                format!(
                    "غير متاح: {} • {:.2} ثانية",
                    reason.label_ar(),
                    elapsed_ms as f64 / 1_000.0
                ),
                p.warning_fg,
            ),
            VolumeStatus::Done(VolumeResult::AlreadyReported) => {
                ("نفس وحدة تخزين قرص اكتمل عرضه بالفعل".into(), p.muted)
            }
        };
        b.text(
            text,
            Rect::new(x + 12.0, y + 30.0, w - 76.0, 27.0),
            11.5,
            TextWeight::Regular,
            color,
            true,
            TextAlign::Right,
            VAlign::Center,
            true,
        );
        y += rect.h + 8.0;
    }
    build_profile_advisory(b, state, x, y + 10.0, w)
}

#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub(crate) enum OverviewBannerFixture {
    BusyMixed,
    CancelledMixed,
    IncompleteMixed,
    Complete,
    UnclassifiedOnly,
    NoCounts,
}

#[cfg(test)]
impl OverviewBannerFixture {
    pub(crate) fn expected(self, compact: bool) -> String {
        let (message, counts): (&str, &[&str]) = match self {
            Self::BusyMixed => (
                "جارٍ الفحص. النتائج تظهر بعد التحقق من نهايته.",
                &[
                    "أقراص تأكد فحصها: 1",
                    "قيد الفحص: 1",
                    "في الانتظار: 1",
                    "بلا نتيجة مؤكدة: 1",
                    "حروف مكررة: 1",
                    "حروف لم يتحدد نوعها: 1",
                ],
            ),
            Self::CancelledMixed => (
                "توقف الفحص. تُعرض النتائج المؤكدة فقط.",
                &[
                    "أقراص تأكد فحصها: 1",
                    "بلا نتيجة مؤكدة: 3",
                    "حروف مكررة: 1",
                    "حروف لم يتحدد نوعها: 1",
                ],
            ),
            Self::IncompleteMixed => (
                "نطاق الفحص غير مكتمل.",
                &[
                    "أقراص تأكد فحصها: 1",
                    "بلا نتيجة مؤكدة: 3",
                    "حروف مكررة: 1",
                    "حروف لم يتحدد نوعها: 1",
                ],
            ),
            Self::Complete => (
                "اكتمل التحقق من سجلات الأسماء والهويات فقط",
                &["أقراص تأكد فحصها: 1", "حروف مكررة: 1"],
            ),
            Self::UnclassifiedOnly => (
                "نطاق الفحص غير مكتمل.",
                &["أقراص تأكد فحصها: 0", "حروف لم يتحدد نوعها: 1"],
            ),
            Self::NoCounts => ("بنحدد حروف الأقراص المحلية الثابتة.", &[]),
        };
        if counts.is_empty() {
            return message.into();
        }
        format!(
            "{message}\n{}",
            counts.join(if compact { "\n" } else { " • " })
        )
    }

    pub(crate) fn height(self, compact: bool) -> f32 {
        match self {
            Self::NoCounts => 48.0,
            Self::BusyMixed if compact => 152.0,
            Self::CancelledMixed | Self::IncompleteMixed if compact => 116.0,
            Self::Complete | Self::UnclassifiedOnly if compact => 80.0,
            _ => 60.0,
        }
    }
}

/// Synthetic state receipts only. Never attach the returned in-memory job
/// to a worker, or query real drive letters.
#[cfg(test)]
pub(crate) fn overview_banner_fixture(case: OverviewBannerFixture) -> AppState {
    use crate::batch_scan::ScanEpoch;
    use crate::fast_overview::{OverviewEvent, OverviewUpdate, UnavailableReason};

    let mut state = AppState::new("synthetic".into(), false, false, false);
    state.tab = ActiveTab::Overview;
    let _fixture_job = state.fast_overview.begin().expect("inert Overview state");
    let updates = match case {
        OverviewBannerFixture::NoCounts => vec![],
        OverviewBannerFixture::UnclassifiedOnly => vec![
            OverviewUpdate::DiscoveredWithUnclassified {
                fixed_letters: vec![],
                unclassified_letters: 1,
            },
            OverviewUpdate::End(OverviewEnd::NoVolumes),
        ],
        OverviewBannerFixture::Complete => vec![
            OverviewUpdate::Discovered(vec![b'C', b'D']),
            OverviewUpdate::Started(b'C'),
            OverviewUpdate::VolumeDone(
                b'C',
                VolumeResult::Complete {
                    identity_name_rows: 1,
                    elapsed_ms: 11,
                },
            ),
            OverviewUpdate::Started(b'D'),
            OverviewUpdate::VolumeDone(b'D', VolumeResult::AlreadyReported),
            OverviewUpdate::End(OverviewEnd::Complete),
        ],
        _ => {
            let mut updates = vec![
                OverviewUpdate::DiscoveredWithUnclassified {
                    fixed_letters: vec![b'C', b'D', b'E', b'F', b'G'],
                    unclassified_letters: 1,
                },
                OverviewUpdate::Started(b'C'),
                OverviewUpdate::VolumeDone(
                    b'C',
                    VolumeResult::Complete {
                        identity_name_rows: 1,
                        elapsed_ms: 11,
                    },
                ),
                OverviewUpdate::Started(b'D'),
                OverviewUpdate::VolumeDone(b'D', VolumeResult::AlreadyReported),
                OverviewUpdate::Started(b'E'),
                OverviewUpdate::VolumeDone(
                    b'E',
                    VolumeResult::Unavailable {
                        reason: UnavailableReason::Permission,
                        elapsed_ms: 12,
                    },
                ),
                OverviewUpdate::Started(b'F'),
            ];
            if matches!(case, OverviewBannerFixture::CancelledMixed) {
                updates.push(OverviewUpdate::End(OverviewEnd::Cancelled));
            } else if matches!(case, OverviewBannerFixture::IncompleteMixed) {
                updates.push(OverviewUpdate::End(OverviewEnd::Incomplete));
            }
            updates
        }
    };
    for update in updates {
        assert!(state.fast_overview.apply(OverviewEvent {
            epoch: ScanEpoch(1),
            update,
        }));
    }
    state
}

fn path_display(path: &str) -> String {
    path.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
                format!("\\u{{{:x}}}", u32::from(c))
            } else {
                c.to_string()
            }
        })
        .collect()
}

fn build_profile_advisory(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    const SUMMARY_HEIGHT: f32 = 68.0;
    const ROW_HEIGHT: f32 = 91.0;

    let p = b.p;
    let view = &state.profile_advisory;
    let card = Rect::new(
        x,
        y,
        w,
        if view.profile().is_some() {
            170.0
        } else {
            126.0
        },
    );
    b.card(card);
    let step = if view.busy() {
        "مراجعة الحساب المختار"
    } else {
        match view.outcome() {
            Some(Ok(_)) => "نتيجة مراجعة الحساب",
            Some(Err(_)) => "مراجعة الحساب لم تكتمل",
            None if view.profile().is_some() => "ابدأ مراجعة الحساب",
            None => "اختار حساب للمراجعة",
        }
    };
    b.text(
        step,
        Rect::new(x + 12.0, y + 7.0, w - 24.0, 25.0),
        14.5,
        TextWeight::Bold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "مراجعة اختيارية لحساب واحد داخل Users. هنراجع خصائص الملفات المؤقتة وكاش فايرفوكس فقط، من غير قراءة المحتوى أو الحذف.",
        Rect::new(x + 12.0, y + 37.0, w - 24.0, 40.0),
        12.0, TextWeight::Regular, p.muted, true, TextAlign::Right, VAlign::Top, true,
    );
    if let Some(profile) = view.profile() {
        b.text(
            path_display(&profile.to_string_lossy()),
            Rect::new(x + 12.0, y + 79.0, w - 24.0, 40.0),
            11.5,
            TextWeight::Regular,
            p.ink,
            false,
            TextAlign::Left,
            VAlign::Center,
            true,
        );
    }
    let button_y = card.bottom() - 44.0;
    b.advisory_controls = Some(Rect::new(x, button_y, w, 34.0));
    b.button(
        Rect::new(card.right() - 150.0, button_y, 137.0, 34.0),
        "اختار مجلّد الحساب",
        p.ghost_bg,
        p.ghost_hover,
        p.ink,
        Some(p.border),
        !view.busy(),
        UiAction::PickAdvisoryProfile,
    );
    let (label, enabled, action) = if view.busy() {
        (
            "إيقاف المراجعة",
            !view.cancelling(),
            UiAction::CancelProfileAdvisory,
        )
    } else {
        (
            "ابدأ المراجعة",
            view.profile().is_some() && !state.fast_overview.busy(),
            UiAction::RunProfileAdvisory,
        )
    };
    b.button(
        Rect::new(card.right() - 293.0, button_y, 135.0, 34.0),
        label,
        p.accent,
        p.accent_hover,
        Color::WHITE,
        None,
        enabled,
        action,
    );
    y += card.h + 12.0;

    if view.busy() || view.outcome().is_some() {
        // Make room for the taller terminal summary when starting the job,
        // so a worker response need not move the user's later scroll position.
        b.advisory_status_bottom = Some(y + SUMMARY_HEIGHT);
    }
    if view.busy() {
        let message = if view.cancelling() {
            "جارٍ إيقاف مراجعة الحساب"
        } else {
            "جارٍ رصد خصائص الملفات في المجلّد المختار فقط"
        };
        b.status_banner(
            Rect::new(x, y, w, 46.0),
            &StatusBanner {
                tone: StatusTone::Info,
                text: message.into(),
            },
        );
        return y + 58.0;
    }
    match view.outcome() {
        Some(Err(error)) => {
            b.status_banner(
                Rect::new(x, y, w, 54.0),
                &StatusBanner {
                    tone: if matches!(error, AdvisoryError::Cancelled) {
                        StatusTone::Info
                    } else {
                        StatusTone::Warning
                    },
                    text: error.label_ar().into(),
                },
            );
            y += 66.0;
        }
        Some(Ok(report)) => {
            let headline = if report.items.is_empty() {
                "لم تُرصد ملاحظات ضمن الحدود دي".into()
            } else {
                format!("{} ملاحظة للعرض فقط", report.items.len())
            };
            b.status_banner(Rect::new(x, y, w, SUMMARY_HEIGHT), &StatusBanner {
                tone: StatusTone::Info,
                text: format!(
                    "{headline} • {} موضع غير مُقيّم • {:.2} ثانية\nالأحجام منطقية مرصودة، وليست مساحة قابلة للاسترجاع.",
                    report.omitted, report.elapsed_ms as f64 / 1_000.0,
                ),
            });
            y += 80.0;
            if !report.items.is_empty() {
                b.advisory_status_bottom = Some(y + ROW_HEIGHT);
            }
            for item in &report.items {
                let row = Rect::new(x, y, w, ROW_HEIGHT);
                b.card(row);
                let reason = match item.rule {
                    ObservationRule::UserTemp => "أسماء ملفات مؤقتة في مجلّد Temp المعروف",
                    ObservationRule::FirefoxCache => "خصائص تتوافق مع كاش فايرفوكس المحلي",
                };
                b.text(
                    reason,
                    Rect::new(x + 12.0, y + 6.0, w - 24.0, 21.0),
                    12.0,
                    TextWeight::SemiBold,
                    p.ink,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                b.text(
                    path_display(&item.relative),
                    Rect::new(x + 12.0, y + 28.0, w - 24.0, 34.0),
                    11.0,
                    TextWeight::Regular,
                    p.muted,
                    false,
                    TextAlign::Left,
                    VAlign::Center,
                    true,
                );
                // DirectWrite needs a separate LTR paragraph for the number and unit.
                let value_w = 110.0;
                let gap = 8.0;
                let label_w = (w - 24.0 - value_w - gap).min(185.0);
                let label_rect = Rect::new(row.right() - 12.0 - label_w, y + 65.0, label_w, 20.0);
                let value_rect = Rect::new(
                    label_rect.x - gap - value_w,
                    label_rect.y,
                    value_w,
                    label_rect.h,
                );
                b.text(
                    format!("{} ملف • حجم منطقي مرصود:", item.files),
                    label_rect,
                    11.0,
                    TextWeight::Regular,
                    p.ink,
                    true,
                    TextAlign::Left,
                    VAlign::Center,
                    false,
                );
                b.text(
                    format_bytes_human(item.logical_bytes),
                    value_rect,
                    11.0,
                    TextWeight::Regular,
                    p.ink,
                    false,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                y += row.h + 8.0;
            }
        }
        None => {}
    }
    y
}

fn build_cleaner_tab(b: &mut Builder<'_>, state: &AppState, x: f32, mut y: f32, w: f32) -> f32 {
    let p = b.p;
    y = build_page_header(
        b,
        x,
        y,
        w,
        "تنظيف القرص",
        "قرص واحد • راجع قبل الحجر",
        Some(("تحديث الأقراص", !state.drives_busy, UiAction::RefreshDrives)),
    );

    // 1. Drive cards strip
    if state.drives.is_empty() {
        let strip_rect = Rect::new(x, y, w, 72.0);
        b.card(strip_rect);
        if state.drives_busy {
            b.cmds.push(DrawCmd::Icon {
                kind: IconKind::Spinner(state.anim_tick),
                rect: Rect::new(strip_rect.right() - 40.0, strip_rect.y + 24.0, 22.0, 22.0),
                color: p.accent,
            });
            b.text(
                "جارٍ قراءة الأقراص المتصلة...",
                Rect::new(
                    strip_rect.x + 18.0,
                    strip_rect.y,
                    strip_rect.w - 68.0,
                    strip_rect.h,
                ),
                13.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
        } else {
            b.text(
                "لم يتم اكتشاف أقراص — اضغط تحديث الأقراص",
                Rect::new(
                    strip_rect.x + 18.0,
                    strip_rect.y,
                    strip_rect.w - 36.0,
                    strip_rect.h,
                ),
                13.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
        }
        y += 88.0;
    } else {
        // One drive per row, with static capacity labels separate from scan status.
        let row_h = 62.0;
        let list_h = state.drives.len() as f32 * row_h;
        let list_card = Rect::new(x, y, w, list_h);
        b.card(list_card);

        for (i, d) in state.drives.iter().enumerate() {
            let ry = list_card.y + i as f32 * row_h;
            if i > 0 {
                b.hairline(list_card.x + 14.0, list_card.right() - 14.0, ry);
            }
            let row_rect = Rect::new(list_card.x + 3.0, ry + 3.0, list_card.w - 6.0, row_h - 6.0);
            let active = state.cleaner_drive.eq_ignore_ascii_case(&d.letter);
            let act = UiAction::SelectCleanerDrive(d.letter.clone());
            let hovered = b.is_hovered(&act);

            if active {
                b.fill_rounded(row_rect, 9.0, p.accent_soft);
                b.stroke_rounded(row_rect, 9.0, 1.5, p.accent);
            } else if hovered {
                b.fill_rounded(row_rect, 9.0, p.card_alt);
            }

            // Rightmost: Drive letter badge (44 px)
            let letter_badge = Rect::new(row_rect.right() - 54.0, ry + 16.0, 42.0, 30.0);
            b.fill_rounded(letter_badge, 7.0, if active { p.accent } else { p.track });
            b.text(
                format!("{}:", d.letter),
                letter_badge,
                13.5,
                TextWeight::Bold,
                if active { Color::WHITE } else { p.ink },
                false,
                TextAlign::Center,
                VAlign::Center,
                false,
            );

            // Reserve a static capacity badge; the drive label contracts at narrow widths.
            let stats = Rect::new(row_rect.x + 10.0, ry + 6.0, 184.0, 50.0);
            let lbl_right = letter_badge.x - 10.0;
            let lbl_w = (lbl_right - stats.right() - 12.0).clamp(0.0, 188.0);
            let lbl_x = lbl_right - lbl_w;
            b.text(
                &d.label,
                Rect::new(lbl_x, ry + 9.0, lbl_w, 22.0),
                13.0,
                TextWeight::SemiBold,
                p.ink,
                false,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            b.text(
                format!("{} • {}", d.filesystem, d.drive_type),
                Rect::new(lbl_x, ry + 32.0, lbl_w, 18.0),
                11.0,
                TextWeight::Regular,
                p.muted,
                false,
                TextAlign::Right,
                VAlign::Center,
                false,
            );

            // The legacy free field is volume-wide. Its total can be caller-
            // quota-limited, so subtracting the two cannot prove volume used.
            // A zero total is the existing unavailable-sample sentinel.
            b.fill_rounded(stats, 9.0, p.card_alt);
            if d.total_bytes > 0 {
                b.text(
                    "الاستخدام غير مقاس",
                    Rect::new(stats.x + 9.0, stats.y + 3.0, stats.w - 18.0, 22.0),
                    11.5,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                let text_y = stats.y + 25.0;
                b.text(
                    "فارغ",
                    Rect::new(stats.right() - 59.0, text_y, 50.0, 22.0),
                    11.5,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                b.text(
                    format_bytes_human(d.free_bytes),
                    Rect::new(stats.x + 9.0, text_y, stats.w - 74.0, 22.0),
                    12.0,
                    TextWeight::SemiBold,
                    p.ink,
                    false,
                    TextAlign::Left,
                    VAlign::Center,
                    false,
                );
            } else {
                b.text(
                    "السعة غير متاحة",
                    stats,
                    12.0,
                    TextWeight::SemiBold,
                    p.muted,
                    true,
                    TextAlign::Center,
                    VAlign::Center,
                    false,
                );
            }

            b.push_hit(row_rect, act);
        }
        y += list_h + 14.0;
    }

    // 2. Hero action card. A pending Analyze can retain an older receipt in
    // state, but it must not present that receipt as current progress.
    let analyze_pending = state.pending_clean_scan_drive().is_some();
    let mut extra_notices: Vec<(StatusTone, String)> = Vec::new();
    if let Some(sum) = state.summary.as_ref().filter(|_| !analyze_pending) {
        if sum.low_disk_notice_ar.is_some() {
            extra_notices.push((
                StatusTone::Warning,
                "المساحة منخفضة. العناصر المختارة هتتنقل للحجر فقط، من غير مسح نهائي.".into(),
            ));
        }
        if let Some(ref fb) = sum.fallback_notice_ar {
            extra_notices.push((StatusTone::Info, fb.clone()));
        }
        if let Some(ref comp) = sum.completeness_notice_ar {
            extra_notices.push((StatusTone::Info, comp.clone()));
        }
    }

    const CONFIRM_CARD_H: f32 = 116.0;
    let confirm_h = if state.pending_clean.is_some() {
        CONFIRM_CARD_H + 12.0
    } else {
        0.0
    };
    let notices_h = extra_notices.len() as f32 * 38.0;
    let show_review = !analyze_pending
        && !state.analyzed_items.is_empty()
        && state.pending_clean.is_none()
        && state.cleaner_subtab == CleanerSubTab::Safe;
    // Scan 132 + Review 186 + Undo 156 + two 10-DIP gaps.
    // Keep the existing order and authority; move Undo down only when all
    // three controls cannot fit the padded action area.
    let wrap_undo = show_review && state.can_undo && w - 40.0 < 494.0;
    let action_extra_h = if wrap_undo { 48.0 } else { 0.0 };
    let hero_h = 152.0 + action_extra_h + confirm_h + notices_h;
    let hero_rect = Rect::new(x, y, w, hero_h);
    b.card(hero_rect);

    let pad = 20.0;
    let inner_x = hero_rect.x + pad;
    let inner_w = hero_rect.w - pad * 2.0;
    let mut hy = hero_rect.y + 18.0;

    if state.cleaner_busy {
        b.cmds.push(DrawCmd::Icon {
            kind: IconKind::Spinner(state.anim_tick),
            rect: Rect::new(hero_rect.right() - pad - 28.0, hy + 6.0, 26.0, 26.0),
            color: p.accent,
        });
        let (heading, detail) = if let Some(drive) = state.pending_clean_scan_drive() {
            (
                format!("في انتظار نتيجة فحص القرص {drive}:"),
                "النتائج الجديدة لسه مش جاهزة.",
            )
        } else {
            (
                format!("جارٍ فحص القرص {}:", state.cleaner_drive),
                "فحص قواعد الترشيح وفهرسة الملفات في الخلفية",
            )
        };
        b.text(
            heading,
            Rect::new(inner_x, hy, inner_w - 38.0, 34.0),
            18.0,
            TextWeight::Bold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            detail,
            Rect::new(inner_x, hy + 38.0, inner_w, 22.0),
            12.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
    } else if let Some(ref sum) = state.summary {
        // The scan mode and elapsed time do not establish coverage.
        let mode_lbl = if sum.warm_path {
            format!("{:.2} ث • تحديث الفحص", sum.elapsed_ms as f64 / 1000.0)
        } else {
            format!("{:.2} ث • فحص جديد", sum.elapsed_ms as f64 / 1000.0)
        };
        b.badge(
            Rect::new(inner_x, hy + 4.0, 146.0, 26.0),
            &mode_lbl,
            p.accent_soft,
            p.accent_ink,
            true,
        );
        let heading = Rect::new(inner_x + 156.0, hy, (inner_w - 156.0).max(120.0), 34.0);
        // The selected drive row can scroll away at any width. Name only
        // the current target in the existing heading slot, not coverage.
        let label = Rect::new(heading.right() - 90.0, heading.y, 90.0, heading.h);
        let drive = Rect::new(label.x - 44.0, heading.y, 40.0, heading.h);
        b.text(
            "قرص الفحص:",
            label,
            14.0,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            format!("{}:", state.cleaner_drive),
            drive,
            14.0,
            TextWeight::SemiBold,
            p.ink,
            false,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        let sub_text = if !analyze_pending && state.file_candidates_require_full_analysis() {
            "ترشيحات الملفات مش متاحة".into()
        } else if state.analyzed_items.is_empty() {
            "ما ظهرش مرشحات للحجر في النتائج دي.".into()
        } else {
            format!(
                "{} مرشح للحجر • الحجم المنطقي: {}",
                state.analyzed_items.len(),
                format_bytes_human(sum.safe_bytes)
            )
        };
        b.text(
            sub_text,
            Rect::new(inner_x, hy + 38.0, inner_w, 22.0),
            12.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
    } else {
        b.text(
            format!("جاهز لفحص القرص {}:", state.cleaner_drive),
            Rect::new(inner_x, hy, inner_w, 34.0),
            20.0,
            TextWeight::Bold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            format!("مدة الاحتفاظ المحددة للحجر: {} يوم", state.quarantine_days),
            Rect::new(inner_x, hy + 38.0, inner_w, 22.0),
            12.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
    }

    hy += 76.0;

    // Action buttons row (RTL from right to left)
    let mut bx = hero_rect.right() - pad;
    let scan_w = 132.0;
    bx -= scan_w;
    let scan_lbl = if state.summary.is_some() {
        "إعادة الفحص"
    } else {
        "فحص الآن"
    };
    b.button(
        Rect::new(bx, hy, scan_w, 38.0),
        scan_lbl,
        p.accent_fill,
        p.accent_fill_hover,
        Color::WHITE,
        None,
        !state.cleaner_busy && !state.drives.is_empty(),
        UiAction::RunAnalyze,
    );

    if show_review {
        let clean_lbl = format!("مراجعة المختار ({})", state.selected_safe_paths.len());
        let clean_w = if wrap_undo {
            (inner_w - scan_w - 10.0).min(186.0)
        } else {
            186.0
        };
        bx -= 10.0 + clean_w;
        b.button(
            Rect::new(bx, hy, clean_w, 38.0),
            &clean_lbl,
            p.success_btn,
            Color::rgb(12, 102, 52),
            Color::WHITE,
            None,
            !state.cleaner_busy
                && !state.pending_recovery_request()
                && state.completed_clean_scan.is_some()
                && !state.selected_safe_paths.is_empty(),
            UiAction::RequestConfirmClean,
        );
    }

    if state.can_undo {
        let undo_w = 156.0;
        let (undo_x, undo_y) = if wrap_undo {
            (hero_rect.right() - pad - undo_w, hy + action_extra_h)
        } else {
            (bx - 10.0 - undo_w, hy)
        };
        b.button(
            Rect::new(undo_x, undo_y, undo_w, 38.0),
            "استرجاع آخر تنظيف",
            p.ghost_bg,
            p.ghost_hover,
            p.ink,
            Some(p.border),
            !state.cleaner_busy && !state.pending_recovery_request(),
            UiAction::RunUndo,
        );
    }

    hy += 50.0 + action_extra_h;

    // Reserve the width above the controls for the selected scope and its caveat.
    if let Some(ref selection) = state.pending_clean {
        let conf_rect = Rect::new(inner_x, hy, inner_w, CONFIRM_CARD_H);
        let scope = Rect::new(
            conf_rect.x + 10.0,
            conf_rect.y + 4.0,
            conf_rect.w - 20.0,
            36.0,
        );
        let caveat = Rect::new(scope.x, scope.bottom() + 2.0, scope.w, 32.0);
        let actions_y = caveat.bottom() + 2.0;
        b.fill_rounded(conf_rect, 10.0, p.success_bg);
        b.stroke_rounded(conf_rect, 10.0, 1.0, p.success_fg);
        b.text(
            format!(
                "{} عنصر من {} للحجر فقط • الحجم المنطقي: {}",
                selection.paths.len(),
                selection.drive,
                format_bytes_human(selection.estimated_bytes)
            ),
            scope,
            12.5,
            TextWeight::SemiBold,
            p.success_fg,
            true,
            TextAlign::Right,
            VAlign::Center,
            true,
        );
        b.text(
            "يشمل محتويات المجلد. مش مساحة مضمونة.",
            caveat,
            12.5,
            TextWeight::SemiBold,
            p.success_fg,
            true,
            TextAlign::Right,
            VAlign::Center,
            true,
        );
        b.button(
            Rect::new(conf_rect.x + 10.0, actions_y, 96.0, 34.0),
            "تأكيد الحجر",
            p.success_btn,
            Color::rgb(12, 102, 52),
            Color::WHITE,
            None,
            !state.cleaner_busy && !state.pending_recovery_request(),
            UiAction::ConfirmClean,
        );
        b.button(
            Rect::new(conf_rect.x + 114.0, actions_y, 80.0, 34.0),
            "إلغاء",
            p.card,
            p.ghost_hover,
            p.ink,
            Some(p.border),
            true,
            UiAction::CancelConfirmClean,
        );
        hy += CONFIRM_CARD_H + 10.0;
    }

    // Surfaced UiSummary notices (low disk, fallback, completeness)
    for (tone, msg) in &extra_notices {
        let nrect = Rect::new(inner_x, hy, inner_w, 30.0);
        let (nbg, nfg) = p.tone_colors(*tone);
        b.fill_rounded(nrect, 7.0, nbg);
        b.text(
            msg,
            Rect::new(nrect.x + 10.0, nrect.y, nrect.w - 20.0, nrect.h),
            11.5,
            TextWeight::Regular,
            nfg,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        hy += 36.0;
    }

    y += hero_h + 14.0;

    // Action result banner (honest success/info/error colors)
    if let Some(ref status) = state.cleaner_status {
        b.status_banner(Rect::new(x, y, w, 42.0), status);
        y += 54.0;
    }

    if let Some(observation) = state.pending_inventory_observation() {
        y = build_inventory_returned_progress_card(b, x, y, w, *observation);
    }

    // 3. Explicit duplicate verification is available without running a disk scan.
    {
        let smart_count = state
            .inventory
            .as_ref()
            .filter(|i| !analyze_pending && i.file_candidates_recorded())
            .map(|i| i.visible_smart_findings().count());
        let safe_count = if !analyze_pending && state.summary.is_some() {
            state.analyzed_items.len()
        } else {
            0
        };
        let largest_count = safe_count.max(smart_count.unwrap_or(0));
        // Conservative fixed-label boxes: native 100% count fit was checked
        // exhaustively through 9 (four columns) and 9999 (two columns).
        // Keep the full count in a wider one-column fallback above that range.
        let columns = if w >= 532.0 && largest_count <= 9 {
            4
        } else if largest_count <= 9999 {
            2
        } else {
            1
        };
        let rows = CleanerSubTab::ALL.len().div_ceil(columns);
        let subbar = Rect::new(x, y, w, 46.0 * rows as f32);
        b.card(subbar);
        let gap = 8.0;
        let cols = columns as f32;
        let btn_w = (w - 20.0 - gap * (cols - 1.0)) / cols;
        for (idx, sub) in CleanerSubTab::ALL.iter().enumerate() {
            // RTL row-major: right then left, followed by the next row.
            let col = (idx % columns) as f32;
            let row = (idx / columns) as f32;
            let bx = subbar.right() - 10.0 - (col + 1.0) * btn_w - col * gap;
            let brect = Rect::new(bx, subbar.y + 6.0 + row * 46.0, btn_w, 34.0);
            let active = state.cleaner_subtab == *sub;
            let lbl = match sub {
                CleanerSubTab::Safe if !analyze_pending && state.summary.is_some() => {
                    format!("{} ({})", sub.label_ar(), state.analyzed_items.len())
                }
                CleanerSubTab::Smart => smart_count.map_or_else(
                    || sub.label_ar().to_owned(),
                    |count| format!("{} ({count})", sub.label_ar()),
                ),
                CleanerSubTab::Safe | CleanerSubTab::Duplicates | CleanerSubTab::Tree => {
                    sub.label_ar().to_string()
                }
            };
            b.button(
                brect,
                &lbl,
                if active { p.accent_fill } else { p.ghost_bg },
                if active {
                    p.accent_fill_hover
                } else {
                    p.ghost_hover
                },
                if active { Color::WHITE } else { p.ink },
                if active { None } else { Some(p.border) },
                true,
                UiAction::SetCleanerSubTab(*sub),
            );
        }
        y += subbar.h + 12.0;
    }

    if state.cleaner_subtab == CleanerSubTab::Duplicates {
        return build_cleaner_duplicates_panel(b, state, x, y, w);
    }

    // Keep the independent Duplicate Review available, while old analysis
    // rows and indexed totals are not shown as a new scan's result.
    if analyze_pending {
        return y;
    }

    if state.summary.is_some() && state.cleaner_subtab == CleanerSubTab::Smart {
        y = build_cleaner_smart_panel(b, state, x, y, w);
        return y;
    }

    if state.summary.is_some() && state.cleaner_subtab == CleanerSubTab::Tree {
        y = build_cleaner_tree_panel(b, state, x, y, w);
        return y;
    }

    // 3a. Safe items list card
    if state.summary.is_some() {
        let header_h = 84.0;
        let rows: Vec<_> = state.safe_page_rows().collect();
        let preview = state.pending_clean.is_some();
        let body_h = if rows.is_empty() {
            106.0
        } else {
            rows.iter()
                .map(|(idx, _)| {
                    if preview || state.expanded_item_idx == Some(*idx) {
                        82.0
                    } else {
                        54.0
                    }
                })
                .sum()
        };
        let list_rect = Rect::new(x, y, w, header_h + body_h);
        b.card(list_rect);

        // Card header
        let total_safe = state.pending_clean.as_ref().map_or_else(
            || state.summary.as_ref().map_or(0, |s| s.safe_bytes),
            |s| s.estimated_bytes,
        );
        let title = if let Some(ref selection) = state.pending_clean {
            format!("المختار للحجر ({})", selection.paths.len())
        } else {
            format!("مرشحات القواعد ({})", state.analyzed_items.len())
        };
        b.text(
            title,
            Rect::new(list_rect.x + 140.0, list_rect.y, list_rect.w - 158.0, 42.0),
            13.5,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            "حجم منطقي",
            Rect::new(list_rect.x + 18.0, list_rect.y, 110.0, 18.0),
            10.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
        b.text(
            format_bytes_human(total_safe),
            Rect::new(list_rect.x + 18.0, list_rect.y + 18.0, 110.0, 24.0),
            13.0,
            TextWeight::Bold,
            p.accent,
            false,
            TextAlign::Left,
            VAlign::Center,
            false,
        );
        let pages = state.safe_page_count();
        let page = state.safe_page.min(pages - 1);
        if pages > 1 {
            let nav_y = list_rect.y + 42.0;
            b.button(
                Rect::new(list_rect.x + 18.0, nav_y, 72.0, 30.0),
                "السابق",
                p.ghost_bg,
                p.ghost_hover,
                p.ink,
                Some(p.border),
                page > 0,
                UiAction::SafePagePrevious,
            );
            b.button(
                Rect::new(list_rect.x + 102.0, nav_y, 72.0, 30.0),
                "التالي",
                p.ghost_bg,
                p.ghost_hover,
                p.ink,
                Some(p.border),
                page + 1 < pages,
                UiAction::SafePageNext,
            );
            b.text(
                format!("الصفحة {} من {}", page + 1, pages),
                Rect::new(list_rect.x + 192.0, nav_y, 170.0, 30.0),
                12.0,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Left,
                VAlign::Center,
                false,
            );
        }
        b.hairline(list_rect.x, list_rect.right(), list_rect.y + header_h);

        let mut ry = list_rect.y + header_h;
        if rows.is_empty() {
            b.text(
                "لا توجد عناصر معروضة للحجر",
                Rect::new(list_rect.x + 20.0, ry, list_rect.w - 40.0, body_h),
                13.5,
                TextWeight::SemiBold,
                p.muted,
                true,
                TextAlign::Center,
                VAlign::Center,
                false,
            );
        } else {
            for (row, (idx, item)) in rows.into_iter().enumerate() {
                if row > 0 {
                    b.hairline(list_rect.x + 16.0, list_rect.right() - 16.0, ry);
                }
                let expanded = preview || state.expanded_item_idx == Some(idx);
                let row_h = if expanded { 82.0 } else { 54.0 };
                let row_rect = Rect::new(list_rect.x + 2.0, ry, list_rect.w - 4.0, row_h);
                let act = UiAction::ToggleExpandItem(idx);
                if b.is_hovered(&act) {
                    b.fill_rounded(
                        Rect::new(
                            row_rect.x + 4.0,
                            row_rect.y + 2.0,
                            row_rect.w - 8.0,
                            row_rect.h - 4.0,
                        ),
                        8.0,
                        p.card_alt,
                    );
                }

                // Expand chevron on far right
                b.cmds.push(DrawCmd::Icon {
                    kind: if expanded {
                        IconKind::ChevronDown
                    } else {
                        IconKind::ChevronLeft
                    },
                    rect: Rect::new(row_rect.right() - 32.0, ry + 19.0, 14.0, 14.0),
                    color: p.muted,
                });

                // Size pill on far left
                b.text(
                    format_bytes_human(item.size_bytes),
                    Rect::new(row_rect.x + 18.0, ry + 8.0, 92.0, 24.0),
                    13.0,
                    TextWeight::SemiBold,
                    p.ink,
                    false,
                    TextAlign::Left,
                    VAlign::Center,
                    false,
                );
                b.text(
                    format!("{} ملف", item.file_count),
                    Rect::new(row_rect.x + 18.0, ry + 30.0, 92.0, 18.0),
                    11.0,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Left,
                    VAlign::Center,
                    false,
                );

                // Display title (owner_app or folder name) + Arabic reason
                let folder_name = item
                    .path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Cache");
                let primary = match item.owner_app.as_deref() {
                    Some(owner) if !owner.is_empty() => format!("{owner} — {folder_name}"),
                    _ => folder_name.to_string(),
                };
                let text_x = row_rect.x + 118.0;
                let text_w = (row_rect.right() - 83.0 - text_x).max(100.0);
                b.text(
                    primary,
                    Rect::new(text_x, ry + 7.0, text_w, 22.0),
                    13.5,
                    TextWeight::SemiBold,
                    p.ink,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                b.text(
                    &item.reason_ar,
                    Rect::new(text_x, ry + 29.0, text_w, 18.0),
                    11.5,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );

                if expanded {
                    let path_box = Rect::new(row_rect.x + 18.0, ry + 52.0, row_rect.w - 36.0, 22.0);
                    b.fill_rounded(path_box, 6.0, p.ghost_bg);
                    b.text(
                        item.path.to_string_lossy().as_ref(),
                        Rect::new(path_box.x + 8.0, path_box.y, path_box.w - 16.0, path_box.h),
                        11.0,
                        TextWeight::Regular,
                        p.muted,
                        false,
                        TextAlign::Left,
                        VAlign::Center,
                        false,
                    );
                }

                if !preview {
                    b.push_hit(row_rect, act);
                    let selected = state.selected_safe_paths.contains(&item.path);
                    b.button(
                        Rect::new(row_rect.right() - 70.0, ry + 10.0, 28.0, 28.0),
                        if selected { "✓" } else { "□" },
                        if selected { p.accent_soft } else { p.ghost_bg },
                        p.ghost_hover,
                        p.ink,
                        Some(p.border),
                        !state.cleaner_busy && state.completed_clean_scan.is_some(),
                        UiAction::ToggleSafeItem(idx),
                    );
                }
                ry += row_h;
            }
        }
        y += list_rect.h + 12.0;
    }

    y
}

// This read-only card is independent of analyzed results and creates no hits.
fn build_inventory_returned_progress_card(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    observation: InventoryObservation,
) -> f32 {
    let p = b.p;
    let mut rows: Vec<String> = match observation {
        InventoryObservation::Returned { coverage } => vec![
            match coverage {
                InventoryCoverage::Unknown => {
                    "مرحلة جمع البيانات الأولية رجعت؛ التغطية لسه غير مؤكدة".into()
                }
                #[cfg(test)]
                InventoryCoverage::Partial => {
                    "مرحلة جمع البيانات الأولية رجعت؛ التغطية جزئية.".into()
                }
            },
            "العدد والحجم المنطقي لسه مش متاحين.".into(),
        ],
        #[cfg(test)]
        InventoryObservation::Counted {
            observed_files,
            observed_logical_bytes,
            ..
        } => vec![
            format!("ملفات مرصودة في الفهرس: {observed_files}"),
            format!("حجم منطقي مرصود: {observed_logical_bytes} بايت"),
        ],
    };
    rows.push(match observation.coverage() {
        InventoryCoverage::Unknown => "تغطية الحصر غير معروفة.".into(),
        #[cfg(test)]
        InventoryCoverage::Partial => "تغطية الحصر جزئية.".into(),
    });
    rows.push("مش ترشيحات تنظيف، والمساحة القابلة للتحرير مش مقاسة.".into());
    let row_h = if w < 400.0 { 38.0 } else { 28.0 };
    let card = Rect::new(x, y, w, 42.0 + row_h * rows.len() as f32 + 8.0);
    b.card(card);
    b.text(
        "الحصر الأولي • للعرض فقط",
        Rect::new(x + 14.0, y + 8.0, w - 28.0, 28.0),
        14.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        true,
    );
    for (index, line) in rows.into_iter().enumerate() {
        b.text(
            line,
            Rect::new(x + 14.0, y + 42.0 + row_h * index as f32, w - 28.0, row_h),
            12.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            true,
        );
    }
    card.bottom() + 12.0
}

// Only the explicit, current Duplicate Review can show/apply local intentions.
// This guard cannot issue a worker command or touch Safe/Smart selections.
fn duplicate_retention_scope(state: &AppState) -> bool {
    state.tab == ActiveTab::Cleaner
        && state.cleaner_subtab == CleanerSubTab::Duplicates
        && !state.cleaner_busy
        && state.pending_clean.is_none()
        && !state.duplicate_review.pending()
}

fn retention_action(
    intent: crate::duplicate_review::retention_anchor::RetentionIntent,
) -> UiAction {
    UiAction::SetDuplicateRetentionIntent {
        report_id: intent.report_id,
        group_index: intent.group_index,
        revision: intent.revision,
        input_number: intent.input_number,
        keep: intent.keep,
    }
}

/// Native dispatch uses this pure local route (no Sender/backend/writer).
/// Return the newly scoped key only after an admissible local intent change.
pub(crate) fn apply_duplicate_retention_local(
    state: &mut AppState,
    action: &UiAction,
) -> Option<UiAction> {
    use crate::duplicate_review::retention_anchor::RetentionIntent;
    let UiAction::SetDuplicateRetentionIntent {
        report_id,
        group_index,
        revision,
        input_number,
        keep,
    } = action
    else {
        return None;
    };
    if !duplicate_retention_scope(state) {
        return None;
    }
    let intent = RetentionIntent {
        report_id: *report_id,
        group_index: *group_index,
        revision: *revision,
        input_number: *input_number,
        keep: *keep,
    };
    if !state.duplicate_review.apply_retention_intent(intent) {
        return None;
    }
    state
        .duplicate_review
        .retention_offer(*input_number)
        .map(|offer| retention_action(offer.intent))
}

fn build_cleaner_duplicates_panel(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    let p = b.p;
    let review = &state.duplicate_review;
    let card = Rect::new(x, y, w, 134.0);
    // Keep the anchor even when a running comparison disables both buttons.
    b.duplicate_entry = Some(card);
    b.card(card);
    b.text(
        "التحقق من تطابق البيانات الأساسية",
        Rect::new(x + 12.0, y + 7.0, w - 24.0, 26.0),
        14.5,
        TextWeight::Bold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "اختار من ٢ لـ١٦ ملف محلي. بنقارن البيانات الأساسية فقط، من غير بيانات NTFS الإضافية أو خصائص الملف. مفيش حذف أو حجر.",
        Rect::new(x + 12.0, y + 37.0, w - 24.0, 37.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Top,
        true,
    );
    b.button(
        Rect::new(card.right() - 145.0, y + 84.0, 131.0, 34.0),
        "اختار الملفات",
        p.ghost_bg,
        p.ghost_hover,
        p.ink,
        Some(p.border),
        !review.pending(),
        UiAction::PickDuplicateFiles,
    );
    b.button(
        Rect::new(card.right() - 285.0, y + 84.0, 131.0, 34.0),
        "تحقّق",
        p.accent,
        p.accent_hover,
        Color::WHITE,
        None,
        review.can_verify() && !state.cleaner_busy,
        UiAction::VerifyDuplicateFiles,
    );
    y += card.h + 12.0;
    if review.pending() {
        let banner = StatusBanner {
            tone: StatusTone::Info,
            text: "جارٍ التحقق من البيانات الأساسية للملفات المختارة فقط".into(),
        };
        b.status_banner(Rect::new(x, y, w, 42.0), &banner);
        y += 54.0;
    } else if let Some(result) = review.outcome() {
        match result {
            Err(text) => {
                let banner = StatusBanner {
                    tone: StatusTone::Error,
                    text: text.clone(),
                };
                b.status_banner(Rect::new(x, y, w, 52.0), &banner);
                y += 64.0;
            }
            Ok(result) => {
                let lead = if !result.groups.is_empty() {
                    format!(
                        "{} مجموعة تطابقت بياناتها الأساسية وقت التحقق • للعرض فقط",
                        result.groups.len()
                    )
                } else if result
                    .accepted_inputs
                    .saturating_sub(result.below_minimum + result.above_maximum)
                    < 2
                {
                    "لم يتبق ملفان مؤهلان للمقارنة".into()
                } else {
                    "مفيش تطابق مؤكد في البيانات الأساسية للملفات اللي أمكن فحصها.".into()
                };
                let coverage = format!(
                    "مرفوض: {} • أقل من 1 MiB: {} • فوق الحد: {} • تعذّر فحصه: {}{}",
                    result.rejected.len(),
                    result.below_minimum,
                    result.above_maximum,
                    result.unverified,
                    if result.limit_reached {
                        " • الفحص غير مكتمل (وصل للحد)"
                    } else {
                        ""
                    },
                );
                let banner = StatusBanner {
                    tone: StatusTone::Info,
                    text: format!("{lead}\n{coverage}"),
                };
                b.status_banner(Rect::new(x, y, w, 62.0), &banner);
                y += 74.0;
                b.text(
                    "المساحة اللي ممكن تتحرّر مش محسوبة.",
                    Rect::new(x + 12.0, y, w - 24.0, 26.0),
                    12.0,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    true,
                );
                y += 28.0;
                b.text(
                    "الأسماء المختلفة لنفس الملف مش نسخ منفصلة.",
                    Rect::new(x + 12.0, y, w - 24.0, 26.0),
                    12.0,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    true,
                );
                y += 28.0;
                for group in &result.groups {
                    let numbers = group
                        .input_numbers
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("، ");
                    b.text(
                        format!(
                            "الملفات رقم {numbers} • حجم البيانات الأساسية لكل ملف: {}",
                            format_bytes_human(group.logical_bytes_per_file)
                        ),
                        Rect::new(x + 12.0, y, w - 24.0, 32.0),
                        12.0,
                        TextWeight::Regular,
                        p.ink,
                        true,
                        TextAlign::Right,
                        VAlign::Center,
                        true,
                    );
                    y += 34.0;
                }
                for rejected in &result.rejected {
                    b.text(
                        format!(
                            "لم يُفحص الملف رقم {} (غير مؤهل أو غير متاح)",
                            rejected.input_number
                        ),
                        Rect::new(x + 12.0, y, w - 24.0, 27.0),
                        11.5,
                        TextWeight::Regular,
                        p.warning_fg,
                        true,
                        TextAlign::Right,
                        VAlign::Center,
                        true,
                    );
                    y += 28.0;
                }
            }
        }
    }
    // Intent controls are tied to the historical current report only. A
    // rejected/unverified input, malformed result, or unrepresentable group
    // remains a normal read-only input row without a local intent control.
    use crate::duplicate_review::retention_anchor::{OTHER_AR, SCOPE_AR, UNMARKED_AR};
    let show_intents = duplicate_retention_scope(state)
        && review
            .paths()
            .iter()
            .enumerate()
            .any(|(i, _)| review.retention_offer(i + 1).is_some());
    if show_intents {
        let any_marked = review.paths().iter().enumerate().any(|(i, _)| {
            review
                .retention_offer(i + 1)
                .is_some_and(|offer| offer.anchor.is_some())
        });
        let scope_h = if w < 460.0 { 80.0 } else { 60.0 };
        b.text(
            SCOPE_AR,
            Rect::new(x + 12.0, y, w - 24.0, scope_h),
            12.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Top,
            true,
        );
        y += scope_h + 4.0;
        b.text(
            if any_marked { OTHER_AR } else { UNMARKED_AR },
            Rect::new(x + 12.0, y, w - 24.0, 40.0),
            12.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Top,
            true,
        );
        y += 44.0;
    } else if duplicate_retention_scope(state)
        && matches!(review.outcome(), Some(Ok(report)) if !report.groups.is_empty())
    {
        b.text(
            "نية الاحتفاظ غير متاحة للتقرير ده. نتائج التحقق للعرض فقط؛ ممكن تحتاج تحقق جديد.",
            Rect::new(x + 12.0, y, w - 24.0, 40.0),
            12.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Top,
            true,
        );
        y += 44.0;
    }
    for (index, path) in review.paths().iter().enumerate() {
        let input_number = index + 1;
        let offer = if show_intents {
            review.retention_offer(input_number)
        } else {
            None
        };
        // Preserve path width, and reserve extra wrapping space in an offered row.
        // The existing path is never rewritten; live glyph/long-path fit needs a separate gate.
        let path_h = if offer.is_some() {
            let units = path
                .to_str()
                .map_or(0, |value| value.encode_utf16().count());
            let per_line = (((w - 70.0) / 14.0).floor() as usize).max(1);
            20.0 * units.div_ceil(per_line).clamp(2, 8) as f32
        } else {
            40.0
        };
        let row_h = if offer.is_some() { path_h + 50.0 } else { 46.0 };
        let row = Rect::new(x, y, w, row_h);
        b.card(row);
        b.text(
            format!("{input_number}."),
            Rect::new(row.right() - 45.0, y + 3.0, 32.0, 34.0),
            12.5,
            TextWeight::Bold,
            p.ink,
            false,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            path.to_string_lossy().as_ref(),
            Rect::new(x + 12.0, y + 3.0, w - 66.0, path_h),
            11.5,
            TextWeight::Regular,
            p.ink,
            false,
            TextAlign::Left,
            VAlign::Center,
            true,
        );
        if let Some(offer) = offer {
            let marked = offer.anchor == Some(input_number);
            let button_y = y + path_h + 8.0;
            let text = if marked {
                format!("نية احتفاظك • مجموعة {}", offer.intent.group_index + 1)
            } else if offer.anchor.is_some() {
                format!("للمراجعة فقط • مجموعة {}", offer.intent.group_index + 1)
            } else {
                format!("اختيار اختياري • مجموعة {}", offer.intent.group_index + 1)
            };
            b.text(
                text,
                Rect::new(x + 12.0, button_y, w - 180.0, 34.0),
                11.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Center,
                true,
            );
            let label = if marked {
                format!("إلغاء نية رقم {input_number}")
            } else {
                format!("أنوي الاحتفاظ برقم {input_number}")
            };
            // The button is operable only when its entire identifying row
            // is visible. Keep the keyboard target even offscreen so Tab
            // can reveal the whole row before a distinct activation.
            let key = retention_action(offer.intent);
            let button = Rect::new(row.right() - 160.0, button_y, 148.0, 34.0);
            let row_visible = b
                .clip_rect
                .is_none_or(|clip| row.intersect(clip) == Some(row));
            b.button(
                button,
                &label,
                if marked { p.accent_soft } else { p.ghost_bg },
                p.ghost_hover,
                p.ink,
                Some(p.border),
                row_visible,
                key.clone(),
            );
            if !row_visible {
                b.keyboard_targets.push(HitRegion {
                    rect: button,
                    action: key.clone(),
                });
            }
            b.retention_focus_rows.push((key, row));
        }
        y += row_h + 4.0;
    }
    y
}

fn build_cleaner_smart_panel(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    use crate::smart_review_display::{ReviewDisplay, ReviewOriginCaption, SMART_REVIEW_ORDER_AR};
    let p = b.p;
    // A carried origin is historical evidence from the accepted current
    // analysis only, not live proof of a volume or file's identity.
    let evidence_current = !state.cleaner_busy
        && state.completed_clean_scan == Some(state.clean_scan_id)
        && state.summary.is_some()
        && state
            .inventory
            .as_ref()
            .is_some_and(|i| i.drive_letter.eq_ignore_ascii_case(&state.cleaner_drive))
        && state
            .drives
            .iter()
            .any(|d| d.letter.eq_ignore_ascii_case(&state.cleaner_drive));
    let unknown_files = state.file_candidates_require_full_analysis();
    let findings: Vec<_> = state.smart_display_rows().collect();
    let dup_wasted: u64 = state
        .inventory
        .as_ref()
        .map(|i| i.duplicate_groups.iter().map(|g| g.wasted_bytes).sum())
        .unwrap_or(0);
    let coverage_notice = match state
        .inventory
        .as_ref()
        .and_then(|inventory| inventory.duplicate_coverage.as_ref())
    {
        Some(coverage) => {
            let cap = fadda_core::DUPLICATE_MAX_FILE_BYTES / (1024 * 1024);
            let mut notice = format!(
                "فحص التكرار للملفات المرشحة فقط (حتى {cap} MiB للملف) • الحجم المنطقي: {}",
                format_bytes_human(dup_wasted)
            );
            if coverage.large_candidates_skipped > 0 {
                notice.push_str(&format!(
                    " • فوق الحد: {}",
                    coverage.large_candidates_skipped
                ));
            }
            if coverage.limit_reached {
                notice.push_str(" • لم تُفحص كل المجموعات بسبب حدود الفحص");
            }
            if coverage.unverified_candidates > 0 {
                notice.push_str(&format!(
                    " • تعذّر التحقق: {}",
                    coverage.unverified_candidates
                ));
            }
            notice
        }
        None => "فحص التكرار منفصل ولا يُشغَّل مع التحليل الأولي".into(),
    };
    use crate::state::SmartSelectionProjection;
    let selection = state.smart_selection_projection();
    let (sel_cnt, sel_bytes, invalid_selection) = match &selection {
        SmartSelectionProjection::Current {
            rows,
            logical_bytes,
        } => (rows.len(), *logical_bytes, false),
        SmartSelectionProjection::Empty => (0, 0, false),
        SmartSelectionProjection::Invalid => (0, 0, true),
    };
    let selectable_count = findings
        .iter()
        .filter(|f| f.offers_manual_quarantine())
        .count();
    let all_selected = findings
        .iter()
        .filter(|f| f.offers_manual_quarantine())
        .all(|f| state.selected_smart_ids.contains(&f.id));

    // Summary & quarantine action bar; no disabled-looking actions on an observation-only result.
    let compact = w < 500.0;
    // Wide controls retain their original hit rectangles. A separate line
    // keeps the exact selected count and logical total out of the narrow button.
    let wide_selection_detail = !compact && selectable_count > 0;
    let files_notice_h = if unknown_files {
        if compact {
            40.0
        } else {
            24.0
        }
    } else {
        0.0
    };
    let action_y = if compact { 56.0 } else { 14.0 };
    // Keep the original dynamic selected count and logical total visible.
    // The compact action can use the otherwise empty width of the stacked band.
    let quarantine_w = if compact {
        (w - 112.0).min(240.0)
    } else {
        174.0
    };
    let select_all_x = if compact {
        14.0 + quarantine_w + 8.0
    } else {
        196.0
    };
    let coverage_y = if compact && selectable_count > 0 {
        94.0
    } else if wide_selection_detail {
        82.0
    } else {
        56.0
    };
    let coverage_h = if compact { 64.0 } else { 20.0 };
    let files_notice_y = if compact {
        coverage_y + coverage_h + 4.0
    } else if wide_selection_detail {
        104.0
    } else {
        78.0
    };
    let bar_h = if compact {
        if unknown_files {
            files_notice_y + files_notice_h + 8.0
        } else {
            coverage_y + coverage_h + 8.0
        }
    } else {
        82.0 + files_notice_h + if wide_selection_detail { 26.0 } else { 0.0 }
    };
    let bar = Rect::new(x, y, w, bar_h);
    b.card(bar);
    let observation_count = findings.len() - selectable_count;
    let (heading, guidance) = if state.inventory.is_none() {
        (
            "نتائج المراجعة مش متاحة".to_owned(),
            "حلّل القرص لعرض نتائج المراجعة.",
        )
    } else if findings.is_empty() && unknown_files {
        (
            "مفيش نتائج مجلدات معروضة".to_owned(),
            "ترشيحات الملفات غير متاحة.",
        )
    } else if findings.is_empty() {
        (
            "مفيش ملاحظات في الفحص الحالي".to_owned(),
            "مفيش عناصر متاحة للحجر في الفحص ده.",
        )
    } else if selectable_count == 0 {
        (
            format!("{observation_count} ملاحظة للعرض فقط"),
            "مفيش عناصر متاحة للحجر في الفحص ده.",
        )
    } else {
        (
            if observation_count == 0 {
                format!("{selectable_count} عنصر متاح للحجر")
            } else {
                format!("{selectable_count} متاح للحجر • {observation_count} للعرض فقط")
            },
            if invalid_selection {
                "أعد تحديد العناصر."
            } else if state.smart_display_has_more() {
                "الكل يخص المعروض فقط."
            } else {
                "اختار العناصر اللي عايز تنقلها للحجر."
            },
        )
    };
    let text_offset = if selectable_count > 0 && !compact {
        280.0
    } else {
        14.0
    };
    let text_width = if compact {
        bar.w - 28.0
    } else {
        (bar.w - text_offset - 16.0).max(120.0)
    };
    b.text(
        heading,
        Rect::new(bar.x + text_offset, bar.y + 8.0, text_width, 22.0),
        12.5,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        guidance,
        Rect::new(bar.x + text_offset, bar.y + 32.0, text_width, 20.0),
        11.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    if selectable_count > 0 {
        b.button(
            Rect::new(bar.x + 14.0, bar.y + action_y, quarantine_w, 34.0),
            &if invalid_selection {
                "أعد الاختيار".into()
            } else if sel_cnt == 0 {
                "حدد عناصر للحجر".into()
            } else if compact {
                format!(
                    "حجر المختار ({sel_cnt} • {})",
                    format_bytes_human(sel_bytes)
                )
            } else {
                "حجر المختار".into()
            },
            p.success_btn,
            Color::rgb(12, 102, 52),
            Color::WHITE,
            None,
            state.can_submit_smart_selection(&selection),
            UiAction::QuarantineSelectedSmart,
        );
        b.button(
            Rect::new(bar.x + select_all_x, bar.y + action_y, 76.0, 34.0),
            if all_selected {
                "إلغاء"
            } else {
                "الكل"
            },
            p.ghost_bg,
            p.ghost_hover,
            p.ink,
            Some(p.border),
            !state.cleaner_busy,
            UiAction::ToggleSmartSelectAll,
        );
    }
    if wide_selection_detail {
        b.text(
            if invalid_selection {
                "الاختيار اتغيّر؛ أعد تحديد العناصر.".into()
            } else {
                format!(
                    "المختار: {sel_cnt} • الحجم المنطقي: {}",
                    format_bytes_human(sel_bytes)
                )
            },
            Rect::new(bar.x + 14.0, bar.y + 56.0, bar.w - 28.0, 22.0),
            11.5,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
    }
    b.text(
        coverage_notice,
        Rect::new(bar.x + 14.0, bar.y + coverage_y, bar.w - 28.0, coverage_h),
        11.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        compact,
    );
    if unknown_files {
        b.text(
            "ترشيحات الملفات تحتاج فحص كامل؛ نتائج المجلدات فقط معروضة.",
            Rect::new(
                bar.x + 14.0,
                bar.y + files_notice_y,
                bar.w - 28.0,
                files_notice_h,
            ),
            11.0,
            TextWeight::SemiBold,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            true,
        );
    }
    y += bar.h + 12.0;

    let count = findings.len();
    if count == 0 {
        return y;
    }
    // The source is still size-descending with its existing cap, never a
    // priority for deletion. The compact row only reflows its existing text.
    let basis_h = if w < 540.0 { 48.0 } else { 36.0 };
    b.text(
        SMART_REVIEW_ORDER_AR,
        Rect::new(x + 12.0, y, w - 24.0, basis_h),
        11.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Top,
        true,
    );
    y += basis_h + 4.0;
    let row_h = if compact { 124.0 } else { 62.0 };
    let card = Rect::new(x, y, w, count as f32 * row_h);
    b.card(card);

    let mut ry = card.y;
    for (idx, f) in findings.iter().take(count).enumerate() {
        if idx > 0 {
            b.hairline(card.x + 14.0, card.right() - 14.0, ry);
        }
        let row_rect = Rect::new(card.x + 2.0, ry, card.w - 4.0, row_h);
        #[cfg(any(windows, test))]
        if evidence_current
            && state.pending_clean.is_none()
            && state.tab == ActiveTab::Cleaner
            && state.cleaner_subtab == CleanerSubTab::Smart
        {
            b.smart_evidence_rows.push(SmartEvidenceRow {
                key: SmartEvidenceKey {
                    drive: state.cleaner_drive.clone(),
                    scan_id: state.clean_scan_id,
                    ordinal: idx,
                    id: f.id.clone(),
                },
                rect: row_rect,
            });
        }
        let can_quarantine = f.offers_manual_quarantine();
        let checked = can_quarantine && state.selected_smart_ids.contains(&f.id);
        let act = UiAction::ToggleSmartFinding(f.id.clone());
        if checked {
            b.fill_rounded(
                Rect::new(row_rect.x + 4.0, ry + 2.0, row_rect.w - 8.0, row_h - 4.0),
                8.0,
                p.accent_soft,
            );
        } else if can_quarantine && !state.cleaner_busy && b.is_hovered(&act) {
            b.fill_rounded(
                Rect::new(row_rect.x + 4.0, ry + 2.0, row_rect.w - 8.0, row_h - 4.0),
                8.0,
                p.card_alt,
            );
        }

        // Checkbox on right
        let cb = Rect::new(row_rect.right() - 34.0, ry + 21.0, 20.0, 20.0);
        if can_quarantine {
            b.fill_rounded(cb, 5.0, if checked { p.accent } else { p.card });
            b.stroke_rounded(cb, 5.0, 1.5, if checked { p.accent } else { p.border });
        }
        if checked {
            b.cmds.push(DrawCmd::Icon {
                kind: IconKind::Check,
                rect: Rect::new(cb.x + 3.0, cb.y + 3.0, 14.0, 14.0),
                color: Color::WHITE,
            });
        }

        // Display only the recorded logical size; no reclaim or ownership proof.
        let display = ReviewDisplay::of(f);
        b.text(
            display.size.label_ar(),
            Rect::new(row_rect.x + 14.0, ry + 8.0, 86.0, 22.0),
            12.5,
            TextWeight::Bold,
            p.ink,
            !matches!(
                display.size,
                crate::smart_review_display::ReviewSize::RecordedLogical(_)
            ),
            TextAlign::Left,
            VAlign::Center,
            false,
        );
        b.text(
            display.size.caption_ar(),
            Rect::new(row_rect.x + 14.0, ry + 32.0, 86.0, 20.0),
            11.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Left,
            VAlign::Center,
            false,
        );
        // Category hints are not safety, age, match or ownership evidence.
        b.badge(
            Rect::new(row_rect.x + 104.0, ry + 19.0, 118.0, 24.0),
            display.hint.label_ar(),
            p.accent_soft,
            p.accent,
            true,
        );
        if evidence_current {
            // Use the existing empty strips around the unchanged category
            // badge. These are text only: no new hit, row or action.
            let caption = ReviewOriginCaption::of(&f.review_origin);
            for (text, offset) in [(caption.basis, 2.0), (caption.missing, 44.0)] {
                b.text(
                    text,
                    Rect::new(row_rect.x + 106.0, ry + offset, 114.0, 16.0),
                    10.5,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Center,
                    VAlign::Center,
                    false,
                );
            }
        }

        // A separate full-width band prevents the compact name and reason
        // from entering the checkbox's metadata band. Wide geometry is unchanged.
        let (name_rect, reason_rect) = if compact {
            (
                Rect::new(row_rect.x + 14.0, ry + 64.0, row_rect.w - 28.0, 22.0),
                Rect::new(row_rect.x + 14.0, ry + 90.0, row_rect.w - 28.0, 30.0),
            )
        } else {
            let tx = row_rect.x + 230.0;
            let tw = (cb.x - 10.0 - tx).max(100.0);
            (
                Rect::new(tx, ry + 8.0, tw, 22.0),
                Rect::new(tx, ry + 32.0, tw, 20.0),
            )
        };
        // Make explicit formatting marks visible in the recorded name only;
        // the original finding and its review/action identity are unchanged.
        b.text(
            display_fragment(&f.name),
            name_rect,
            13.0,
            TextWeight::SemiBold,
            p.ink,
            false,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            &f.reason_ar,
            reason_rect,
            11.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            compact,
        );

        if can_quarantine && !state.cleaner_busy {
            b.push_hit(row_rect, act);
        }
        ry += row_h;
    }

    y + card.h + 12.0
}

// For display only: the producer's Option still gates availability, but the
// exact byte counts determine the label. Tiny positive shares must not
// appear as zero, and rounded near-full shares must not appear complete.
fn indexed_share_display(
    row_bytes: u64,
    reported_share: Option<f32>,
    indexed_total_bytes: Option<u64>,
) -> (String, Option<f64>) {
    let Some(total) = indexed_total_bytes.filter(|&total| total != 0 && row_bytes <= total) else {
        return ("غير متاح".into(), None);
    };
    if !reported_share.is_some_and(|share| share.is_finite() && (0.0..=100.0).contains(&share)) {
        return ("غير متاح".into(), None);
    }

    let label = if row_bytes == 0 {
        "0.0%".into()
    } else if row_bytes == total {
        "100.0%".into()
    } else {
        // Round to tenths of a percent in u128 before interpreting endpoints.
        let tenths = (u128::from(row_bytes) * 1000 + u128::from(total) / 2) / u128::from(total);
        match tenths {
            0 => "<0.1%".into(),
            1000 => ">99.9%".into(),
            _ => format!("{}.{}%", tenths / 10, tenths % 10),
        }
    };
    (label, Some(row_bytes as f64 / total as f64))
}

// Public owner documentation matches only the recorded lexical shape. It
// does not establish installation ownership, launcher version/closure,
// retention or rebuild availability, and grants no cleanup authority.
const EPIC_GUIDANCE_H: f32 = 156.0;
const EPIC_GUIDANCE_MIN_W: f32 = 352.0; // Native witness: 324 DIP inner text.
const EPIC_GUIDANCE_TITLE: &str = "مطابقة شكلية لتوثيق Epic • مش ترشيح حذف";
const EPIC_GUIDANCE_LEGACY: &str =
    "التوثيق للقديم ويشترط إغلاق المشغّل؛ الملكية والإصدار والإغلاق غير مؤكدة.";
const EPIC_GUIDANCE_PREVIEW: &str =
    "Preview له إجراء داخل التطبيق؛ الحاجة للاحتفاظ وإمكان إعادة البناء وتكلفته والاتصال غير مؤكدة.";
const EPIC_DOCUMENTED_NAMES: [&str; 3] = ["webcache", "webcache_4147", "webcache_4430"];

fn accepted_tree_projection(state: &AppState) -> bool {
    !state.cleaner_busy
        && !state.tree_loading
        && state.pending_clean.is_none()
        && state.tab == ActiveTab::Cleaner
        && state.cleaner_subtab == CleanerSubTab::Tree
        && state.summary.is_some()
        && state.completed_clean_scan == Some(state.clean_scan_id)
        && state
            .inventory
            .as_ref()
            .is_some_and(|i| i.drive_letter.eq_ignore_ascii_case(&state.cleaner_drive))
        && state
            .drives
            .iter()
            .any(|d| d.letter.eq_ignore_ascii_case(&state.cleaner_drive))
}

fn epic_documented_tree_name_bit(
    node: &fadda_core::TreeNodeSummary,
    selected_drive: &str,
    current_parent: Option<&(u64, String)>,
) -> u8 {
    let Some((parent_frn, parent_name)) = current_parent else {
        return 0;
    };
    if !node.is_dir
        || node.frn == 0
        || *parent_frn == 0
        || node.parent_frn != *parent_frn
        || node.frn == *parent_frn
        || !parent_name.eq_ignore_ascii_case("saved")
    {
        return 0;
    }
    let Some(path) = node.full_path.to_str() else {
        return 0;
    };
    if path.contains('/') || path.contains('\u{fffd}') {
        return 0;
    }
    let mut parts = path.split('\\');
    let drive = parts.next().unwrap_or_default().as_bytes();
    let selected = selected_drive.as_bytes();
    if drive.len() != 2
        || selected.len() != 1
        || !drive[0].is_ascii_alphabetic()
        || drive[1] != b':'
        || !drive[0].eq_ignore_ascii_case(&selected[0])
        || !parts
            .next()
            .is_some_and(|part| part.eq_ignore_ascii_case("users"))
    {
        return 0;
    }
    let Some(profile) = parts.next() else {
        return 0;
    };
    // Only lexical validation of existing recorded text, no storage access.
    if fadda_core::storage::write_guard::validate_component(profile).is_err() {
        return 0;
    }
    for expected in ["appdata", "local", "epicgameslauncher", "saved"] {
        if !parts
            .next()
            .is_some_and(|part| part.eq_ignore_ascii_case(expected))
        {
            return 0;
        }
    }
    let Some(leaf) = parts.next() else {
        return 0;
    };
    if parts.next().is_some() || !node.name.eq_ignore_ascii_case(leaf) {
        return 0;
    }
    EPIC_DOCUMENTED_NAMES
        .iter()
        .position(|name| leaf.eq_ignore_ascii_case(name))
        .map_or(0, |i| 1u8 << i)
}

fn epic_guidance_visible_name_mask(
    state: &AppState,
    accepted: bool,
    unknown_files: bool,
    count: usize,
) -> u8 {
    if !accepted {
        return 0;
    }
    // Same displayed row population/cap as the Tree loop, not all indexed
    // directories and not the transient scroll-clipped set of pixels.
    state
        .tree_nodes
        .iter()
        .filter(|row| row.is_dir || !unknown_files)
        .take(count)
        .fold(0, |mask, node| {
            mask | epic_documented_tree_name_bit(
                node,
                &state.cleaner_drive,
                state.tree_stack.last(),
            )
        })
}

fn epic_guidance_names(mask: u8) -> Option<&'static str> {
    match mask {
        1 => Some("webcache"),
        2 => Some("webcache_4147"),
        3 => Some("webcache, webcache_4147"),
        4 => Some("webcache_4430"),
        5 => Some("webcache, webcache_4430"),
        6 => Some("webcache_4147, webcache_4430"),
        7 => Some("webcache, webcache_4147, webcache_4430"),
        _ => None,
    }
}

// Static read-only card; no hit region, focus stop, row, action, or size.
// Rectangles, font sizes and complete caveats are the measured native copy.
fn build_epic_owner_guidance_card(b: &mut Builder<'_>, card: Rect, names: &str) {
    let p = b.p;
    let inner_x = card.x + 14.0;
    let inner_w = card.w - 28.0;
    b.card(card);
    b.text(
        EPIC_GUIDANCE_TITLE,
        Rect::new(inner_x, card.y + 10.0, inner_w, 22.0),
        13.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        names,
        Rect::new(inner_x, card.y + 35.0, inner_w, 20.0),
        12.0,
        TextWeight::Regular,
        p.ink,
        false,
        TextAlign::Left,
        VAlign::Center,
        false,
    );
    b.text(
        EPIC_GUIDANCE_LEGACY,
        Rect::new(inner_x, card.y + 58.0, inner_w, 40.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        true,
    );
    b.text(
        EPIC_GUIDANCE_PREVIEW,
        Rect::new(inner_x, card.y + 101.0, inner_w, 40.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        true,
    );
}

fn build_cleaner_tree_panel(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    let p = b.p;
    let unknown_files = state.file_candidates_require_full_analysis();
    let accepted = accepted_tree_projection(state);
    #[cfg(any(windows, test))]
    let evidence_scope = accepted.then(|| {
        Arc::new(TreeEvidenceScope {
            drive: state.cleaner_drive.clone(),
            scan_id: state.clean_scan_id,
            projection_revision: state.tree_projection_revision(),
            stack: state.tree_stack.clone(),
            folders_only: unknown_files,
        })
    });
    let count = state
        .tree_nodes
        .iter()
        .filter(|row| row.is_dir || !unknown_files)
        .count()
        .min(120);
    let indexed_total_bytes = state
        .inventory
        .as_ref()
        .filter(|inv| inv.drive_letter.eq_ignore_ascii_case(&state.cleaner_drive))
        .map(|inv| inv.total_bytes);
    let tracked_count = state
        .tree_tracked_count
        .filter(|&n| !unknown_files && n >= state.tree_nodes.len());
    // Keep the caveat independent of the nested Back button and path.
    let scope_h = if w < 400.0 { 40.0 } else { 22.0 };
    let base_h = if unknown_files && w < 400.0 {
        116.0
    } else if unknown_files || tracked_count.is_some() {
        96.0
    } else {
        74.0
    };
    let bar = Rect::new(x, y, w, base_h + scope_h - 22.0);
    let scope = Rect::new(bar.x + 14.0, bar.y + 5.0, bar.w - 28.0, scope_h);
    let detail_y = scope.bottom();
    b.card(bar);

    let index_info = match state.inventory.as_ref() {
        // Failed acquisition can still return an inventory built from an empty index.
        Some(inv) if inv.total_dirs == 0 && inv.total_files == 0 && inv.total_bytes == 0 => {
            "حجم الملفات المفهرسة مش متاح".into()
        }
        Some(inv) => format!(
            "فهرس الملفات ({:.2} ث) • {} ملف • {} مجلد • الإجمالي {}",
            inv.elapsed_ms as f64 / 1000.0,
            inv.total_files,
            inv.total_dirs,
            format_bytes_human(inv.total_bytes)
        ),
        None => "اضغط «فحص الآن» عشان تبني فهرس الملفات".into(),
    };

    let crumb = match state.tree_stack.as_slice() {
        [] => format!("{}:\\", state.cleaner_drive),
        [(_, name)] => format!("{}:\\{}\\", state.cleaner_drive, display_fragment(name)),
        _ => format!("{}:\\…\\", state.cleaner_drive),
    };

    if !state.tree_stack.is_empty() {
        b.button(
            Rect::new(bar.x + 12.0, detail_y + 2.0, 110.0, 34.0),
            "رجوع للأعلى ↑",
            p.ghost_bg,
            p.ghost_hover,
            p.ink,
            Some(p.border),
            true,
            UiAction::TreeGoUp,
        );
    }

    let text_x = if state.tree_stack.is_empty() {
        bar.x + 14.0
    } else {
        bar.x + 132.0
    };
    let text_w = (bar.right() - 14.0 - text_x).max(120.0);
    b.text(
        "للعرض فقط • الحجم المفهرس، مش استخدام القرص",
        scope,
        12.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        true,
    );
    b.text(
        index_info,
        Rect::new(text_x, detail_y, text_w, 20.0),
        12.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    let crumb_rect = Rect::new(text_x, detail_y + 22.0, text_w, 18.0);
    let deep_leaf = state
        .tree_stack
        .last()
        .filter(|_| state.tree_stack.len() > 1);
    if let Some((_, leaf)) = deep_leaf {
        // Elide ancestors explicitly so the current stored folder name does not
        // compete with the length or direction of the preceding path.
        b.text(
            crumb,
            Rect::new(crumb_rect.x, crumb_rect.y, 52.0, crumb_rect.h),
            11.0,
            TextWeight::Regular,
            p.muted,
            false,
            TextAlign::Left,
            VAlign::Center,
            false,
        );
        let shown_leaf = display_fragment(leaf);
        let (label, rtl, ink, align) = if leaf.is_empty() {
            ("اسم المجلد غير متاح", true, p.muted, TextAlign::Right)
        } else {
            (shown_leaf.as_str(), false, p.ink, TextAlign::Left)
        };
        b.text(
            label,
            Rect::new(
                crumb_rect.x + 56.0,
                crumb_rect.y,
                crumb_rect.w - 56.0,
                crumb_rect.h,
            ),
            11.0,
            TextWeight::SemiBold,
            ink,
            rtl,
            align,
            VAlign::Center,
            false,
        );
    } else {
        b.text(
            crumb,
            crumb_rect,
            11.0,
            TextWeight::Regular,
            p.muted,
            false,
            TextAlign::Left,
            VAlign::Center,
            false,
        );
    }
    if unknown_files {
        b.text(
            "المجلدات فقط • ترشيحات الملفات تحتاج فحص كامل",
            Rect::new(
                bar.x + 14.0,
                detail_y + 42.0,
                bar.w - 28.0,
                if w < 400.0 { 40.0 } else { 20.0 },
            ),
            11.5,
            TextWeight::SemiBold,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            true,
        );
    } else if let Some(tracked) = tracked_count {
        b.text(
            format!("المعروض: {count} من {tracked} عنصر مسجّل هنا"),
            Rect::new(bar.x + 14.0, detail_y + 42.0, bar.w - 28.0, 20.0),
            11.5,
            TextWeight::SemiBold,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
    }
    y += bar.h + 12.0;
    if let Some(names) = (w >= EPIC_GUIDANCE_MIN_W)
        .then(|| epic_guidance_visible_name_mask(state, accepted, unknown_files, count))
        .and_then(epic_guidance_names)
    {
        build_epic_owner_guidance_card(b, Rect::new(x, y, w, EPIC_GUIDANCE_H), names);
        y += EPIC_GUIDANCE_H + 12.0;
    }

    let row_h = 54.0;
    let body_h = if count == 0 {
        92.0
    } else {
        count as f32 * row_h
    };
    let card = Rect::new(x, y, w, body_h);
    b.card(card);

    if count == 0 {
        b.text(
            if state.tree_loading {
                "جارٍ تحميل عناصر المجلد…"
            } else if unknown_files {
                "ترشيحات الملفات غير متاحة هنا"
            } else if tracked_count == Some(0) {
                "مافيش عناصر مسجّلة للعرض هنا"
            } else {
                "القائمة مش متاحة هنا"
            },
            Rect::new(card.x + 20.0, card.y + 32.0, card.w - 40.0, 26.0),
            13.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
        return y + card.h + 12.0;
    }

    let mut ry = card.y;
    for (idx, node) in state
        .tree_nodes
        .iter()
        .filter(|row| row.is_dir || !unknown_files)
        .take(count)
        .enumerate()
    {
        if idx > 0 {
            b.hairline(card.x + 14.0, card.right() - 14.0, ry);
        }
        let row_rect = Rect::new(card.x + 2.0, ry, card.w - 4.0, row_h);
        #[cfg(any(windows, test))]
        if let Some(scope) = evidence_scope.as_ref() {
            b.tree_evidence_rows.push(TreeEvidenceRow {
                key: TreeEvidenceKey {
                    scope: Arc::clone(scope),
                    ordinal: idx,
                    frn: node.frn,
                    parent_frn: node.parent_frn,
                    is_dir: node.is_dir,
                    name: node.name.clone(),
                    path: node.full_path.as_os_str().to_os_string(),
                },
                rect: row_rect,
            });
        }
        let drill_act = UiAction::DrillTreeNode(node.frn, node.name.clone());
        let can_drill = node.is_dir && node.frn > 0;
        if can_drill && b.is_hovered(&drill_act) {
            b.fill_rounded(
                Rect::new(row_rect.x + 4.0, ry + 2.0, row_rect.w - 8.0, row_h - 4.0),
                8.0,
                p.card_alt,
            );
        }

        // Use a disclosure cue only where the existing row supports navigation.
        let icon_rect = Rect::new(row_rect.right() - 40.0, ry + 15.0, 24.0, 24.0);
        if node.is_dir {
            b.cmds.push(DrawCmd::Icon {
                kind: if can_drill {
                    IconKind::ChevronLeft
                } else {
                    IconKind::Folder
                },
                rect: icon_rect,
                color: p.accent,
            });
        } else {
            // A file observation is not a cleanup recommendation.
            b.stroke_rounded(
                Rect::new(icon_rect.x + 5.0, icon_rect.y + 3.0, 14.0, 18.0),
                2.0,
                1.5,
                p.muted,
            );
            for (dy, length) in [(10.0, 8.0), (14.0, 6.0)] {
                b.cmds.push(DrawCmd::Line {
                    x0: icon_rect.x + 8.0,
                    y0: icon_rect.y + dy,
                    x1: icon_rect.x + 8.0 + length,
                    y1: icon_rect.y + dy,
                    width: 1.5,
                    color: p.muted,
                });
            }
        }

        // Tree is read-only until an explicit reviewed row confirmation exists.
        // The former direct-action slot stays inert; row geometry is unchanged.

        b.text(
            format_bytes_human(node.size_bytes),
            Rect::new(row_rect.x + 92.0, ry + 8.0, 88.0, 20.0),
            12.5,
            TextWeight::Bold,
            p.ink,
            false,
            TextAlign::Left,
            VAlign::Center,
            false,
        );
        let (share_label, share_fraction) =
            indexed_share_display(node.size_bytes, node.pct_of_drive, indexed_total_bytes);
        b.text(
            share_label,
            Rect::new(row_rect.x + 92.0, ry + 28.0, 88.0, 18.0),
            11.0,
            TextWeight::Regular,
            p.muted,
            share_fraction.is_none(),
            TextAlign::Left,
            VAlign::Center,
            false,
        );

        // Middle proportional size bar + name
        let mid_x = row_rect.x + 188.0;
        let mid_w = (icon_rect.x - 10.0 - mid_x).max(100.0);
        // Present recorded names only; all drill/quarantine actions above
        // retain the original values. Keep the generated Arabic count in its
        // own run so it cannot be reordered by a mixed-script name.
        b.text(
            display_fragment(&node.name),
            Rect::new(mid_x, ry + 6.0, mid_w, 22.0),
            12.5,
            TextWeight::SemiBold,
            p.ink,
            false,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        if node.is_dir {
            b.text(
                format!("({} ملف)", node.file_count),
                Rect::new(mid_x, ry + 28.0, mid_w, 14.0),
                10.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
        }
        let bar_y = if node.is_dir { 43.0 } else { 34.0 };
        let bar_rect = Rect::new(mid_x, ry + bar_y, mid_w, 7.0);
        b.fill_rounded(bar_rect, 3.5, p.track);
        if let Some(fraction) = share_fraction.filter(|fraction| *fraction > 0.0) {
            // No minimum fill: a tiny share may be below a display pixel.
            let fill_w = (f64::from(bar_rect.w) * fraction) as f32;
            if fill_w > 0.0 {
                b.fill_rounded(
                    Rect::new(bar_rect.right() - fill_w, bar_rect.y, fill_w, bar_rect.h),
                    3.5_f32.min(fill_w / 2.0),
                    if fraction >= 0.25 {
                        p.warning_fg
                    } else {
                        p.accent
                    },
                );
            }
        }

        if can_drill {
            let hit = Rect::new(mid_x, ry, row_rect.right() - mid_x, row_h);
            b.push_hit(hit, drill_act);
        }
        ry += row_h;
    }

    y + card.h + 12.0
}

fn build_appmove_tab(b: &mut Builder<'_>, state: &AppState, x: f32, mut y: f32, w: f32) -> f32 {
    let p = b.p;
    y = build_page_header(
        b,
        x,
        y,
        w,
        "نقل داخل الجهاز",
        "بين أقراص الكمبيوتر ده، مش لجهاز تاني.",
        Some(("تحديث القائمة", !state.apps_busy, UiAction::RefreshApps)),
    );

    let subbar = Rect::new(x, y, w, 46.0);
    b.card(subbar);
    let gap = 8.0;
    let btn_w = (w - 20.0 - gap * 2.0) / 3.0;
    for (idx, sub) in AppSubTab::ALL.iter().enumerate() {
        let bx = subbar.right() - 10.0 - (idx as f32 + 1.0) * btn_w - (idx as f32) * gap;
        let brect = Rect::new(bx, subbar.y + 6.0, btn_w, 34.0);
        let active = state.app_subtab == *sub;
        let label = match sub {
            AppSubTab::Move => "نقل البرامج",
            AppSubTab::UnusedAndManage => "استخدام البرامج",
            AppSubTab::PersonalFolders => "مجلداتك",
        };
        b.button(
            brect,
            label,
            if active { p.accent_soft } else { p.card },
            p.ghost_hover,
            if active { p.accent } else { p.ink },
            Some(p.border),
            true,
            UiAction::SetAppSubTab(*sub),
        );
    }
    y += 58.0;

    y = build_appmove_target_step(b, state, x, y, w);

    if let Some(status) = state.displayed_appmove_status() {
        b.status_banner(Rect::new(x, y, w, 42.0), status);
        y += 54.0;
    }
    if let Some((scope, unverified)) = state.displayed_appmove_fidelity() {
        let receipt = Rect::new(x, y, w, 86.0);
        b.card(receipt);
        for (text, dy, weight) in [
            (scope, 7.0, TextWeight::SemiBold),
            (unverified, 44.0, TextWeight::Regular),
        ] {
            b.text(
                text,
                Rect::new(x + 14.0, y + dy, w - 28.0, 34.0),
                12.0,
                weight,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Top,
                true,
            );
        }
        y += receipt.h + 12.0;
    }

    if state.app_subtab == AppSubTab::UnusedAndManage {
        return build_unused_apps_panel(b, state, x, y, w);
    }
    if state.app_subtab == AppSubTab::PersonalFolders {
        return build_personal_folders_panel(b, state, x, y, w);
    }

    // Keep the pending preview at the selected row, including after scrolling.
    let mut pending = state.pending_move_idx.filter(|&idx| idx < state.apps.len());
    if state.apps_busy {
        if let Some(idx) = pending.take() {
            y = build_appmove_confirmation(b, state, idx, x, y, w) + 12.0;
        }
    }
    let header_h = 67.0;
    let body_h = if state.apps_busy || state.apps.is_empty() {
        132.0
    } else {
        state.apps.len().min(200) as f32 * 62.0
            + if pending.is_some_and(|idx| idx < 200) {
                APPMOVE_CONFIRM_HEIGHT
            } else {
                0.0
            }
    };
    let card_rect = Rect::new(x, y, w, header_h + body_h);
    b.card(card_rect);
    b.text(
        "٢. اختار برنامج وراجع النقل",
        Rect::new(x + 16.0, y + 7.0, w - 32.0, 29.0),
        15.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );

    b.text(
        "البرنامج",
        Rect::new(x + 238.0, y + 38.0, w - 254.0, 28.0),
        12.5,
        TextWeight::SemiBold,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "الإجراء",
        Rect::new(x + 14.0, y + 38.0, 88.0, 28.0),
        12.5,
        TextWeight::SemiBold,
        p.muted,
        true,
        TextAlign::Center,
        VAlign::Center,
        false,
    );
    b.text(
        "الحجم",
        Rect::new(x + 112.0, y + 38.0, 73.0, 28.0),
        12.5,
        TextWeight::SemiBold,
        p.muted,
        true,
        TextAlign::Left,
        VAlign::Center,
        false,
    );
    b.text(
        "القرص",
        Rect::new(x + 192.0, y + 38.0, 40.0, 28.0),
        12.5,
        TextWeight::SemiBold,
        p.muted,
        true,
        TextAlign::Center,
        VAlign::Center,
        false,
    );
    b.hairline(card_rect.x, card_rect.right(), card_rect.y + header_h);

    let mut ry = card_rect.y + header_h;
    if state.apps_busy {
        b.cmds.push(DrawCmd::Icon {
            kind: IconKind::Spinner(state.anim_tick),
            rect: Rect::new(
                card_rect.x + card_rect.w * 0.5 - 14.0,
                ry + 34.0,
                28.0,
                28.0,
            ),
            color: p.accent,
        });
        b.text(
            "جارٍ تجهيز قائمة البرامج أو تنفيذ الطلب...",
            Rect::new(card_rect.x + 20.0, ry + 72.0, card_rect.w - 40.0, 24.0),
            13.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
    } else if state.apps.is_empty() {
        let msg = if state.apps_loaded {
            "مفيش برامج متاحة للنقل في القائمة دي."
        } else {
            "اعرض البرامج الأول، وبعدها اختار برنامج للمراجعة."
        };
        b.text(
            msg,
            Rect::new(card_rect.x + 20.0, ry + 26.0, card_rect.w - 40.0, 26.0),
            13.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
        if !state.apps_loaded {
            b.button(
                Rect::new(
                    card_rect.x + card_rect.w * 0.5 - 66.0,
                    ry + 66.0,
                    132.0,
                    36.0,
                ),
                "عرض البرامج",
                p.accent,
                p.accent_hover,
                Color::WHITE,
                None,
                true,
                UiAction::RefreshApps,
            );
        }
    } else {
        for (i, app) in state.apps.iter().take(200).enumerate() {
            if pending == Some(i) {
                let confirm_x = x + 8.0;
                ry = build_appmove_confirmation(b, state, i, confirm_x, ry, w - 16.0);
            }
            if i > 0 || pending == Some(i) {
                b.hairline(card_rect.x + 16.0, card_rect.right() - 16.0, ry);
            }
            let row_h = 62.0;

            let name_x = x + 238.0;
            let name_w = w - 254.0;
            b.text(
                display_fragment(&app.name),
                Rect::new(name_x, ry + 10.0, name_w, 22.0),
                13.5,
                TextWeight::SemiBold,
                p.ink,
                false,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            let sub = if app.is_moved {
                format!("اتنقل قبل كده • {}", app.publisher)
            } else if app.publisher.is_empty() {
                app.category.clone()
            } else {
                format!("{} • {}", app.publisher, app.category)
            };
            #[cfg(any(windows, test))]
            if state.apps_loaded && !state.apps_busy && state.pending_move_idx.is_none() {
                b.appmove_evidence_rows.push(AppMoveEvidenceRow {
                    key: AppMoveEvidenceKey {
                        target_drive: state.appmove_target_drive.clone(),
                        ordinal: i,
                        id: app.id.clone(),
                        name: app.name.clone(),
                        install_path: app.install_path.as_os_str().to_os_string(),
                        drive: app.drive_letter.clone(),
                        secondary: sub.clone(),
                        size_origin: app.size_origin,
                        visible_bytes: (app.size_origin != AppSizeOrigin::Unavailable)
                            .then_some(app.size_bytes),
                        moved: app.is_moved,
                    },
                    rect: Rect::new(card_rect.x + 2.0, ry, card_rect.w - 4.0, row_h),
                });
            }
            b.text(
                sub,
                Rect::new(name_x, ry + 34.0, name_w, 18.0),
                11.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );

            // Drive badge
            b.badge(
                Rect::new(x + 192.0, ry + 19.0, 40.0, 24.0),
                &format!("{}:", app.drive_letter),
                if app.is_moved { p.success_bg } else { p.track },
                if app.is_moved { p.success_fg } else { p.ink },
                false,
            );

            build_app_size(b, Rect::new(x + 112.0, ry, 73.0, row_h), app);

            // Action button
            let act_rect = Rect::new(x + 14.0, ry + 15.0, 88.0, 32.0);
            if app.is_moved {
                b.button(
                    act_rect,
                    "رجّع لمكانه",
                    p.card,
                    p.ghost_hover,
                    p.ink,
                    Some(p.border),
                    !state.apps_busy,
                    UiAction::RestoreApp(app.id.clone()),
                );
            } else if app
                .drive_letter
                .eq_ignore_ascii_case(&state.appmove_target_drive)
            {
                b.badge(act_rect, "نفس القرص", p.track, p.muted, true);
            } else {
                b.button(
                    act_rect,
                    "راجع النقل",
                    p.card,
                    p.ghost_hover,
                    p.ink,
                    Some(p.border),
                    !state.apps_busy,
                    UiAction::RequestMoveApp(i),
                );
            }

            ry += row_h;
        }
    }

    y + card_rect.h + 12.0
}

fn build_appmove_target_step(b: &mut Builder<'_>, state: &AppState, x: f32, y: f32, w: f32) -> f32 {
    let p = b.p;
    let cols = (((w - 32.0 + 6.0) / 52.0).floor() as usize).max(1);
    let rows = state.drives.len().max(1).div_ceil(cols);
    let bar = Rect::new(x, y, w, 62.0 + rows as f32 * 38.0);
    b.card(bar);
    let caption = if state.app_subtab == AppSubTab::UnusedAndManage {
        "وجهة نقل البرامج والمجلدات"
    } else {
        "١. اختار وجهة النقل"
    };
    b.text(
        caption,
        Rect::new(x + 16.0, y + 8.0, w - 32.0, 26.0),
        15.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );

    let allowed = state
        .drives
        .iter()
        .any(|d| d.letter.eq_ignore_ascii_case("G"));
    let explanation = if state.drives_busy && state.drives.is_empty() {
        "جارٍ قراءة الأقراص"
    } else if !allowed {
        "قرص النقل المسموح مش ظاهر"
    } else if !state.appmove_target_drive.eq_ignore_ascii_case("G") {
        "اختار القرص المسموح"
    } else {
        "النقل مسموح إلى"
    };
    let gate_w = (w - 146.0).min(220.0);
    let gate_x = bar.right() - 16.0 - gate_w;
    b.text(
        explanation,
        Rect::new(gate_x + 36.0, y + 36.0, gate_w - 36.0, 19.0),
        11.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "G:",
        Rect::new(gate_x, y + 36.0, 34.0, 19.0),
        12.0,
        TextWeight::SemiBold,
        p.ink,
        false,
        TextAlign::Center,
        VAlign::Center,
        false,
    );
    if let Some(d) = state
        .drives
        .iter()
        .find(|d| d.letter.eq_ignore_ascii_case(&state.appmove_target_drive))
    {
        // The selected volume and the G-only move policy are distinct.
        // Use the same recorded letter as the value below, not the policy letter.
        b.text(
            format!("{}:", d.letter),
            Rect::new(x + 16.0, y + 6.0, 26.0, 16.0),
            10.5,
            TextWeight::SemiBold,
            p.ink,
            false,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
        b.text(
            "فراغ القرص",
            Rect::new(x + 46.0, y + 6.0, 82.0, 16.0),
            10.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Left,
            VAlign::Center,
            false,
        );
        if d.total_bytes == 0 {
            b.text(
                "المساحة مش معروفة",
                Rect::new(x + 16.0, y + 36.0, 102.0, 19.0),
                11.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Left,
                VAlign::Center,
                false,
            );
        } else {
            // NativeDriveInfo retains volume-wide free space, not the
            // caller's available space (which may be quota-limited).
            b.text(
                format_bytes_human(d.free_bytes),
                Rect::new(x + 16.0, y + 23.0, 102.0, 19.0),
                11.5,
                TextWeight::Regular,
                p.muted,
                false,
                TextAlign::Left,
                VAlign::Center,
                false,
            );
            b.text(
                "المتاح لك غير مقاس",
                Rect::new(x + 16.0, y + 43.0, 112.0, 16.0),
                10.0,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Left,
                VAlign::Center,
                false,
            );
        }
    }
    for (i, d) in state.drives.iter().enumerate() {
        let active = state.appmove_target_drive.eq_ignore_ascii_case(&d.letter);
        let pill = Rect::new(
            bar.right() - 16.0 - 46.0 - (i % cols) as f32 * 52.0,
            bar.y + 60.0 + (i / cols) as f32 * 38.0,
            46.0,
            32.0,
        );
        let action = UiAction::SelectAppMoveTarget(d.letter.clone());
        let bg = if active {
            p.accent_soft
        } else if b.is_hovered(&action) {
            p.ghost_hover
        } else {
            p.card
        };
        b.fill_rounded(pill, 8.0, bg);
        b.stroke_rounded(pill, 8.0, 1.0, if active { p.accent } else { p.border });
        b.text(
            format!("{}:", d.letter),
            pill,
            12.5,
            TextWeight::SemiBold,
            if active { p.accent } else { p.ink },
            false,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
        b.push_hit(pill, action);
    }
    y + bar.h + 12.0
}

const APPMOVE_CONFIRM_HEIGHT: f32 = 196.0;

fn build_appmove_confirmation(
    b: &mut Builder<'_>,
    state: &AppState,
    idx: usize,
    x: f32,
    y: f32,
    w: f32,
) -> f32 {
    let p = b.p;
    let app = &state.apps[idx];
    let card = Rect::new(x, y, w, APPMOVE_CONFIRM_HEIGHT);
    b.appmove_confirmation_card = Some((idx, card));
    b.fill_rounded(card, 10.0, p.sidebar);
    b.stroke_rounded(card, 10.0, 1.0, p.border);
    b.text(
        "٣. اتأكد من البرنامج والوجهة",
        Rect::new(x + 14.0, y + 8.0, w - 28.0, 23.0),
        15.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        display_fragment(&app.name),
        Rect::new(x + 14.0, y + 32.0, w - 28.0, 22.0),
        14.0,
        TextWeight::SemiBold,
        p.ink,
        false,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    let half = (w - 38.0) / 2.0;
    // A recorded choice is not a proof of move eligibility or capacity.
    let destination_label = if !state.appmove_target_drive.eq_ignore_ascii_case("G") {
        "وجهة غير مسموحة"
    } else if !state
        .drives
        .iter()
        .any(|d| d.letter.eq_ignore_ascii_case("G"))
    {
        "الوجهة مش ظاهرة"
    } else {
        "الوجهة المختارة"
    };
    for (cell_x, label, drive) in [
        (x + w - 14.0 - half, "القرص الحالي", &app.drive_letter),
        (x + 14.0, destination_label, &state.appmove_target_drive),
    ] {
        b.text(
            label,
            Rect::new(cell_x, y + 60.0, half, 18.0),
            11.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            format!("{drive}:"),
            Rect::new(cell_x, y + 78.0, half, 20.0),
            13.0,
            TextWeight::SemiBold,
            p.ink,
            false,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
    }
    b.text(
        "نقل مجلد البرنامج على نفس الجهاز فقط.",
        Rect::new(x + 14.0, y + 104.0, w - 28.0, 18.0),
        12.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "تشغيله وتفعيله بعد النقل مش مضمونين.",
        Rect::new(x + 14.0, y + 124.0, w - 28.0, 18.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.button(
        Rect::new(x + 14.0, y + 152.0, 108.0, 34.0),
        "ابدأ النقل",
        p.accent,
        p.accent_hover,
        Color::WHITE,
        None,
        !state.apps_busy,
        UiAction::ConfirmMoveApp(idx),
    );
    b.button(
        Rect::new(x + 130.0, y + 152.0, 82.0, 34.0),
        "إلغاء",
        p.card,
        p.ghost_hover,
        p.ink,
        Some(p.border),
        true,
        UiAction::CancelMoveApp,
    );
    y + card.h
}

fn build_app_size(b: &mut Builder<'_>, rect: Rect, app: &DetectedApp) {
    let middle = rect.y + rect.h / 2.0;
    let origin = match app.size_origin {
        AppSizeOrigin::ObservedFolder => "مرصود بالمجلد",
        AppSizeOrigin::InstallerEstimate => "تقدير المُثبّت",
        AppSizeOrigin::MoveRecord => "من سجل النقل",
        AppSizeOrigin::Unavailable => "الحجم غير متاح",
    };
    let has_bytes = app.size_origin != AppSizeOrigin::Unavailable;
    if has_bytes {
        b.text(
            format_bytes_human(app.size_bytes),
            Rect::new(rect.x, middle - 19.0, rect.w, 21.0),
            12.5,
            TextWeight::SemiBold,
            b.p.ink,
            false,
            TextAlign::Left,
            VAlign::Center,
            false,
        );
    }
    b.text(
        origin,
        Rect::new(
            rect.x,
            if has_bytes {
                middle + 3.0
            } else {
                middle - 9.0
            },
            rect.w,
            18.0,
        ),
        10.0,
        TextWeight::Regular,
        b.p.muted,
        true,
        TextAlign::Left,
        VAlign::Center,
        false,
    );
}

fn build_unused_apps_panel(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    let p = b.p;
    let unused_bytes: u64 = state
        .all_apps
        .iter()
        .filter(|a| a.usage_status.is_unused_candidate())
        .map(|a| a.size_bytes)
        .sum();
    let unused_cnt = state
        .all_apps
        .iter()
        .filter(|a| a.usage_status.is_unused_candidate())
        .count();

    let banner = Rect::new(x, y, w, 58.0);
    b.card(banner);
    b.text(
        format!(
            "برامج محتاجة مراجعة الاستخدام: {unused_cnt} · الحجم الظاهر {}",
            format_bytes_human(unused_bytes)
        ),
        Rect::new(banner.x + 16.0, banner.y + 8.0, banner.w - 32.0, 22.0),
        13.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "دي مؤشرات استخدام من ويندوز. الإزالة والإصلاح مش متاحين هنا.",
        Rect::new(banner.x + 16.0, banner.y + 32.0, banner.w - 32.0, 18.0),
        11.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    y += 70.0;

    // Sort indices: UnusedRecommendRemove first, then RarelyUsed, then Unknown, then Active; by size desc.
    let mut order: Vec<usize> = (0..state.all_apps.len()).collect();
    order.sort_by(|&ia, &ib| {
        let a = &state.all_apps[ia];
        let b_app = &state.all_apps[ib];
        let rank = |s: AppUsageStatus| match s {
            AppUsageStatus::UnusedRecommendRemove => 0u8,
            AppUsageStatus::RarelyUsed => 1,
            AppUsageStatus::Unknown => 2,
            AppUsageStatus::Active => 3,
        };
        rank(a.usage_status)
            .cmp(&rank(b_app.usage_status))
            .then_with(|| b_app.size_bytes.cmp(&a.size_bytes))
    });

    let count = order.len().min(150);
    let narrow = w < 500.0;
    let row_h = if narrow { 92.0 } else { 66.0 };
    let body_h = if state.apps_busy || count == 0 {
        110.0
    } else {
        count as f32 * row_h
    };
    let card = Rect::new(x, y, w, body_h);
    b.card(card);

    if state.apps_busy {
        b.text(
            "جارٍ تحليل سجل البرامج وتواريخ آخر تشغيل...",
            Rect::new(card.x + 20.0, card.y + 42.0, card.w - 40.0, 26.0),
            13.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
        return y + card.h + 12.0;
    }
    if count == 0 {
        b.text(
            "حدّث القائمة عشان تعرض معلومات الاستخدام المتاحة.",
            Rect::new(card.x + 20.0, card.y + 42.0, card.w - 40.0, 26.0),
            13.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
        return y + card.h + 12.0;
    }

    let mut ry = card.y;
    for (pos, orig_idx) in order.into_iter().take(count).enumerate() {
        let app = &state.all_apps[orig_idx];
        if pos > 0 {
            b.hairline(card.x + 14.0, card.right() - 14.0, ry);
        }

        // Left action buttons: Uninstall + Repair (disabled under G:-only write guard)
        let action_y = ry + if narrow { 52.0 } else { 17.0 };
        let uninst_rect = Rect::new(card.x + 14.0, action_y, 74.0, 32.0);
        b.button(
            uninst_rect,
            "إزالة",
            p.danger_bg,
            p.ghost_hover,
            p.danger_fg,
            Some(p.danger_fg),
            false,
            UiAction::UninstallApp(orig_idx),
        );
        let repair_rect = Rect::new(card.x + 94.0, action_y, 62.0, 32.0);
        b.button(
            repair_rect,
            "إصلاح",
            p.ghost_bg,
            p.ghost_hover,
            p.ink,
            Some(p.border),
            false,
            UiAction::RepairApp(orig_idx),
        );

        build_app_size(
            b,
            if narrow {
                Rect::new(card.x + 14.0, ry + 5.0, 76.0, 44.0)
            } else {
                Rect::new(card.x + 164.0, ry, 76.0, row_h)
            },
            app,
        );

        // Usage status badge
        let (ubg, ufg) = match app.usage_status {
            AppUsageStatus::UnusedRecommendRemove => (p.danger_bg, p.danger_fg),
            AppUsageStatus::RarelyUsed => (p.warning_bg, p.warning_fg),
            AppUsageStatus::Active => (p.success_bg, p.success_fg),
            AppUsageStatus::Unknown => (p.track, p.muted),
        };
        b.badge(
            if narrow {
                Rect::new(card.right() - 144.0, ry + 56.0, 128.0, 24.0)
            } else {
                Rect::new(card.x + 246.0, ry + 21.0, 128.0, 24.0)
            },
            app.usage_status.label_ar(),
            ubg,
            ufg,
            true,
        );

        // App name + usage detail on right
        let nx = card.x + if narrow { 104.0 } else { 382.0 };
        let nw = card.right() - 16.0 - nx;
        let title = if app.version.is_empty() {
            app.name.clone()
        } else {
            format!("{} ({})", app.name, app.version)
        };
        b.text(
            title,
            Rect::new(nx, ry + 10.0, nw, 22.0),
            13.0,
            TextWeight::SemiBold,
            p.ink,
            false,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        let detail = match app.last_used_days {
            Some(days) if !app.usage_source.is_empty() => format!(
                "آخر استخدام: منذ {days} يوم ({}) • {}",
                app.usage_source, app.publisher
            ),
            Some(days) => format!("مثبّت منذ {days} يوم بدون سجل تشغيل • {}", app.publisher),
            None => format!("القرص {}: • {}", app.drive_letter, app.publisher),
        };
        b.text(
            detail,
            Rect::new(nx, ry + 36.0, nw, 18.0),
            11.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );

        ry += row_h;
    }

    y + card.h + 12.0
}

fn build_personal_folders_panel(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    let p = b.p;
    let info = Rect::new(x, y, w, 66.0);
    b.card(info);
    b.text(
        "٢. راجع المجلد ومكانه الحالي",
        Rect::new(x + 16.0, y + 8.0, w - 32.0, 24.0),
        15.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "زر «نقل المجلد» بيبدأ النقل للوجهة المختارة مباشرة.",
        Rect::new(x + 16.0, y + 32.0, w - 32.0, 28.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Top,
        true,
    );
    y += info.h + 12.0;

    let count = state.personal_folders.len();
    let row_h = 66.0;
    let card = Rect::new(
        x,
        y,
        w,
        if count == 0 {
            96.0
        } else {
            count as f32 * row_h
        },
    );
    b.card(card);

    if count == 0 {
        b.text(
            "اضغط «تحديث القائمة» لقراءة مسارات وأحجام المجلدات الشخصية",
            Rect::new(card.x + 20.0, card.y + 34.0, card.w - 40.0, 26.0),
            13.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
        return y + card.h + 12.0;
    }

    let mut ry = card.y;
    for (idx, fld) in state.personal_folders.iter().enumerate() {
        if idx > 0 {
            b.hairline(card.x + 14.0, card.right() - 14.0, ry);
        }
        let same_target = fld
            .drive_letter
            .eq_ignore_ascii_case(&state.appmove_target_drive);
        let btn_rect = Rect::new(card.x + 14.0, ry + 17.0, 88.0, 32.0);
        if same_target {
            b.badge(btn_rect, "على الوجهة", p.track, p.muted, true);
        } else {
            b.button(
                btn_rect,
                "نقل المجلد",
                p.card,
                p.ghost_hover,
                p.ink,
                Some(p.border),
                !state.apps_busy && !state.appmove_target_drive.eq_ignore_ascii_case("C"),
                UiAction::MovePersonalFolder(idx),
            );
        }

        b.text(
            format_bytes_human(fld.size_bytes),
            Rect::new(card.x + 112.0, ry + 10.0, 73.0, 22.0),
            13.0,
            TextWeight::Bold,
            p.ink,
            false,
            TextAlign::Left,
            VAlign::Center,
            false,
        );
        b.text(
            format!("{} ملف", fld.file_count),
            Rect::new(card.x + 112.0, ry + 34.0, 73.0, 18.0),
            11.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Left,
            VAlign::Center,
            false,
        );

        b.badge(
            Rect::new(card.x + 192.0, ry + 21.0, 40.0, 24.0),
            &format!("{}:", fld.drive_letter),
            p.track,
            p.ink,
            false,
        );

        let nx = card.x + 238.0;
        let nw = w - 254.0;
        b.text(
            &fld.name_ar,
            Rect::new(nx, ry + 10.0, nw, 22.0),
            13.5,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            fld.current_path.to_string_lossy().as_ref(),
            Rect::new(nx, ry + 36.0, nw, 18.0),
            11.0,
            TextWeight::Regular,
            p.muted,
            false,
            TextAlign::Right,
            VAlign::Center,
            false,
        );

        ry += row_h;
    }

    y + card.h + 12.0
}

const ARCHIVE_V1_FOLDER_REVIEW_NOTE: &str = "المجلدات الفاضية مش بتتحفظ.";
const ARCHIVE_V1_FOLDER_RECEIPT_NOTE: &str = "نسخة ملفات فقط؛ المجلدات الفاضية مش محفوظة.";
const ARCHIVE_RESTORE_LATER_MEMBER_NOTE: &str = "أي ملفات بعد نقطة التوقف ما اتحاولش حفظها.";

const ARCHIVE_LIST_DIRECTORY_LABEL: &str = "مجلد البحث عن النسخ (على الجهاز ده)";
const ARCHIVE_RESTORE_DIRECTORY_LABEL: &str = "مكان الحفظ المقترح للاستعادة";
const ARCHIVE_HANDOFF_TITLE: &str = "لو هتنقل النسخة لجهاز تاني";
const ARCHIVE_HANDOFF_ROWS: [&str; 4] = [
    "انسخ ملف النسخة اللي اتحفظ فوق لوسيط تخزين موثوق. سيب الأصل؛ الملف غير مشفّر.",
    "في فضّي على الجهاز التاني، حط نسخة في «مجلد البحث عن النسخ» المعروض هناك، من غير استبدال.",
    "حدّث الأقراص لما الزر يبقى متاح. لو ظهرت النسخة، اعتمد قرص الحفظ واستعدها.",
    "البرامج والإعدادات مش ضمن النسخة؛ تثبيت البرامج وتجهيز الإعدادات خطوة منفصلة.",
];

fn build_archive_handoff_guidance(b: &mut Builder<'_>, x: f32, y: f32, w: f32) -> f32 {
    // This is a local receipt's manual next-step guidance, not a copy
    // operation or a path assertion about a second PC.
    let p = b.p;
    let row_h = if w < 480.0 { 48.0 } else { 36.0 };
    let card = Rect::new(x, y, w, 44.0 + ARCHIVE_HANDOFF_ROWS.len() as f32 * row_h);
    b.card(card);
    b.text(
        ARCHIVE_HANDOFF_TITLE,
        Rect::new(x + 16.0, y + 8.0, w - 32.0, 24.0),
        14.5,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    for (index, text) in ARCHIVE_HANDOFF_ROWS.into_iter().enumerate() {
        b.text(
            text,
            Rect::new(x + 16.0, y + 36.0 + index as f32 * row_h, w - 32.0, row_h),
            12.0,
            TextWeight::Regular,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Top,
            true,
        );
    }
    card.bottom() + 12.0
}

const ARCHIVE_SOURCE_PREVIEW_LIMIT: &str =
    "المراجعة بتعرض مسارات ويندوز المسجلة فقط، مش قائمة الملفات اللي هتدخل النسخة ولا موافقة على النسخ.";
const ARCHIVE_SOURCE_PREVIEW_AVAILABILITY: &str =
    "معاينة اختيارية؛ وجود المجلدات وإمكانية القراءة مش متحقق منهم.";

const ARCHIVE_PATH_SHORTENED: &str = "عرض مختصر؛ بقية المسار مش ظاهرة.";
const ARCHIVE_PATH_OPEN: &str = "عرض المسار بالكامل";

fn archive_path_text_height(w: f32, units: usize) -> f32 {
    let chars_per_line = (((w - 24.0) / 16.0) as usize).max(1);
    let lines = units.div_ceil(chars_per_line) + 1;
    (lines as f32 * 17.0).max(22.0)
}

fn build_archive_path_reader(
    b: &mut Builder<'_>,
    state: &AppState,
    raw: &str,
    viewer: &ArchivePathViewer,
    x: f32,
    y: f32,
    w: f32,
) -> f32 {
    let p = b.p;
    let page = viewer.reader.page();
    let piece_height = |units| archive_path_text_height(w, units);
    let h = 68.0
        + page
            .pieces
            .iter()
            .map(|piece| 24.0 + piece_height(piece.display_units))
            .sum::<f32>()
        + 44.0;
    let card = Rect::new(x, y, w, h);
    b.card(card);
    b.archive_path_reader_card = Some((viewer.request_id, viewer.row, card));
    b.text(
        format!(
            "المسار الكامل · جزء {} من {}",
            viewer.reader.current() + 1,
            viewer.reader.page_count()
        ),
        Rect::new(x + 12.0, y + 6.0, w - 24.0, 22.0),
        13.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "الأسماء بالترتيب؛ الفواصل محددة.",
        Rect::new(x + 12.0, y + 30.0, w - 24.0, 18.0),
        11.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "تحكم واتجاه وبعض التشكيل بالصيغة",
        Rect::new(x + 92.0, y + 48.0, w - 104.0, 18.0),
        11.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        r"\u{...}",
        Rect::new(x + 12.0, y + 48.0, 72.0, 18.0),
        11.5,
        TextWeight::Regular,
        p.muted,
        false,
        TextAlign::Left,
        VAlign::Center,
        false,
    );
    let mut py = y + 68.0;
    for piece in &page.pieces {
        let role = if piece.component == 0 {
            "جذر المسار".into()
        } else if piece.part_count == 1 {
            format!("الاسم {}", piece.component)
        } else {
            format!(
                "الاسم {} · جزء {} من {}",
                piece.component,
                piece.part + 1,
                piece.part_count
            )
        };
        let reserve = if piece.separator_after { 108.0 } else { 0.0 };
        b.text(
            role,
            Rect::new(x + 12.0 + reserve, py, w - 24.0 - reserve, 18.0),
            11.5,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        if piece.separator_after {
            b.text(
                "بعده فاصل",
                Rect::new(x + 34.0, py, 80.0, 18.0),
                11.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            b.text(
                r"\",
                Rect::new(x + 12.0, py, 18.0, 18.0),
                11.5,
                TextWeight::Regular,
                p.ink,
                false,
                TextAlign::Left,
                VAlign::Center,
                false,
            );
        }
        let value_h = piece_height(piece.display_units);
        b.text(
            display_fragment(&raw[piece.start..piece.end]),
            Rect::new(x + 12.0, py + 20.0, w - 24.0, value_h),
            11.5,
            TextWeight::Regular,
            p.ink,
            false,
            TextAlign::Left,
            VAlign::Top,
            true,
        );
        py += 24.0 + value_h;
    }
    let control_w = (w - 24.0 - 16.0) / 5.0;
    for (index, (label, command)) in [
        ("أول", ArchivePathCommand::First),
        ("السابق", ArchivePathCommand::Previous),
        ("التالي", ArchivePathCommand::Next),
        ("آخر", ArchivePathCommand::Last),
        ("إغلاق", ArchivePathCommand::Close),
    ]
    .into_iter()
    .enumerate()
    {
        let action = UiAction::ArchiveSourcePathReader {
            request_id: viewer.request_id,
            row: viewer.row,
            page: Some(viewer.reader.current()),
            command,
        };
        b.button(
            Rect::new(
                x + w - 12.0 - control_w * (index as f32 + 1.0) - 4.0 * index as f32,
                py + 4.0,
                control_w,
                32.0,
            ),
            label,
            p.ghost_bg,
            p.ghost_hover,
            p.ink,
            Some(p.border),
            state.can_archive_path_reader_action(
                viewer.request_id,
                viewer.row,
                Some(viewer.reader.current()),
                command,
            ),
            action,
        );
    }
    card.bottom() + 6.0
}

fn build_archive_source_review(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    let p = b.p;
    let note = Rect::new(x, y, w, 94.0);
    b.card(note);
    b.text(
        ARCHIVE_SOURCE_PREVIEW_LIMIT,
        Rect::new(x + 12.0, y + 7.0, w - 24.0, 48.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Top,
        true,
    );
    b.text(
        ARCHIVE_SOURCE_PREVIEW_AVAILABILITY,
        Rect::new(x + 12.0, y + 55.0, w - 24.0, 32.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Top,
        true,
    );
    y += note.h + 6.0;
    if let (Some(rows), Some(request_id)) = (
        state.archive_source_path_rows(),
        state.archive_source_path_generation(),
    ) {
        for ((label, observation), row) in ARCHIVE_SOURCE_LABELS
            .into_iter()
            .zip(rows)
            .zip(ArchivePathRow::ALL)
        {
            let raw = observation.display_path();
            let long = raw.is_some_and(is_long);
            let summary = raw.and_then(compact_summary);
            let path = if long {
                None
            } else {
                raw.map(display_fragment)
            };
            let path_h = path.as_ref().map_or(0.0, |display| {
                archive_path_text_height(w, display.encode_utf16().count())
            });
            let last_h = summary.as_ref().map_or(0.0, |summary| {
                archive_path_text_height(w, summary.last_name.encode_utf16().count())
            });
            let card_h = if summary.is_some() {
                158.0 + last_h
            } else if long {
                80.0
            } else {
                48.0 + path_h
            };
            let card = Rect::new(x, y, w, card_h);
            b.card(card);
            b.text(
                label,
                Rect::new(x + 12.0, y + 4.0, w - 24.0, 19.0),
                13.0,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            b.text(
                observation.status_ar(),
                Rect::new(x + 12.0, y + 24.0, w - 24.0, 20.0),
                11.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Top,
                true,
            );
            if let Some(display) = path {
                b.text(
                    display,
                    Rect::new(x + 12.0, y + 44.0, w - 24.0, path_h),
                    11.5,
                    TextWeight::Regular,
                    p.ink,
                    false,
                    TextAlign::Left,
                    VAlign::Top,
                    true,
                );
            }
            if let Some(summary) = summary {
                b.text(
                    ARCHIVE_PATH_SHORTENED,
                    Rect::new(x + 12.0, y + 45.0, w - 24.0, 28.0),
                    11.5,
                    TextWeight::SemiBold,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Top,
                    true,
                );
                b.text(
                    "جذر المسار",
                    Rect::new(x + 132.0, y + 74.0, w - 144.0, 19.0),
                    11.5,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                b.text(
                    summary.root,
                    Rect::new(x + 12.0, y + 74.0, 110.0, 19.0),
                    11.5,
                    TextWeight::Regular,
                    p.ink,
                    false,
                    TextAlign::Left,
                    VAlign::Center,
                    false,
                );
                b.text(
                    if summary.name_shortened {
                        "بداية آخر اسم (مختصر)"
                    } else {
                        "آخر اسم"
                    },
                    Rect::new(x + 12.0, y + 94.0, w - 24.0, 19.0),
                    11.5,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                b.text(
                    summary.last_name,
                    Rect::new(x + 12.0, y + 114.0, w - 24.0, last_h),
                    11.5,
                    TextWeight::Regular,
                    p.ink,
                    false,
                    TextAlign::Left,
                    VAlign::Top,
                    true,
                );
                let opener = Rect::new(x + 12.0, y + 120.0 + last_h, 160.0, 30.0);
                b.archive_path_reader_openers
                    .push((request_id, row, opener));
                let action = UiAction::ArchiveSourcePathReader {
                    request_id,
                    row,
                    page: None,
                    command: ArchivePathCommand::Open,
                };
                let enabled = state.can_archive_path_reader_action(
                    request_id,
                    row,
                    None,
                    ArchivePathCommand::Open,
                );
                b.button(
                    opener,
                    if enabled {
                        ARCHIVE_PATH_OPEN
                    } else {
                        "المسار مفتوح"
                    },
                    p.ghost_bg,
                    p.ghost_hover,
                    p.ink,
                    Some(p.border),
                    enabled,
                    action,
                );
            } else if long {
                b.text(
                    "تعذّر عرض المسار بالكامل.",
                    Rect::new(x + 12.0, y + 46.0, w - 24.0, 30.0),
                    11.5,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Top,
                    true,
                );
            }
            y += card.h + 6.0;
            if let Some(viewer) = state
                .archive_path_viewer()
                .filter(|viewer| viewer.row == row && viewer.request_id == request_id)
            {
                if let Some(raw) = raw {
                    y = build_archive_path_reader(b, state, raw, viewer, x, y, w);
                }
            }
        }
    } else {
        let card = Rect::new(x, y, w, 42.0);
        b.card(card);
        b.text(
            if state.archive_source_review_pending() {
                "جار تحديد المسارات..."
            } else {
                "مراجعة المسارات غير متاحة."
            },
            Rect::new(x + 12.0, y + 4.0, w - 24.0, 34.0),
            12.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            true,
        );
        y += card.h + 6.0;
    }
    y + 6.0
}

/// Bound rendered text without splitting a Unicode scalar or its escaped
/// display token. The input stays unchanged and never becomes an action path.
fn bounded_archive_detail_text(raw: &str, max_units: usize) -> (String, bool) {
    let mut display = String::new();
    let mut units = 0;
    for scalar in raw.chars() {
        let mut bytes = [0; 4];
        let token = display_fragment(scalar.encode_utf8(&mut bytes));
        let n = token.encode_utf16().count();
        if units + n > max_units {
            return (display, true);
        }
        display.push_str(&token);
        units += n;
    }
    (display, false)
}

fn archive_list_detail_fields(
    row: &fadda_mover::BackupArchiveSummary,
) -> Vec<(&'static str, String)> {
    let (label, label_short) = bounded_archive_detail_text(&row.label, 128);
    let name = row.archive_path.file_name().and_then(|name| name.to_str());
    let path = row.archive_path.to_str();
    let mut fields = vec![(
        if label_short {
            "الاسم المقروء من الترويسة (مختصر)"
        } else {
            "الاسم المقروء من الترويسة"
        },
        if label.is_empty() {
            "اسم فارغ مسجّل".into()
        } else {
            label
        },
    )];
    for (value, limit, full, shortened, unavailable) in [
        (
            name,
            256,
            "اسم ملف النسخة",
            "بداية اسم ملف النسخة (مختصر)",
            "تعذّر عرض اسم الملف بدقة.",
        ),
        (
            path,
            256,
            "المسار المقروء من القائمة",
            "بداية المسار (مختصر؛ البقية مش ظاهرة)",
            "تعذّر عرض المسار بدقة.",
        ),
    ] {
        fields.push(if let Some(raw) = value.filter(|raw| !raw.is_empty()) {
            let (display, short) = bounded_archive_detail_text(raw, limit);
            (if short { shortened } else { full }, display)
        } else {
            (full, unavailable.into())
        });
    }
    fields.extend([
        (
            "طول ملف النسخة عند الحصر (بايت)",
            row.archive_bytes.to_string(),
        ),
        (
            "عدد سجلات الملفات المعلن في الترويسة",
            row.entry_count.to_string(),
        ),
        (
            "وقت الإنشاء المعلن (ثواني Unix UTC)",
            row.created_unix.to_string(),
        ),
    ]);
    fields
}

// A lower bound for v1 framing only: magic/version/time/label length/count
// (32 bytes, omitting the label bytes) plus each member's path length, one
// name byte, payload length and 64-byte digest (77 bytes, no payload).
// A mismatch of the recorded observations is not proof of actual corruption.
fn archive_list_minimum_framing_mismatch(archive_bytes: u64, entry_count: u64) -> bool {
    const MIN_HEADER: u64 = 32;
    const MIN_MEMBER: u64 = 77;
    archive_bytes
        .checked_sub(MIN_HEADER)
        .is_none_or(|remaining| entry_count > remaining / MIN_MEMBER)
}

fn build_archive_list_detail(
    b: &mut Builder<'_>,
    generation: u64,
    ordinal: usize,
    row: &fadda_mover::BackupArchiveSummary,
    x: f32,
    y: f32,
    w: f32,
) -> f32 {
    let p = b.p;
    let fields = archive_list_detail_fields(row);
    let value_height = |value: &str| archive_path_text_height(w, value.encode_utf16().count());
    let fields_height = fields
        .iter()
        .map(|(_, value)| 24.0 + value_height(value))
        .sum::<f32>();
    // Only the currently opened recorded detail gets this observation.
    let framing_mismatch =
        archive_list_minimum_framing_mismatch(row.archive_bytes, row.entry_count);
    let warning_height = if framing_mismatch { 78.0 } else { 0.0 };
    let card = Rect::new(x, y, w, 114.0 + fields_height + warning_height);
    b.card(card);
    b.button(
        Rect::new(x + 12.0, y + 12.0, 82.0, 30.0),
        "إغلاق",
        p.ghost_bg,
        p.ghost_hover,
        p.ink,
        Some(p.border),
        true,
        UiAction::ReviewListedArchive {
            generation,
            ordinal,
            open: false,
        },
    );
    b.text(
        format!("تفاصيل النسخة رقم {}", ordinal + 1),
        Rect::new(x + 104.0, y + 13.0, w - 116.0, 28.0),
        14.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "اسم الترويسة مقروء وقد يتضمن استبدالًا؛ محتوى النسخة ومصدرها مش متحققين.",
        Rect::new(x + 12.0, y + 48.0, w - 24.0, 56.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Top,
        true,
    );
    let mut at = y + 108.0;
    for (label, value) in fields {
        b.text(
            label,
            Rect::new(x + 12.0, at, w - 24.0, 24.0),
            11.5,
            TextWeight::SemiBold,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Top,
            true,
        );
        let height = value_height(&value);
        b.text(
            value,
            Rect::new(x + 12.0, at + 24.0, w - 24.0, height),
            12.0,
            TextWeight::Regular,
            p.ink,
            false,
            TextAlign::Left,
            VAlign::Top,
            true,
        );
        at += 24.0 + height;
    }
    if framing_mismatch {
        b.text(
            concat!(
                "الطول المسجّل أقل من الحد الأدنى للترويسة وعدد السجلات المعلن، حتى من غير بيانات الملفات.\n",
                "ممكن يكون الطول والترويسة اتقريوا في وقتين مختلفين؛ المحتوى مش متحقق."
            ),
            Rect::new(x + 12.0, at + 6.0, w - 24.0, warning_height - 6.0),
            12.0,
            TextWeight::SemiBold,
            p.warning_fg,
            true,
            TextAlign::Right,
            VAlign::Top,
            true,
        );
    }
    card.bottom() + 12.0
}

fn build_transfer_tab(b: &mut Builder<'_>, state: &AppState, x: f32, mut y: f32, w: f32) -> f32 {
    let p = b.p;
    y = build_page_header(
        b,
        x,
        y,
        w,
        "نسخ الملفات واستعادتها",
        "مش لنقل ويندوز أو البرامج أو الإعدادات.",
        Some((
            if state.transfer_subtab == TransferSubTab::BackupRestore {
                "تحديث الأقراص"
            } else {
                "تحديث القائمة"
            },
            state.can_refresh_transfer_hub(),
            UiAction::RefreshTransferHub,
        )),
    );

    // 4 sub-tabs
    let subbar = Rect::new(x, y, w, 46.0);
    b.card(subbar);
    let gap = 6.0;
    let btn_w = (w - 20.0 - gap * 3.0) / 4.0;
    for (idx, sub) in TransferSubTab::ALL.iter().enumerate() {
        let bx = subbar.right() - 10.0 - (idx as f32 + 1.0) * btn_w - (idx as f32) * gap;
        let brect = Rect::new(bx, subbar.y + 6.0, btn_w, 34.0);
        let active = state.transfer_subtab == *sub;
        b.button(
            brect,
            sub.label_ar(),
            if active { p.accent_fill } else { p.ghost_bg },
            if active {
                p.accent_fill_hover
            } else {
                p.ghost_hover
            },
            if active { Color::WHITE } else { p.ink },
            if active { None } else { Some(p.border) },
            true,
            UiAction::SetTransferSubTab(*sub),
        );
        if active {
            // The open tab keeps its own marker even when another tab has keyboard focus.
            b.fill_rounded(
                Rect::new(
                    brect.x + (brect.w - 18.0) * 0.5,
                    brect.bottom() + 2.0,
                    18.0,
                    2.0,
                ),
                1.0,
                p.accent_ink,
            );
        }
    }
    y += 58.0;

    let archive_restore = state.displayed_archive_restore();
    if let Some(receipt) = archive_restore.filter(|receipt| receipt.files_saved > 0) {
        b.status_banner(
            Rect::new(x, y, w, 38.0),
            &StatusBanner {
                tone: StatusTone::Success,
                text: format!("اتحفظ {} ملف.", receipt.files_saved),
            },
        );
        y += 44.0;
        for (text, height) in [
            ("بيانات الملفات طابقت بصماتها في الأرشيف قبل الحفظ.", 34.0),
            ("الناتج ما اتقراش تاني.", 22.0),
            (ARCHIVE_V1_FOLDER_RECEIPT_NOTE, 26.0),
        ] {
            b.text(
                text,
                Rect::new(x + 12.0, y, w - 24.0, height),
                12.0,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Top,
                true,
            );
            y += height + 4.0;
        }
        y = build_recovery_receipt_detail(
            b,
            x,
            y,
            w,
            "مجلد الحفظ",
            &receipt.destination.to_string_lossy(),
            false,
        );
    } else if archive_restore.is_some() {
        // An empty archive has no output file to describe or verify.
        b.status_banner(
            Rect::new(x, y, w, 38.0),
            &StatusBanner {
                tone: StatusTone::Info,
                text: "مفيش ملفات مسجّلة للاستعادة.".into(),
            },
        );
        y += 44.0;
    } else if let Some(status) = state.displayed_transfer_status() {
        // Keep explicit failure/residue lines readable without shrinking the
        // Archive banner. Arbitrarily long backend detail may still wrap.
        let extra_lines = status.text.lines().count().saturating_sub(2).min(4);
        let status_height = 42.0 + 22.0 * extra_lines as f32;
        // A positive multiline Create receipt may now report observed omissions.
        // Allow for wrapping without changing the existing two-line receipt
        // or failure-banner height. This affects display only.
        let status_height = if extra_lines > 0 && state.displayed_created_archive_path().is_some() {
            let units_per_line = (((w - 28.0) / 9.0) as usize).max(1);
            let lines = status
                .text
                .lines()
                .take(6)
                .map(|line| line.encode_utf16().count().div_ceil(units_per_line).max(1))
                .sum::<usize>()
                .min(12);
            status_height.max(lines as f32 * 18.0 + 12.0)
        } else {
            status_height
        };
        b.status_banner(Rect::new(x, y, w, status_height), status);
        y += status_height + 12.0;
    }
    if let Some(prefix) = state.displayed_archive_written_prefix() {
        let reread_note = prefix.files_written > 0;
        let card = Rect::new(x, y, w, if reread_note { 98.0 } else { 76.0 });
        b.card(card);
        for (idx, (label, value)) in [
            ("ملفات اكتمل طلب كتابتها", prefix.files_written.to_string()),
            ("حجمها المنطقي فقط", format!("{} B", prefix.logical_bytes)),
        ]
        .into_iter()
        .enumerate()
        {
            let row_y = y + 5.0 + idx as f32 * 22.0;
            b.text(
                label,
                Rect::new(x + 148.0, row_y, w - 160.0, 21.0),
                11.5,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            b.text(
                value,
                Rect::new(x + 12.0, row_y, 130.0, 21.0),
                11.5,
                TextWeight::Regular,
                p.ink,
                false,
                TextAlign::Left,
                VAlign::Center,
                false,
            );
        }
        if reread_note {
            b.text(
                "الناتج ما اتقراش؛ مش مؤكّد إنه ثبت على القرص.",
                Rect::new(x + 12.0, y + 51.0, w - 24.0, 19.0),
                11.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
        }
        // Counted member stops end this attempt; no claim that later members
        // exist, or about other operations or underlying reader prefetch.
        b.text(
            ARCHIVE_RESTORE_LATER_MEMBER_NOTE,
            Rect::new(
                x + 12.0,
                y + if reread_note { 73.0 } else { 51.0 },
                w - 24.0,
                19.0,
            ),
            11.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        y = card.bottom() + 12.0;
    }
    if let Some(path) = state.displayed_created_archive_path() {
        // Dedicated receipt line, not dependent on wrapping the backend banner.
        b.text(
            ARCHIVE_V1_FOLDER_RECEIPT_NOTE,
            Rect::new(x + 12.0, y, w - 24.0, 26.0),
            12.0,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Top,
            true,
        );
        y += 30.0;
        y = build_recovery_receipt_detail(
            b,
            x,
            y,
            w,
            "ملف النسخة اللي اتحفظ",
            &path.to_string_lossy(),
            false,
        );
    }
    if let Some(bytes) = state.displayed_archive_logical_bytes() {
        let receipt = Rect::new(x, y, w, 32.0);
        b.card(receipt);
        b.text(
            "حجم الملفات المنطقي في آخر عملية",
            Rect::new(receipt.x + 132.0, receipt.y, receipt.w - 148.0, receipt.h),
            12.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            format_bytes_human(bytes),
            Rect::new(receipt.x + 16.0, receipt.y, 108.0, receipt.h),
            12.0,
            TextWeight::SemiBold,
            p.ink,
            false,
            TextAlign::Left,
            VAlign::Center,
            false,
        );
        y += receipt.h + 12.0;
    }

    if let Some(notice) = state.displayed_archive_refresh_notice() {
        b.status_banner(Rect::new(x, y, w, 42.0), notice);
        y += 54.0;
    }

    match state.transfer_subtab {
        TransferSubTab::BackupRestore => {
            // These are display paths only. The backend still chooses and validates all writes.
            let storage = Path::new(&state.storage_root_display);
            let list_dir = storage.join("backups");
            let candidate = state.archive_suggested_target();
            let reviewed = state.archive_reviewed_target();
            let unavailable_copy = state
                .archive_destination_issue()
                .map(|issue| issue.caption_and_hint());
            let preview_dirs = candidate.map(|target| {
                if cfg!(windows) {
                    (
                        PathBuf::from(format!(r"{target}:\FaddaData\backups")),
                        PathBuf::from(format!(r"{target}:\FaddaRestored")),
                    )
                } else {
                    (list_dir.clone(), storage.join("restored"))
                }
            });

            const FIDELITY_ROW_H: f32 = 32.0;
            const EMPTY_FOLDER_ROW_H: f32 = 22.0;
            let review_rows_h = FIDELITY_ROW_H + EMPTY_FOLDER_ROW_H;
            let preview_started = state.archive_source_review_started();
            let hero = Rect::new(
                x,
                y,
                w,
                (if preview_started { 100.0 } else { 150.0 }) + review_rows_h,
            );
            b.card(hero);
            let right_line = |dy, h| Rect::new(x + 16.0, y + dy, w - 32.0, h);
            b.text(
                "اعمل نسخة من ملفاتك",
                Rect::new(hero.x + 126.0, hero.y + 10.0, hero.w - 142.0, 24.0),
                16.0,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            b.button(
                Rect::new(hero.x + 16.0, hero.y + 7.0, 100.0, 30.0),
                "راجع المصادر",
                p.ghost_bg,
                p.ghost_hover,
                p.ink,
                Some(p.border),
                state.can_request_archive_source_paths(),
                UiAction::ReviewArchiveSourcePaths,
            );
            b.text(
                "بيجمع الملفات اللي يقدر يقراها تلقائيًا من المستندات وسطح المكتب والصور. انقل ملف النسخة بنفسك.",
                right_line(39.0, 36.0),
                13.0,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Top,
                true,
            );
            b.text(
                "المحتوى الأساسي للملفات العادية بس. من غير تدفقات بيانات NTFS إضافية أو تواريخ تعديل.",
                right_line(76.0, FIDELITY_ROW_H),
                12.0,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Top,
                true,
            );
            b.text(
                ARCHIVE_V1_FOLDER_REVIEW_NOTE,
                right_line(76.0 + FIDELITY_ROW_H, EMPTY_FOLDER_ROW_H),
                12.0,
                TextWeight::SemiBold,
                p.warning_fg,
                true,
                TextAlign::Right,
                VAlign::Center,
                true,
            );
            b.text(
                "ملف النسخة غير مشفّر. احفظه في مكان خاص.",
                right_line(76.0 + review_rows_h, 20.0),
                12.0,
                TextWeight::SemiBold,
                p.warning_fg,
                true,
                TextAlign::Right,
                VAlign::Center,
                true,
            );
            // When the optional preview is open, the destination and its unchanged
            // action come after the source observations, not above an unseen reply.
            // This changes presentation only; the preview is not an admission gate.
            let (destination_label_rect, destination_path_rect, create_rect) = if preview_started {
                y += hero.h + 12.0;
                y = build_archive_source_review(b, state, x, y, w);
                let destination = Rect::new(x, y, w, 100.0);
                b.card(destination);
                y += destination.h + 12.0;
                (
                    Rect::new(
                        destination.x + 16.0,
                        destination.y + 8.0,
                        destination.w - 32.0,
                        19.0,
                    ),
                    Rect::new(
                        destination.x + 16.0,
                        destination.y + 30.0,
                        destination.w - 32.0,
                        18.0,
                    ),
                    Rect::new(destination.x + 16.0, destination.y + 54.0, 160.0, 36.0),
                )
            } else {
                y += hero.h + 12.0;
                (
                    Rect::new(
                        hero.x + 192.0,
                        hero.y + 98.0 + review_rows_h,
                        hero.w - 208.0,
                        19.0,
                    ),
                    Rect::new(
                        hero.x + 192.0,
                        hero.y + 120.0 + review_rows_h,
                        hero.w - 208.0,
                        18.0,
                    ),
                    Rect::new(hero.x + 16.0, hero.y + 100.0 + review_rows_h, 160.0, 36.0),
                )
            };
            b.text(
                unavailable_copy.map_or(
                    match (preview_started, candidate.is_some() && reviewed.is_none()) {
                        (false, true) => "مكان مقترح للنسخة",
                        (false, false) => "مكان حفظ النسخة الجاية",
                        (true, true) => "مكان مقترح للنسخة التلقائية",
                        (true, false) => "مكان حفظ النسخة التلقائية",
                    },
                    |(caption, _)| caption,
                ),
                destination_label_rect,
                12.0,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            b.text(
                preview_dirs.as_ref().map_or_else(
                    || {
                        unavailable_copy
                            .map_or("مفيش وجهة محددة", |(_, hint)| hint)
                            .into()
                    },
                    |(save_dir, _)| save_dir.to_string_lossy(),
                ),
                destination_path_rect,
                12.0,
                TextWeight::Regular,
                p.ink,
                preview_dirs.is_none(),
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            let (create_label, create_action) = if let Some(target) = reviewed {
                (
                    "إنشاء نسخة ملفات فقط",
                    UiAction::CreatePersonalBackup(target.to_owned()),
                )
            } else {
                (
                    "اعتمد قرص الحفظ",
                    UiAction::ConfirmArchiveTarget(candidate.unwrap_or_default().to_owned()),
                )
            };
            b.button(
                create_rect,
                if state.transfer_busy {
                    "جارٍ العمل..."
                } else if candidate.is_none() {
                    "الوجهة غير جاهزة"
                } else {
                    create_label
                },
                p.accent,
                p.accent_hover,
                Color::WHITE,
                None,
                !state.transfer_busy && candidate.is_some(),
                create_action,
            );
            if state.displayed_created_archive_path().is_some() {
                // Keep the returned file, optional preview-first destination,
                // its unchanged Create action, and future path geometry.
                // Only a completed Create offers manual handoff guidance.
                y = build_archive_handoff_guidance(b, x, y, w);
            }
            let count = state.backups.len();
            let row_h = 74.0;
            // These are the local configured search directory and prospective
            // output, not proof of readability or a path on another PC.
            let list_display = path_display(&list_dir.to_string_lossy());
            let restore_display = preview_dirs.as_ref().map_or_else(
                || "مفيش وجهة محددة".into(),
                |(_, restore_dir)| path_display(&restore_dir.to_string_lossy()),
            );
            let path_height = |display: &str| {
                let chars_per_line = (((w - 32.0) / 16.0) as usize).max(1);
                let units = display.encode_utf16().count();
                if units <= chars_per_line {
                    // Ordinary short paths fit on one line under the same
                    // conservative width estimate. Keep the first Restore CTA
                    // reachable without hiding either directory role.
                    20.0
                } else {
                    let lines = units.div_ceil(chars_per_line) + 1;
                    (lines as f32 * 17.0).max(22.0)
                }
            };
            let list_h = path_height(&list_display);
            let restore_h = path_height(&restore_display);
            let list_value_y = 94.0;
            let list_bottom = list_value_y + list_h;
            let restore_label_y = list_bottom + 2.0;
            let restore_value_y = restore_label_y + 18.0;
            let capacity_y = restore_value_y + restore_h + 2.0;
            let heading_h = if count == 0 {
                list_bottom + 10.0
            } else {
                capacity_y + 24.0
            };
            let visibility_lines = state.displayed_archive_list_visibility_lines();
            let visibility_count = visibility_lines.iter().flatten().count();
            let label_warning = state.displayed_archive_label_warning();
            let footer_count = visibility_count + usize::from(label_warning.is_some());
            let caveat_row_h = if w < 480.0 { 48.0 } else { 36.0 };
            let rows_bottom = heading_h + count as f32 * row_h;
            let caveat_h = if footer_count > 0 {
                footer_count as f32 * caveat_row_h + 12.0
            } else {
                0.0
            };
            let card = Rect::new(x, y, w, rows_bottom + caveat_h);
            b.card(card);
            let right_line = |dy, h| Rect::new(card.x + 16.0, card.y + dy, card.w - 32.0, h);
            b.text(
                "استعد من نسخة موجودة",
                right_line(10.0, 24.0),
                16.0,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            b.text(
                state.archive_list_guidance(),
                right_line(38.0, 36.0),
                13.0,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Top,
                true,
            );
            b.text(
                ARCHIVE_LIST_DIRECTORY_LABEL,
                right_line(76.0, 18.0),
                11.5,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            b.text(
                list_display,
                right_line(list_value_y, list_h),
                12.0,
                TextWeight::Regular,
                p.ink,
                false,
                TextAlign::Right,
                VAlign::Top,
                true,
            );
            if count != 0 {
                b.text(
                    ARCHIVE_RESTORE_DIRECTORY_LABEL,
                    right_line(restore_label_y, 18.0),
                    11.5,
                    TextWeight::SemiBold,
                    p.ink,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                b.text(
                    restore_display,
                    right_line(restore_value_y, restore_h),
                    12.0,
                    TextWeight::Regular,
                    p.ink,
                    preview_dirs.is_none(),
                    TextAlign::Right,
                    VAlign::Top,
                    true,
                );
                b.text(
                    "المساحة المطلوبة للاستعادة مش مقاسة",
                    right_line(capacity_y, 18.0),
                    11.5,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                let opened = state
                    .displayed_archive_list_detail()
                    .map(|(generation, ordinal, _)| (generation, ordinal));
                let mut ry = card.y + heading_h;
                for (ordinal, bk) in state.backups.iter().enumerate() {
                    b.hairline(card.x + 14.0, card.right() - 14.0, ry);
                    b.button(
                        Rect::new(card.x + 14.0, ry + 21.0, 118.0, 32.0),
                        "استعادة النسخة",
                        p.success_bg,
                        p.ghost_hover,
                        p.success_fg,
                        Some(p.success_fg),
                        !state.transfer_busy && reviewed.is_some(),
                        UiAction::RestoreBackup(
                            bk.archive_path.clone(),
                            reviewed.unwrap_or_default().to_owned(),
                        ),
                    );
                    // The existing metadata area is the one local detail
                    // target; the separate Restore button keeps its geometry.
                    // No extra row height or per-row copied path in the action.
                    let detail =
                        state
                            .archive_list_detail_generation(ordinal)
                            .and_then(|generation| {
                                state
                                    .can_archive_list_detail_action(generation, ordinal, true)
                                    .then_some(UiAction::ReviewListedArchive {
                                        generation,
                                        ordinal,
                                        open: true,
                                    })
                            });
                    let detail_rect = Rect::new(card.x + 138.0, ry + 2.0, card.w - 154.0, 70.0);
                    if detail
                        .as_ref()
                        .is_some_and(|action| b.is_hovered(action) || b.is_pressed(action))
                    {
                        b.fill_rounded(detail_rect, 7.0, p.ghost_hover);
                    }
                    b.text(
                        "حجم ملف النسخة",
                        Rect::new(card.x + 140.0, ry + 6.0, 96.0, 18.0),
                        11.0,
                        TextWeight::Regular,
                        p.muted,
                        true,
                        TextAlign::Right,
                        VAlign::Center,
                        false,
                    );
                    b.text(
                        format_bytes_human(bk.archive_bytes),
                        Rect::new(card.x + 140.0, ry + 25.0, 96.0, 22.0),
                        12.5,
                        TextWeight::Bold,
                        p.ink,
                        false,
                        TextAlign::Left,
                        VAlign::Center,
                        false,
                    );
                    b.text(
                        format!("{} ملف مُسجّل", bk.entry_count),
                        Rect::new(card.x + 140.0, ry + 49.0, 96.0, 18.0),
                        11.0,
                        TextWeight::Regular,
                        p.muted,
                        true,
                        TextAlign::Left,
                        VAlign::Center,
                        false,
                    );
                    let nx = card.x + 244.0;
                    let nw = card.right() - 16.0 - nx;
                    b.text(
                        display_fragment(&bk.label),
                        Rect::new(nx, ry + 10.0, nw, 22.0),
                        13.0,
                        TextWeight::SemiBold,
                        p.ink,
                        true,
                        TextAlign::Right,
                        VAlign::Center,
                        false,
                    );
                    b.text(
                        bk.archive_path
                            .to_str()
                            .map(display_fragment)
                            .unwrap_or_else(|| "تعذّر عرض المسار بدقة.".into()),
                        Rect::new(nx, ry + 34.0, nw, 18.0),
                        11.0,
                        TextWeight::Regular,
                        p.muted,
                        false,
                        TextAlign::Right,
                        VAlign::Center,
                        false,
                    );
                    if detail.is_some() || opened.is_some_and(|(_, i)| i == ordinal) {
                        b.text(
                            if detail.is_some() {
                                "عرض التفاصيل"
                            } else {
                                "التفاصيل مفتوحة"
                            },
                            Rect::new(nx, ry + 54.0, nw, 18.0),
                            11.0,
                            TextWeight::SemiBold,
                            p.ink,
                            true,
                            TextAlign::Right,
                            VAlign::Center,
                            false,
                        );
                    }
                    if let Some(action) = detail {
                        b.push_hit(detail_rect, action);
                    }
                    ry += row_h;
                }
            }
            if footer_count > 0 {
                // Appended after all list rows; existing receipt, paths,
                // Restore buttons and their first-page geometry are unchanged.
                b.hairline(card.x + 16.0, card.right() - 16.0, card.y + rows_bottom);
                for (index, note) in visibility_lines.into_iter().flatten().enumerate() {
                    b.text(
                        note,
                        right_line(
                            rows_bottom + 6.0 + index as f32 * caveat_row_h,
                            caveat_row_h,
                        ),
                        12.0,
                        if index == 0 {
                            TextWeight::SemiBold
                        } else {
                            TextWeight::Regular
                        },
                        if index == 0 { p.ink } else { p.muted },
                        true,
                        TextAlign::Right,
                        VAlign::Top,
                        true,
                    );
                }
                if let Some(note) = label_warning {
                    b.text(
                        note,
                        right_line(
                            rows_bottom + 6.0 + visibility_count as f32 * caveat_row_h,
                            caveat_row_h,
                        ),
                        12.0,
                        TextWeight::Regular,
                        p.muted,
                        true,
                        TextAlign::Right,
                        VAlign::Top,
                        true,
                    );
                }
            }
            y += card.h + 12.0;
            if let Some((generation, ordinal, row)) = state.displayed_archive_list_detail() {
                y = build_archive_list_detail(b, generation, ordinal, row, x, y, w);
            }
            // Keep each existing list/Restore/detail hit in the same place.
            // This local receipt comparison comes after all current controls.
            if let Some(note) = state.displayed_created_archive_list_spelling() {
                let relation = Rect::new(x, y, w, if w < 480.0 { 76.0 } else { 60.0 });
                b.card(relation);
                b.text(
                    note,
                    Rect::new(x + 16.0, y + 8.0, w - 32.0, relation.h - 16.0),
                    12.0,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Top,
                    true,
                );
                y += relation.h + 12.0;
            }
        }
        TransferSubTab::LanTransfer => {
            let card = Rect::new(x, y, w, 104.0);
            b.card(card);
            b.text(
                LAN_RECEIVE_PAUSED_AR,
                Rect::new(card.x + 18.0, card.y + 14.0, card.w - 36.0, 28.0),
                14.5,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            b.text(
                "تقدر تعمل نسخة من ملفاتك أو تستعيدها من تبويب النسخ والاستعادة.",
                Rect::new(card.x + 18.0, card.y + 48.0, card.w - 36.0, 38.0),
                12.0,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Center,
                true,
            );
            y += card.h + 12.0;
        }
        TransferSubTab::DataRescue => {
            if let Some(detail) = state.displayed_rescue_error_detail() {
                y = build_recovery_receipt_detail(b, x, y, w, "تفاصيل التوقف", detail, true);
            }
            if let Some(target) = state.displayed_rescue_destination() {
                let detail = Rect::new(x, y, w, 62.0);
                b.card(detail);
                b.text(
                    "مجلد النسخة الأخيرة:",
                    Rect::new(detail.x + 14.0, detail.y + 5.0, detail.w - 28.0, 18.0),
                    11.0,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                b.text(
                    target.to_string_lossy().as_ref(),
                    Rect::new(detail.x + 14.0, detail.y + 24.0, detail.w - 28.0, 32.0),
                    11.0,
                    TextWeight::SemiBold,
                    p.ink,
                    false,
                    TextAlign::Left,
                    VAlign::Top,
                    true,
                );
                y += detail.h + 12.0;
            }
            let scan_rect = Rect::new(x + 14.0, y + 14.0, 136.0, 36.0);
            let chip_w = 46.0;
            let chip_gap = 6.0;
            let chip_pitch = chip_w + chip_gap;
            let chip_right = x + w - 16.0;
            let drive_count = state.drives.len();
            // Keep the one-row arrangement only when every source target clears Scan.
            let inline_sources = chip_right - drive_count as f32 * chip_pitch >= scan_rect.right();
            let (columns, source_y, extra_height) = if inline_sources {
                (drive_count.max(1), 32.0, 0.0)
            } else {
                let columns = (((w - 32.0 + chip_gap) / chip_pitch).floor() as usize).max(1);
                let extra_rows = drive_count.div_ceil(columns).saturating_sub(1);
                (columns, 56.0, 24.0 + extra_rows as f32 * 30.0)
            };
            let destination_y = y + 64.0 + extra_height;
            let bar = Rect::new(x, y, w, 88.0 + extra_height);
            b.card(bar);
            b.text(
                "اختار قرص موصّل وافحصه",
                Rect::new(bar.x + 160.0, bar.y + 8.0, (bar.w - 176.0).max(120.0), 22.0),
                12.5,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            for (idx, d) in state.drives.iter().enumerate() {
                let chip_x = chip_right - chip_w - (idx % columns) as f32 * chip_pitch;
                let chip_y = y + source_y + (idx / columns) as f32 * 30.0;
                let active = state.rescue_source_drive.eq_ignore_ascii_case(&d.letter);
                b.button(
                    Rect::new(chip_x, chip_y, chip_w, 24.0),
                    &format!("{}:", d.letter),
                    if active { p.accent } else { p.ghost_bg },
                    if active {
                        p.accent_hover
                    } else {
                        p.ghost_hover
                    },
                    if active { Color::WHITE } else { p.ink },
                    if active { None } else { Some(p.border) },
                    !state.transfer_busy,
                    UiAction::SelectRescueSourceDrive(d.letter.clone()),
                );
            }
            b.button(
                scan_rect,
                if state.transfer_busy {
                    "العملية جارية…"
                } else {
                    "فحص القرص"
                },
                p.accent,
                p.accent_hover,
                Color::WHITE,
                None,
                !state.transfer_busy,
                UiAction::ScanOfflineDrive,
            );
            let destination_visible = state.rescue_destination_visible();
            let source_is_destination = state.rescue_source_drive.eq_ignore_ascii_case("G");
            b.text(
                if !destination_visible {
                    "قرص الحفظ G: غير متاح."
                } else if source_is_destination {
                    "اختار مصدر غير G: للحفظ."
                } else {
                    "الحفظ في مجلد جديد:"
                },
                Rect::new(bar.x + 170.0, destination_y, (bar.w - 186.0).max(0.0), 20.0),
                11.0,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            b.text(
                fadda_mover::RESCUE_DESTINATION_ROOT,
                Rect::new(bar.x + 14.0, destination_y, 148.0, 20.0),
                11.0,
                TextWeight::SemiBold,
                p.ink,
                false,
                TextAlign::Left,
                VAlign::Center,
                false,
            );
            y += bar.h + 12.0;

            let count = state.offline_profiles.len();
            let compact = w < 500.0;
            let row_h = if compact { 116.0 } else { 62.0 };
            let preview_h = 54.0;
            let previews: Vec<_> = state
                .offline_profiles
                .iter()
                .map(|entry| {
                    // Display-only: this does not grant permission to copy or
                    // promise that the destination can be created.
                    if !destination_visible
                        || !entry
                            .drive_letter
                            .eq_ignore_ascii_case(&state.rescue_source_drive)
                    {
                        return None;
                    }
                    fadda_mover::preview_rescue_destination(entry).ok()
                })
                .collect();
            let preview_count = previews.iter().filter(|target| target.is_some()).count();
            #[cfg(any(windows, test))]
            let evidence_current = state.tab == ActiveTab::Transfer
                && state.transfer_subtab == TransferSubTab::DataRescue
                && !state.transfer_busy
                && state.drives.iter().any(|drive| {
                    drive
                        .letter
                        .eq_ignore_ascii_case(&state.rescue_source_drive)
                });
            let card = Rect::new(
                x,
                y,
                w,
                if count == 0 {
                    94.0
                } else {
                    count as f32 * row_h + preview_count as f32 * preview_h
                },
            );
            b.card(card);
            if count == 0 {
                b.text(
                    "وصّل قرص الجهاز المعطّل عبر SATA أو USB ثم اختر حرفه واضغط «فحص القرص»",
                    Rect::new(card.x + 20.0, card.y + 32.0, card.w - 40.0, 28.0),
                    13.0,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Center,
                    VAlign::Center,
                    false,
                );
            } else {
                let mut ry = card.y;
                for (i, entry) in state.offline_profiles.iter().enumerate() {
                    if i > 0 {
                        b.hairline(card.x + 14.0, card.right() - 14.0, ry);
                    }
                    #[cfg(any(windows, test))]
                    if evidence_current
                        && entry
                            .drive_letter
                            .eq_ignore_ascii_case(&state.rescue_source_drive)
                    {
                        let height = row_h
                            + if previews[i].is_some() {
                                preview_h
                            } else {
                                0.0
                            };
                        b.rescue_evidence_rows.push(RescueEvidenceRow {
                            key: RescueEvidenceKey {
                                selected_drive: state.rescue_source_drive.clone(),
                                drive: entry.drive_letter.clone(),
                                ordinal: i,
                                id: entry.id.clone(),
                                username: entry.username.clone(),
                                folder_label: entry.folder_label_ar.clone(),
                                source: entry.source_path.as_os_str().to_os_string(),
                                size_bytes: entry.size_bytes,
                                file_count: entry.file_count,
                                preview: previews[i]
                                    .as_ref()
                                    .map(|path| path.as_os_str().to_os_string()),
                            },
                            rect: Rect::new(card.x + 2.0, ry, card.w - 4.0, height),
                        });
                    }
                    b.button(
                        Rect::new(card.x + 14.0, ry + 15.0, 118.0, 32.0),
                        "نسخ إلى G:",
                        p.success_btn,
                        Color::rgb(12, 102, 52),
                        Color::WHITE,
                        None,
                        state.rescue_copy_target(entry).is_some(),
                        UiAction::RescueOfflineProfile(i),
                    );
                    b.text(
                        format!(
                            "{} ({} ملف)",
                            format_bytes_human(entry.size_bytes),
                            entry.file_count
                        ),
                        Rect::new(
                            card.x + 140.0,
                            ry,
                            140.0,
                            if compact { 54.0 } else { row_h },
                        ),
                        12.0,
                        TextWeight::SemiBold,
                        p.ink,
                        true,
                        TextAlign::Left,
                        VAlign::Center,
                        false,
                    );
                    let (name_rect, source_rect) = if compact {
                        (
                            Rect::new(card.x + 14.0, ry + 56.0, card.w - 28.0, 22.0),
                            Rect::new(card.x + 14.0, ry + 80.0, card.w - 28.0, 32.0),
                        )
                    } else {
                        let nx = card.x + 288.0;
                        let nw = (card.right() - 16.0 - nx).max(100.0);
                        (
                            Rect::new(nx, ry + 10.0, nw, 22.0),
                            Rect::new(nx, ry + 34.0, nw, 18.0),
                        )
                    };
                    b.text(
                        &entry.folder_label_ar,
                        name_rect,
                        13.0,
                        TextWeight::SemiBold,
                        p.ink,
                        true,
                        TextAlign::Right,
                        VAlign::Center,
                        false,
                    );
                    b.text(
                        entry.source_path.to_string_lossy().as_ref(),
                        source_rect,
                        11.0,
                        TextWeight::Regular,
                        p.muted,
                        false,
                        if compact {
                            TextAlign::Left
                        } else {
                            TextAlign::Right
                        },
                        if compact { VAlign::Top } else { VAlign::Center },
                        compact,
                    );
                    if let Some(target) = &previews[i] {
                        b.text(
                            "مسار الحفظ المقصود:",
                            Rect::new(card.x + 14.0, ry + row_h, card.w - 28.0, 18.0),
                            11.0,
                            TextWeight::Regular,
                            p.muted,
                            true,
                            TextAlign::Right,
                            VAlign::Center,
                            false,
                        );
                        b.text(
                            target.to_string_lossy().as_ref(),
                            Rect::new(card.x + 14.0, ry + row_h + 19.0, card.w - 28.0, 31.0),
                            11.0,
                            TextWeight::SemiBold,
                            p.ink,
                            false,
                            TextAlign::Left,
                            VAlign::Top,
                            true,
                        );
                        ry += preview_h;
                    }
                    ry += row_h;
                }
            }
            y += card.h + 12.0;
        }
        TransferSubTab::ProductKeys => {
            let bar = Rect::new(x, y, w, 62.0);
            b.card(bar);
            b.text(
                "عرض مفاتيح التفعيل الموجودة، من غير نقل التفعيل.",
                Rect::new(bar.x + 186.0, bar.y, (bar.w - 202.0).max(120.0), bar.h),
                12.5,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            b.button(
                Rect::new(bar.x + 14.0, bar.y + 14.0, 160.0, 34.0),
                &format!("تصدير ملف إلى {}:", state.appmove_target_drive),
                p.accent,
                p.accent_hover,
                Color::WHITE,
                None,
                !state.transfer_busy && !state.product_keys.is_empty(),
                UiAction::ExportProductKeys,
            );
            y += 74.0;

            let count = state.product_keys.len();
            let row_h = 62.0;
            let card = Rect::new(
                x,
                y,
                w,
                if count == 0 {
                    94.0
                } else {
                    count as f32 * row_h
                },
            );
            b.card(card);
            if count == 0 {
                b.text(
                    "لم يُعثر على مفاتيح مخزّنة في السجل أو BIOS على هذا النظام",
                    Rect::new(card.x + 20.0, card.y + 32.0, card.w - 40.0, 28.0),
                    13.0,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Center,
                    VAlign::Center,
                    false,
                );
            } else {
                let mut ry = card.y;
                for (i, k) in state.product_keys.iter().enumerate() {
                    if i > 0 {
                        b.hairline(card.x + 14.0, card.right() - 14.0, ry);
                    }
                    let revealed = state.revealed_key_ids.contains(&k.id);
                    b.button(
                        Rect::new(card.x + 14.0, ry + 15.0, 86.0, 32.0),
                        if revealed { "إخفاء" } else { "إظهار" },
                        p.ghost_bg,
                        p.ghost_hover,
                        p.ink,
                        Some(p.border),
                        true,
                        UiAction::ToggleRevealKey(k.id.clone()),
                    );
                    b.text(
                        if revealed {
                            &k.key_value
                        } else {
                            &k.masked_key
                        },
                        Rect::new(card.x + 108.0, ry, 250.0, row_h),
                        12.5,
                        TextWeight::Bold,
                        p.accent,
                        false,
                        TextAlign::Left,
                        VAlign::Center,
                        false,
                    );
                    let nx = card.x + 366.0;
                    let nw = (card.right() - 16.0 - nx).max(100.0);
                    b.text(
                        &k.product_name,
                        Rect::new(nx, ry + 10.0, nw, 22.0),
                        13.0,
                        TextWeight::SemiBold,
                        p.ink,
                        false,
                        TextAlign::Right,
                        VAlign::Center,
                        false,
                    );
                    b.text(
                        &k.source_ar,
                        Rect::new(nx, ry + 34.0, nw, 18.0),
                        11.0,
                        TextWeight::Regular,
                        p.muted,
                        true,
                        TextAlign::Right,
                        VAlign::Center,
                        false,
                    );
                    ry += row_h;
                }
            }
            y += card.h + 12.0;
        }
    }

    y
}

const CARVED_SAVE_CAUTION_ROW_H: f32 = 40.0;
// Formatting ceiling for the embedded report sample, not a visible-byte count.
const RECOVERY_PREVIEW_SAMPLE_BYTES: usize = 160;

// Test-only legacy projection switch and actual invocation/output-row counts.
// No runtime switch, report cache, or production telemetry is introduced.
#[cfg(test)]
std::thread_local! {
    static RECOVERY_PROJECTION_PROBE: std::cell::Cell<Option<(bool, usize, usize)>> =
        const { std::cell::Cell::new(None) };
}

fn build_undelete_tab(b: &mut Builder<'_>, state: &AppState, x: f32, mut y: f32, w: f32) -> f32 {
    let p = b.p;
    y = build_page_header(
        b,
        x,
        y,
        w,
        "استعادة المحذوف",
        "بلاش تكتب على قرص المصدر. احفظ نسخة على قرص تاني.",
        None,
    );

    // 3 Disk Drill Pro sub-tabs
    let subbar = Rect::new(x, y, w, 46.0);
    b.card(subbar);
    let gap = 6.0;
    let btn_w = (w - 20.0 - gap * 2.0) / 3.0;
    for (idx, sub) in UndeleteSubTab::ALL.iter().enumerate() {
        let bx = subbar.right() - 10.0 - (idx as f32 + 1.0) * btn_w - (idx as f32) * gap;
        let brect = Rect::new(bx, subbar.y + 6.0, btn_w, 34.0);
        let active = state.undelete_subtab == *sub;
        b.button(
            brect,
            if *sub == UndeleteSubTab::Recovery {
                "استعادة الملفات"
            } else {
                sub.label_ar()
            },
            if active { p.accent } else { p.ghost_bg },
            if active {
                p.accent_hover
            } else {
                p.ghost_hover
            },
            if active { Color::WHITE } else { p.ink },
            if active { None } else { Some(p.border) },
            true,
            UiAction::SetUndeleteSubTab(*sub),
        );
    }
    y += 58.0;

    if state.undelete_subtab == UndeleteSubTab::DiskHealth {
        if let Some(ref status) = state.disk_health_status {
            b.status_banner(Rect::new(x, y, w, 42.0), status);
            y += 54.0;
        }
        let bar = Rect::new(x, y, w, 58.0);
        b.card(bar);
        b.text(
            "مؤشرات S.M.A.R.T. للأقراص اللي أمكن قراءتها. غياب التحذير مش ضمان.",
            Rect::new(bar.x + 160.0, bar.y, (bar.w - 176.0).max(120.0), bar.h),
            12.5,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.button(
            Rect::new(bar.x + 14.0, bar.y + 12.0, 136.0, 34.0),
            if matches!(state.undelete_activity, Some(UndeleteActivity::DiskHealth)) {
                "جارٍ الفحص..."
            } else {
                "فحص S.M.A.R.T."
            },
            p.accent,
            p.accent_hover,
            Color::WHITE,
            None,
            !state.undelete_busy(),
            UiAction::RefreshDiskHealth,
        );
        y += 70.0;

        let count = state.disk_health.len();
        let row_h = 68.0;
        let card = Rect::new(
            x,
            y,
            w,
            if count == 0 {
                96.0
            } else {
                count as f32 * row_h
            },
        );
        b.card(card);
        if count == 0 {
            b.text(
                if state.disk_health_loaded {
                    "مفيش قراءات أقراص للعرض."
                } else {
                    "مفيش قراءة معروضة لسه."
                },
                Rect::new(card.x + 20.0, card.y + 34.0, card.w - 40.0, 28.0),
                13.0,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Center,
                VAlign::Center,
                false,
            );
        } else {
            let mut ry = card.y;
            for (i, d) in state.disk_health.iter().enumerate() {
                if i > 0 {
                    b.hairline(card.x + 14.0, card.right() - 14.0, ry);
                }
                let badge = Rect::new(card.x + 14.0, ry + 18.0, 210.0, 30.0);
                let (bg, fg, label, detail) = match d.status {
                    DiskHealthStatus::Unavailable => (
                        p.card_alt,
                        p.muted,
                        "القراءة مش متاحة",
                        "حالة القرص مش مؤكّدة.",
                    ),
                    DiskHealthStatus::NoWarning => (
                        p.card_alt,
                        p.ink,
                        "مفيش تحذير ظاهر",
                        "النتيجة تخص القراءة دي بس.",
                    ),
                    DiskHealthStatus::Warning => (
                        p.danger_bg,
                        p.danger_fg,
                        "ظهر تحذير",
                        "احفظ نسخة من بياناتك المهمة.",
                    ),
                };
                b.fill_rounded(badge, 8.0, bg);
                b.text(
                    label,
                    badge,
                    11.5,
                    TextWeight::SemiBold,
                    fg,
                    true,
                    TextAlign::Center,
                    VAlign::Center,
                    false,
                );
                let nx = card.x + 236.0;
                let nw = (card.right() - 16.0 - nx).max(100.0);
                b.text(
                    format!(
                        "{}  •  {}",
                        d.model,
                        if d.size_bytes > 0 {
                            format_bytes_human(d.size_bytes)
                        } else {
                            d.device_path.clone()
                        }
                    ),
                    Rect::new(nx, ry + 10.0, nw, 24.0),
                    13.0,
                    TextWeight::SemiBold,
                    p.ink,
                    false,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                b.text(
                    detail,
                    Rect::new(nx, ry + 36.0, nw, 20.0),
                    11.5,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                ry += row_h;
            }
        }
        return y + card.h + 12.0;
    }

    if state.undelete_subtab == UndeleteSubTab::Protection {
        if let Some(notice) = &state.protection_notice {
            use crate::state::ProtectionNoticeDetail;

            b.status_banner(Rect::new(x, y, w, 42.0), &notice.status);
            y += 54.0;
            match &notice.detail {
                Some(ProtectionNoticeDetail::ImageOutput(path)) => {
                    y = build_recovery_receipt_detail(
                        b,
                        x,
                        y,
                        w,
                        "مسار ملف الصورة",
                        &path.to_string_lossy(),
                        false,
                    );
                }
                Some(ProtectionNoticeDetail::ImageError(detail)) => {
                    y = build_recovery_receipt_detail(
                        b,
                        x,
                        y,
                        w,
                        "سبب تعذّر إنشاء الصورة",
                        detail,
                        true,
                    );
                }
                None => {}
            }
        }
        let compact = w <= 640.0 - SIDEBAR_WIDTH - CONTENT_PAD_X * 2.0;
        let vault_path = format!(r"{}\recovery_vault", state.storage_root_display);
        // On the narrowest client, place the limit below each original button
        // instead of squeezing three lines into the 130-DIP side column.
        let caption_rect = |card: Rect, compact_top: f32, wide_height: f32| {
            if compact {
                Rect::new(
                    card.x + 16.0,
                    card.y + compact_top,
                    card.w - 32.0,
                    card.h - compact_top - 1.0,
                )
            } else {
                Rect::new(
                    card.x + 206.0,
                    card.y + 44.0,
                    (card.w - 222.0).max(120.0),
                    wide_height,
                )
            }
        };
        // Card 1: Recovery Vault. Reserve a separate line for the automatic source scope.
        let c1 = Rect::new(x, y, w, 126.0);
        b.card(c1);
        b.text(
            "الخزنة: نسخة محدودة",
            Rect::new(c1.x + 206.0, c1.y + 14.0, (c1.w - 222.0).max(120.0), 26.0),
            14.0,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            "حد 16 ميبيبايت للملف. مش ضمان للاستعادة.",
            if compact {
                Rect::new(c1.x + 16.0, c1.y + 76.0, c1.w - 32.0, 31.0)
            } else {
                caption_rect(c1, 76.0, 42.0)
            },
            12.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Top,
            true,
        );
        if !compact {
            b.text(
                vault_path.as_str(),
                Rect::new(c1.x + 16.0, c1.y + 88.0, c1.w - 32.0, 18.0),
                11.5,
                TextWeight::Regular,
                p.muted,
                false,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
        }
        b.button(
            Rect::new(c1.x + 16.0, c1.y + 34.0, 176.0, 40.0),
            if matches!(
                state.undelete_activity,
                Some(UndeleteActivity::VaultSnapshot)
            ) {
                "جارٍ النسخ..."
            } else {
                "انسخ ملفات للخزنة"
            },
            p.success_btn,
            Color::rgb(12, 102, 52),
            Color::WHITE,
            None,
            !state.undelete_busy(),
            UiAction::RunVaultSnapshot,
        );
        b.text(
            "المستندات وسطح المكتب والصور، بتحديد تلقائي.",
            Rect::new(c1.x + 16.0, c1.y + 108.0, c1.w - 32.0, 16.0),
            11.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        y += c1.h + 14.0;

        // Card 2: Byte-to-Byte Backup
        let c2 = Rect::new(x, y, w, 114.0);
        b.card(c2);
        b.text(
            "صورة خام جزئية",
            Rect::new(c2.x + 206.0, c2.y + 14.0, (c2.w - 222.0).max(120.0), 26.0),
            14.0,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            "أول 512 ميبيبايت كحد أقصى. الحرف مش دليل على قرص مختلف.",
            caption_rect(c2, 78.0, 48.0),
            12.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Top,
            true,
        );
        if compact {
            for (dy, label) in [
                (42.0, format!("المصدر {}:", state.undelete_source_drive)),
                (
                    59.0,
                    format!("حرف الحفظ المطلوب {}:", state.appmove_target_drive),
                ),
            ] {
                b.text(
                    label,
                    Rect::new(c2.x + 206.0, c2.y + dy, c2.w - 222.0, 16.0),
                    11.5,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
            }
        } else {
            b.text(
                format!(
                    "المصدر {}: • حرف الحفظ المطلوب {}:",
                    state.undelete_source_drive, state.appmove_target_drive
                ),
                Rect::new(c2.x + 16.0, c2.y + 93.0, c2.w - 32.0, 20.0),
                11.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
        }
        let same_drv = state
            .undelete_source_drive
            .eq_ignore_ascii_case(&state.appmove_target_drive);
        b.button(
            Rect::new(c2.x + 16.0, c2.y + 36.0, 176.0, 40.0),
            if matches!(
                state.undelete_activity,
                Some(UndeleteActivity::ByteBackup { .. })
            ) {
                "جارٍ النسخ..."
            } else {
                "إنشاء صورة خام .img"
            },
            p.accent,
            p.accent_hover,
            Color::WHITE,
            None,
            !state.undelete_busy() && !same_drv,
            UiAction::RunByteBackup,
        );
        let end = y + c2.h + 12.0;
        if compact {
            // Keep the original vault button and the next action at exactly
            // their wide-layout coordinates; this footer has no action.
            let footer = Rect::new(x, end, w, 48.0);
            b.card(footer);
            b.text(
                "مجلد الخزنة",
                Rect::new(x + 16.0, footer.y + 3.0, w - 32.0, 16.0),
                11.5,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            b.text(
                vault_path,
                Rect::new(x + 16.0, footer.y + 21.0, w - 32.0, 25.0),
                11.5,
                TextWeight::Regular,
                p.muted,
                false,
                TextAlign::Right,
                VAlign::Top,
                true,
            );
            return footer.bottom() + 12.0;
        }
        return end;
    }

    let dest_check = validate_recovery_destination(
        &state.undelete_source_drive,
        Path::new(&state.undelete_dest_dir),
    );

    // Step 1 is read-only. Keep scan actions on their own row at every width.
    let pad = 16.0;
    let source_y = 66.0;
    let letters: Vec<String> = if state.drives.is_empty() {
        vec!["C".into(), "D".into(), "G".into()]
    } else {
        state.drives.iter().map(|d| d.letter.clone()).collect()
    };
    let columns = ((w - pad * 2.0 + 6.0) / 50.0).floor().max(1.0) as usize;
    let source_rows = letters.len().div_ceil(columns);
    let admin_h = if !state.is_elevated { 46.0 } else { 0.0 };
    let ctrl_h = source_y + 51.0 + source_rows as f32 * 38.0 + admin_h;
    let ctrl_rect = Rect::new(x, y, w, ctrl_h);
    b.card(ctrl_rect);
    b.text(
        "١. افحص القرص للقراءة فقط",
        Rect::new(x + pad, y + 7.0, w - pad * 2.0, 24.0),
        13.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );

    b.text(
        "فحص أعمق: استرجاع ملفات بعد الفورمات مش مدعوم.",
        Rect::new(x + pad, y + 34.0, w - pad * 2.0, 28.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        true,
    );
    for (idx, letter) in letters.iter().enumerate() {
        let dx = ctrl_rect.right() - pad - 44.0 - (idx % columns) as f32 * 50.0;
        let cy = y + source_y + (idx / columns) as f32 * 38.0;
        let active = state.undelete_source_drive.eq_ignore_ascii_case(letter);
        let pill = Rect::new(dx, cy, 44.0, 32.0);
        let act = UiAction::SelectUndeleteSource(letter.clone());
        let bg = if active {
            p.accent
        } else if b.is_hovered(&act) {
            p.ghost_hover
        } else {
            p.ghost_bg
        };
        b.fill_rounded(pill, 8.0, bg);
        b.text(
            format!("{letter}:"),
            pill,
            12.5,
            TextWeight::SemiBold,
            if active { Color::WHITE } else { p.ink },
            false,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
        b.push_hit(pill, act);
    }

    let mut cy = y + source_y + source_rows as f32 * 38.0;
    if !state.is_elevated {
        let arect = Rect::new(ctrl_rect.x + pad, cy, ctrl_rect.w - pad * 2.0, 38.0);
        b.fill_rounded(arect, 8.0, p.warning_bg);
        b.text(
            "فحص الملفات المحذوفة يحتاج صلاحية المسؤول.",
            Rect::new(
                arect.x + 132.0,
                arect.y,
                (arect.w - 144.0).max(80.0),
                arect.h,
            ),
            12.0,
            TextWeight::SemiBold,
            p.warning_fg,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.button(
            Rect::new(arect.x + 8.0, arect.y + 5.0, 114.0, 28.0),
            "تشغيل كمسؤول",
            p.warning_fg,
            Color::rgb(130, 74, 0),
            Color::WHITE,
            None,
            true,
            UiAction::ElevateAdmin,
        );
        cy += 46.0;
    }

    let scan_w = ((w - pad * 2.0 - 10.0) / 2.0).min(148.0);
    let scan_x = ctrl_rect.right() - pad - scan_w;
    b.button(
        Rect::new(scan_x, cy + 4.0, scan_w, 38.0),
        "فحص سريع",
        p.accent,
        p.accent_hover,
        Color::WHITE,
        None,
        !state.undelete_busy(),
        UiAction::RunUndeleteQuick,
    );
    b.button(
        Rect::new(scan_x - 10.0 - scan_w, cy + 4.0, scan_w, 38.0),
        "فحص أعمق",
        p.ghost_bg,
        p.ghost_hover,
        p.ink,
        Some(p.border),
        !state.undelete_busy(),
        UiAction::RunUndeleteDeep,
    );
    y += ctrl_h + 14.0;

    let recovery_pending = match state.undelete_activity.as_ref() {
        Some(UndeleteActivity::Scan { source_drive }) => Some((
            "طلب فحص القرص للقراءة فقط قيد المعالجة",
            format!("{source_drive}:"),
            None,
        )),
        Some(UndeleteActivity::Save {
            destination,
            selected_source_letter,
        }) => Some((
            "طلب حفظ الملفات المختارة قيد المعالجة",
            path_display(&destination.to_string_lossy()),
            Some(*selected_source_letter),
        )),
        _ => None,
    };
    // Typed pending Scan/Save displays only the frozen request. The held
    // report is not rendered, so do not traverse or allocate its projection.
    let collect_projection = recovery_pending.is_none();
    #[cfg(test)]
    let collect_projection = collect_projection
        || RECOVERY_PROJECTION_PROBE.with(|probe| probe.get().is_some_and(|(legacy, _, _)| legacy));
    let visible_files: Vec<_> = if collect_projection {
        let entries: Vec<_> = state.visible_undelete_entries().collect();
        #[cfg(test)]
        RECOVERY_PROJECTION_PROBE.with(|probe| {
            if let Some((legacy, calls, rows)) = probe.get() {
                probe.set(Some((legacy, calls + 1, rows + entries.len())));
            }
        });
        entries
    } else {
        Vec::new()
    };
    let files_count = visible_files.len();
    let sel_count = visible_files
        .iter()
        .filter(|file| state.selected_undelete_ids.contains(&file.id))
        .count();
    let show_carved_save_caution = !state.undelete_busy()
        && visible_files.iter().any(|file| {
            state.selected_undelete_ids.contains(&file.id)
                && matches!(
                    &file.payload,
                    fadda_undelete::PayloadLocation::CarvedSpan { .. }
                )
        });
    let scoped_report = state.scoped_undelete_report();
    // A bound save failure did not invalidate the current scan report. Keep
    // its coverage disclosures, but not for an unbound/new-scan Error or busy view.
    let report_disclosures_current = !state.undelete_busy()
        && (!state
            .undelete_status
            .as_ref()
            .is_some_and(|status| status.tone == StatusTone::Error)
            || state.visible_recovery_save_details().is_some());
    if let Some(ref status) = state.undelete_status {
        if let Some(details) = state.visible_recovery_save_details() {
            let summary_h = (status.text.lines().count() as f32 * 18.0 + 8.0).max(42.0);
            b.status_banner(Rect::new(x, y, w, summary_h), status);
            y += summary_h + 10.0;
            let source_row = Rect::new(x, y, w, 36.0);
            b.card(source_row);
            build_recovery_save_source_row(
                b,
                source_row.x + 14.0,
                source_row.y + 6.0,
                source_row.w - 28.0,
                details.selected_source_letter,
            );
            y += source_row.h + 10.0;
            if let Some(ref error) = details.first_error {
                y = build_recovery_receipt_detail(b, x, y, w, "سبب تعذّر الحفظ", error, true);
            }
            if let Some(ref name) = details.single_saved_name {
                y = build_recovery_receipt_detail(b, x, y, w, "اسم النسخة المحفوظة", name, false);
            }
            if let Some(ref destination) = details.destination {
                y = build_recovery_receipt_detail(
                    b,
                    x,
                    y,
                    w,
                    "المجلد اللي اخترته للحفظ",
                    &destination.to_string_lossy(),
                    false,
                );
            }
        } else if status.tone == StatusTone::Error
            && scoped_report.is_none()
            && !state.undelete_busy()
        {
            let summary = StatusBanner {
                tone: StatusTone::Error,
                text: "نتائج الفحص مش متاحة.".into(),
            };
            b.status_banner(Rect::new(x, y, w, 42.0), &summary);
            y += 54.0;
            y = build_recovery_receipt_detail(
                b,
                x,
                y,
                w,
                "سبب تعذّر عرض النتائج",
                &status.text,
                true,
            );
        } else {
            b.status_banner(Rect::new(x, y, w, 42.0), status);
            y += 54.0;
        }
    }

    // Show the producer's scope verbatim for every current idle result, even
    // when no file is visible. QuickMft is also used by the FAT first-root
    // fallback, so neither the scan enum nor a row count proves full coverage.
    if let Some(report) = scoped_report
        .filter(|report| report_disclosures_current && !report.scope_note_ar.trim().is_empty())
    {
        y = build_recovery_receipt_detail(b, x, y, w, "نطاق الفحص", &report.scope_note_ar, true);
    }

    // Category filter bar. The current selection is scoped to the same
    // capped projection as the rows and save controls, never the report total.
    if scoped_report.is_some() {
        let scope_h = if report_disclosures_current {
            40.0
        } else {
            20.0
        };
        let fbar = Rect::new(x, y, w, 44.0 + scope_h);
        b.card(fbar);
        if report_disclosures_current {
            let ratio = Rect::new(fbar.x + 12.0, fbar.y + 3.0, 84.0, 18.0);
            b.text(
                format!("{sel_count}/{files_count}"),
                ratio,
                11.5,
                TextWeight::SemiBold,
                p.ink,
                false,
                TextAlign::Left,
                VAlign::Center,
                false,
            );
            b.text(
                "المحدد من المعروض فقط",
                Rect::new(
                    ratio.right() + 8.0,
                    ratio.y,
                    fbar.right() - 12.0 - ratio.right() - 8.0,
                    ratio.h,
                ),
                11.5,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
        }
        // Changing, not reselecting, a category clears checked IDs and
        // the local evidence card through the existing state transition.
        b.text(
            "تغيير التصنيف يلغي التحديد والمعاينة.",
            Rect::new(
                fbar.x + 12.0,
                fbar.y
                    + if report_disclosures_current {
                        23.0
                    } else {
                        3.0
                    },
                fbar.w - 24.0,
                18.0,
            ),
            11.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        let mut fx = fbar.right() - 12.0;
        let fw =
            ((fbar.w - 24.0 - 6.0 * (UndeleteCategoryFilter::ALL.len().saturating_sub(1)) as f32)
                / UndeleteCategoryFilter::ALL.len() as f32)
                .min(86.0);
        for fcat in UndeleteCategoryFilter::ALL {
            fx -= fw;
            let active = state.undelete_filter == fcat;
            b.button(
                Rect::new(fx, fbar.y + scope_h + 7.0, fw, 30.0),
                fcat.label_ar(),
                if active { p.accent } else { p.ghost_bg },
                if active {
                    p.accent_hover
                } else {
                    p.ghost_hover
                },
                if active { Color::WHITE } else { p.ink },
                if active { None } else { Some(p.border) },
                true,
                UiAction::SetUndeleteFilter(fcat),
            );
            fx -= 6.0;
        }
        y += fbar.h + 10.0;
    }

    // Show evidence already carried in the scan result, never open the source file.
    let mut preview_close_target = None;
    if let Some(pid) = state
        .undelete_preview_id
        .as_ref()
        .filter(|_| !state.undelete_busy())
    {
        if let Some((index, entry)) = visible_files
            .iter()
            .enumerate()
            .find(|(_, file)| &file.id == pid)
        {
            let pcard = Rect::new(x, y, w, 254.0);
            b.recovery_preview_card = Some(pcard);
            b.card(pcard);
            let recorded_text = state.recovery_recorded_text_for_entry(entry);
            let reading = recorded_text.is_some_and(|binding| binding.current_page().is_some());
            let title_left = if recorded_text.is_some() { 194.0 } else { 96.0 };
            b.text(
                if reading {
                    "المسار المسجّل"
                } else {
                    "معاينة دليل الفحص"
                },
                Rect::new(
                    pcard.x + title_left,
                    pcard.y + 8.0,
                    (pcard.w - title_left - 16.0).max(120.0),
                    22.0,
                ),
                12.5,
                TextWeight::SemiBold,
                p.accent,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            let close_rect = Rect::new(pcard.x + 12.0, pcard.y + 6.0, 74.0, 26.0);
            let close_action = UiAction::ToggleUndeletePreview(entry.id.clone());
            b.button(
                close_rect,
                "إغلاق",
                p.ghost_bg,
                p.ghost_hover,
                p.ink,
                Some(p.border),
                true,
                close_action.clone(),
            );
            preview_close_target = Some(RecoveryPreviewTarget {
                hit: HitRegion {
                    rect: close_rect,
                    action: close_action,
                },
                evidence: pcard,
                close: true,
            });
            if let Some(binding) = recorded_text {
                let command = if reading {
                    RecoveryTextCommand::Back
                } else {
                    RecoveryTextCommand::Open
                };
                let action = binding.action(command);
                b.button(
                    Rect::new(pcard.x + 94.0, pcard.y + 6.0, 90.0, 26.0),
                    if reading {
                        "رجوع"
                    } else {
                        "عرض المسار"
                    },
                    p.ghost_bg,
                    p.ghost_hover,
                    p.ink,
                    Some(p.border),
                    binding.can_action(&action),
                    UiAction::RecoveryRecordedText(action),
                );
            }
            b.text(
                &entry.name,
                Rect::new(pcard.x + 14.0, pcard.y + 34.0, pcard.w - 28.0, 20.0),
                11.5,
                TextWeight::SemiBold,
                p.ink,
                false,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
            if let Some(binding) = recorded_text.filter(|binding| binding.current_page().is_some())
            {
                build_recovery_recorded_text_page(b, binding, pcard);
            } else {
                let raw_path = entry.original_path.as_deref();
                let recorded_path = raw_path.filter(|path| !path.trim().is_empty());
                b.text(
                    if recorded_path.is_some() {
                        "المسار المسجّل"
                    } else {
                        "المسار الأصلي غير معروف"
                    },
                    Rect::new(pcard.x + 14.0, pcard.y + 55.0, pcard.w - 28.0, 16.0),
                    11.5,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                let unavailable = match recorded_path {
                    Some(path) if path.len() > RECORDED_TEXT_BYTE_BUDGET => {
                        Some("النص أطول من حد العرض الكامل.")
                    }
                    None if raw_path.is_some() => Some("النص المسجّل فارغ."),
                    _ => None,
                };
                let value = Rect::new(pcard.x + 14.0, pcard.y + 72.0, pcard.w - 28.0, 18.0);
                if let Some(reason) = unavailable {
                    b.text(
                        reason,
                        value,
                        11.5,
                        TextWeight::Regular,
                        p.muted,
                        true,
                        TextAlign::Right,
                        VAlign::Center,
                        false,
                    );
                } else if let Some(path) = recorded_path {
                    b.text(
                        recorded_path_summary(path),
                        value,
                        11.5,
                        TextWeight::Regular,
                        p.ink,
                        false,
                        TextAlign::Left,
                        VAlign::Center,
                        false,
                    );
                }
                // Identify this existing visible row without touching its selection or payload.
                // The ordinal describes the capped projection, never the full scan.
                let identity = Rect::new(pcard.x + 10.0, pcard.y + 92.0, pcard.w - 20.0, 58.0);
                b.fill_rounded(identity, 7.0, p.card_alt);
                let value_w = (identity.w - 26.0) / 2.0;
                let value_x = identity.x + 8.0;
                let label_x = value_x + value_w + 10.0;
                for (offset, label, value) in [
                    (
                        0.0,
                        "الموضع ضمن المعروض",
                        format!("{}/{}", index + 1, files_count),
                    ),
                    (18.0, "الحجم المسجّل (بايت)", entry.size_bytes.to_string()),
                ] {
                    let iy = identity.y + 2.0 + offset;
                    b.text(
                        label,
                        Rect::new(label_x, iy, value_w, 18.0),
                        11.5,
                        TextWeight::Regular,
                        p.ink,
                        true,
                        TextAlign::Right,
                        VAlign::Center,
                        false,
                    );
                    b.text(
                        value,
                        Rect::new(value_x, iy, value_w, 18.0),
                        11.5,
                        TextWeight::SemiBold,
                        p.ink,
                        false,
                        TextAlign::Left,
                        VAlign::Center,
                        false,
                    );
                }
                b.text(
                    if state.selected_undelete_ids.contains(&entry.id) {
                        "ضمن الاختيار الحالي"
                    } else {
                        "مش ضمن الاختيار الحالي"
                    },
                    Rect::new(value_x, identity.y + 38.0, identity.w - 16.0, 18.0),
                    11.5,
                    TextWeight::Regular,
                    p.ink,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                let mut body = Rect::new(pcard.x + 14.0, pcard.y + 154.0, pcard.w - 28.0, 92.0);
                let (preview_text, rtl) = match &entry.payload {
                    fadda_undelete::PayloadLocation::Resident(bytes) if bytes.is_empty() => {
                        ("مفيش عيّنة بايتات للعرض.".into(), true)
                    }
                    fadda_undelete::PayloadLocation::Resident(bytes) => {
                        let caption = Rect::new(body.x, body.y, body.w, 24.0);
                        b.text(
                            format!("عيّنة حتى {RECOVERY_PREVIEW_SAMPLE_BYTES} بايت؛ من غير مقارنة بالأصل."),
                            caption,
                            11.5,
                            TextWeight::Regular,
                            p.muted,
                            true,
                            TextAlign::Right,
                            VAlign::Center,
                            true,
                        );
                        body.y += caption.h;
                        body.h -= caption.h;
                        // Same byte limit as the pre-existing summary.
                        (
                            fadda_undelete::format_hex_preview(
                                bytes,
                                RECOVERY_PREVIEW_SAMPLE_BYTES,
                            ),
                            false,
                        )
                    }
                    _ => (fadda_undelete::preview_entry_summary(entry), false),
                };
                b.text(
                    preview_text,
                    body,
                    10.5,
                    TextWeight::Regular,
                    p.ink,
                    rtl,
                    if rtl {
                        TextAlign::Right
                    } else {
                        TextAlign::Left
                    },
                    VAlign::Top,
                    true,
                );
            }
            y += pcard.h + 12.0;
        }
    }

    // Results card
    let header_h = 58.0;
    // The old report may remain while an accepted scan/save is pending.
    // Its disabled destination/selection panel is not the frozen request.
    // Only show the existing pending body in those two typed activities.
    let save_h = if scoped_report.is_some() && recovery_pending.is_none() {
        let warnings =
            usize::from(dest_check.is_err()) + usize::from(state.undelete_picker_notice.is_some());
        124.0
            + 32.0 * warnings as f32
            + if show_carved_save_caution {
                CARVED_SAVE_CAUTION_ROW_H
            } else {
                0.0
            }
    } else {
        0.0
    };
    let row_h = if w < 480.0 { 78.0 } else { 58.0 };
    let compact_pending = w < 480.0 && recovery_pending.is_some();
    let save_source_h = if recovery_pending
        .as_ref()
        .is_some_and(|(_, _, save_source)| save_source.is_some())
    {
        28.0
    } else {
        0.0
    };
    let body_h = if compact_pending {
        // Separate wrapping runs keep the queued operation and its frozen scope legible.
        152.0 + save_source_h
    } else if recovery_pending.is_some() || files_count == 0 {
        118.0 + save_source_h
    } else {
        files_count as f32 * row_h
    };
    let res_rect = Rect::new(x, y, w, header_h + save_h + body_h);
    b.card(res_rect);

    b.text(
        "٢. اختار من نتائج الفحص",
        Rect::new(
            res_rect.x + 140.0,
            res_rect.y + 4.0,
            res_rect.w - 158.0,
            24.0,
        ),
        13.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    if scoped_report.is_some() && recovery_pending.is_none() {
        let count_label = if files_count == UNDELETE_VISIBLE_CAP {
            format!("للمراجعة: {files_count} (حد العرض)")
        } else {
            format!("للمراجعة: {files_count}")
        };
        b.text(
            count_label,
            Rect::new(
                res_rect.x + 140.0,
                res_rect.y + 28.0,
                res_rect.w - 158.0,
                24.0,
            ),
            11.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
    }
    if files_count > 0 && recovery_pending.is_none() {
        let all_selected = sel_count == files_count;
        b.button(
            Rect::new(res_rect.x + 14.0, res_rect.y + 8.0, 114.0, 30.0),
            if all_selected {
                "إلغاء التحديد"
            } else {
                "حدد المعروض"
            },
            p.ghost_bg,
            p.ghost_hover,
            p.ink,
            Some(p.border),
            !state.undelete_busy(),
            UiAction::ToggleUndeleteSelectAll,
        );
    }
    b.hairline(res_rect.x, res_rect.right(), res_rect.y + header_h);

    let controls_y = res_rect.y + header_h;
    if save_h > 0.0 {
        build_undelete_save_choices(
            b,
            state,
            Rect::new(x + 14.0, controls_y + 8.0, w - 28.0, save_h - 16.0),
            sel_count,
            show_carved_save_caution,
            dest_check.as_ref().err().map(String::as_str),
        );
    }

    let mut ry = controls_y + save_h;
    if let Some((label, scope, save_source)) = recovery_pending {
        b.cmds.push(DrawCmd::Icon {
            kind: IconKind::Spinner(state.anim_tick),
            rect: Rect::new(res_rect.x + res_rect.w * 0.5 - 14.0, ry + 26.0, 28.0, 28.0),
            color: p.accent,
        });
        let details_x = res_rect.x + 20.0;
        let details_w = res_rect.w - 40.0;
        let label_h = if compact_pending { 33.0 } else { 24.0 };
        let scope_h = if compact_pending { 46.0 } else { 22.0 };
        let label_rect = Rect::new(details_x, ry + 64.0, details_w, label_h);
        let scope_rect = Rect::new(details_x, label_rect.bottom() + 1.0, details_w, scope_h);
        b.text(
            label,
            label_rect,
            13.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Center,
            VAlign::Center,
            compact_pending,
        );
        b.text(
            scope,
            scope_rect,
            12.0,
            TextWeight::Regular,
            p.ink,
            false,
            TextAlign::Center,
            if compact_pending {
                VAlign::Top
            } else {
                VAlign::Center
            },
            compact_pending,
        );
        if let Some(selected_source_letter) = save_source {
            build_recovery_save_source_row(
                b,
                details_x,
                scope_rect.bottom() + 2.0,
                details_w,
                selected_source_letter,
            );
        }
    } else if let Some(report) = scoped_report {
        if visible_files.is_empty() {
            let message = if state.undelete_filter != UndeleteCategoryFilter::All
                && state
                    .undelete_entries_for_filter(UndeleteCategoryFilter::All)
                    .next()
                    .is_some()
            {
                "مفيش نتائج للتصنيف ده. جرّب «الكل»."
            } else if !report.files.is_empty()
                || report.recoverable_count > 0
                || report.partial_count > 0
                || report.unrecoverable_count > 0
            {
                // The worker may have removed nonselectable files, but kept their counts.
                "الفحص لقى نتائج، بس مفيش عناصر متاحة للمراجعة."
            } else if report.scan_source == ScanSource::DeepCarve
                || report.records_or_clusters_scanned == 0
            {
                // An empty bounded Deep result does not prove scan completeness.
                "مفيش نتائج معروضة. اكتمال الفحص مش مؤكّد."
            } else {
                "الفحص ده ما لقاش نتائج للعرض."
            };
            b.text(
                message,
                Rect::new(res_rect.x + 20.0, ry + 37.0, res_rect.w - 40.0, 38.0),
                13.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Center,
                VAlign::Center,
                true,
            );
        } else {
            for (idx, file) in visible_files.iter().enumerate() {
                if idx > 0 {
                    b.hairline(res_rect.x + 16.0, res_rect.right() - 16.0, ry);
                }
                let row_rect = Rect::new(res_rect.x + 2.0, ry, res_rect.w - 4.0, row_h);
                let compact = w < 480.0;
                let checked = state.selected_undelete_ids.contains(&file.id);
                let act = UiAction::ToggleUndeleteSelect(file.id.clone());

                if checked {
                    b.fill_rounded(
                        Rect::new(
                            row_rect.x + 4.0,
                            row_rect.y + 2.0,
                            row_rect.w - 8.0,
                            row_rect.h - 4.0,
                        ),
                        8.0,
                        p.accent_soft,
                    );
                } else if b.is_hovered(&act) {
                    b.fill_rounded(
                        Rect::new(
                            row_rect.x + 4.0,
                            row_rect.y + 2.0,
                            row_rect.w - 8.0,
                            row_rect.h - 4.0,
                        ),
                        8.0,
                        p.card_alt,
                    );
                }

                // Checkbox on right
                let cb = Rect::new(row_rect.right() - 36.0, ry + 19.0, 20.0, 20.0);
                b.fill_rounded(cb, 5.0, if checked { p.accent } else { p.card });
                b.stroke_rounded(cb, 5.0, 1.5, if checked { p.accent } else { p.border });
                if checked {
                    b.cmds.push(DrawCmd::Icon {
                        kind: IconKind::Check,
                        rect: Rect::new(cb.x + 3.0, cb.y + 3.0, 14.0, 14.0),
                        color: Color::WHITE,
                    });
                }

                // Row click hit area (registered before Preview button so Preview wins on click)
                b.push_hit(row_rect, act);

                // Preview button on far left. Record the unclipped origin, even
                // if the row will be off-screen after the evidence card appears.
                let opener = Rect::new(row_rect.x + 12.0, ry + 15.0, 58.0, 28.0);
                b.recovery_preview_openers.push((file.id.clone(), opener));
                let preview_open = !state.undelete_busy()
                    && state.undelete_preview_id.as_deref() == Some(file.id.as_str());
                let preview_action = UiAction::ToggleUndeletePreview(file.id.clone());
                b.button(
                    opener,
                    if preview_open {
                        "إغلاق"
                    } else {
                        "معاينة"
                    },
                    if preview_open { p.accent } else { p.ghost_bg },
                    if preview_open {
                        p.accent_hover
                    } else {
                        p.ghost_hover
                    },
                    if preview_open { Color::WHITE } else { p.accent },
                    if preview_open { None } else { Some(p.border) },
                    true,
                    preview_action.clone(),
                );
                if !state.undelete_busy() {
                    let target = if preview_open {
                        preview_close_target
                            .take()
                            .filter(|target| target.hit.action == preview_action)
                    } else {
                        Some(RecoveryPreviewTarget {
                            hit: HitRegion {
                                rect: opener,
                                action: preview_action,
                            },
                            evidence: row_rect,
                            close: false,
                        })
                    };
                    if let Some(target) = target {
                        b.recovery_preview_targets.push(target);
                    }
                }

                // Size next to Preview
                let size_box = if compact {
                    Rect::new(row_rect.x + 12.0, ry + 51.0, 76.0, 24.0)
                } else {
                    Rect::new(row_rect.x + 76.0, ry, 76.0, row_h)
                };
                b.text(
                    format_bytes_human(file.size_bytes),
                    size_box,
                    12.5,
                    TextWeight::SemiBold,
                    p.ink,
                    false,
                    TextAlign::Left,
                    VAlign::Center,
                    false,
                );

                // Recoverability pill next to size
                let (rbg, rfg, rlbl) = match file.recoverability {
                    Recoverability::Recoverable if file.scan_source == ScanSource::DeepCarve => {
                        (p.card_alt, p.muted, "مقطع غير مؤكّد")
                    }
                    Recoverability::Recoverable => (p.card_alt, p.muted, "استرجاع محتمل"),
                    // The same classification includes entries with no allocation evidence.
                    Recoverability::PartiallyOverwritten => {
                        (p.warning_bg, p.warning_fg, "غير مؤكد")
                    }
                    Recoverability::Unrecoverable => (p.danger_bg, p.danger_fg, "غير قابل"),
                };
                let evidence_box = if compact {
                    Rect::new(row_rect.x + 94.0, ry + 51.0, 104.0, 24.0)
                } else {
                    Rect::new(row_rect.x + 156.0, ry + 17.0, 104.0, 24.0)
                };
                b.badge(evidence_box, rlbl, rbg, rfg, true);

                // Filename & original path
                let fx = row_rect.x + if compact { 80.0 } else { 268.0 };
                let fw = (cb.x - 12.0 - fx).max(0.0);
                b.text(
                    &file.name,
                    Rect::new(fx, ry + 8.0, fw, 22.0),
                    13.0,
                    TextWeight::SemiBold,
                    p.ink,
                    false,
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                let orig = file
                    .original_path
                    .as_deref()
                    .map(recorded_path_summary)
                    .unwrap_or_else(|| file.note_ar.clone());
                b.text(
                    orig,
                    Rect::new(fx, ry + 32.0, fw, 18.0),
                    11.0,
                    TextWeight::Regular,
                    p.muted,
                    file.original_path.is_none(),
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );

                ry += row_h;
            }
        }
    } else {
        if !state.undelete_busy() && state.undelete_status.is_none() {
            b.text(
                "هل الملف لسه في سلة المحذوفات أو نسخة سابقة؟ راجعهم الأول.",
                Rect::new(res_rect.x + 20.0, ry + 5.0, res_rect.w - 40.0, 35.0),
                12.0,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Center,
                VAlign::Center,
                true,
            );
        }
        b.text(
            if state
                .undelete_status
                .as_ref()
                .is_some_and(|status| status.tone == StatusTone::Error)
            {
                "نتائج الفحص مش متاحة للعرض."
            } else {
                "اختار قرص واضغط «فحص سريع» لعرض النتائج."
            },
            Rect::new(res_rect.x + 20.0, ry + 42.0, res_rect.w - 40.0, 28.0),
            13.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Center,
            VAlign::Center,
            false,
        );
    }

    // Keep the worker's aggregate separate from the actionable projection.
    // This is a report count across all categories, not a count of distinct
    // candidate rows or proof of current on-disk bytes. No row, preview opener
    // or hit target is constructed for these outcomes.
    let mut next_y = y + res_rect.h + 12.0;
    if let Some(report) =
        scoped_report.filter(|report| report_disclosures_current && report.unrecoverable_count > 0)
    {
        let card = Rect::new(x, next_y, w, 94.0);
        b.card(card);
        b.text(
            format!(
                "حسب التقرير: {} نتيجة غير متاحة للحفظ",
                report.unrecoverable_count
            ),
            Rect::new(card.x + 14.0, card.y + 8.0, card.w - 28.0, 36.0),
            13.0,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            true,
        );
        b.text(
            "العدد لكل التصنيفات. النتائج دي من غير معاينة أو اختيار.",
            Rect::new(card.x + 14.0, card.y + 48.0, card.w - 28.0, 38.0),
            12.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            true,
        );
        next_y += card.h + 12.0;
    }
    next_y
}

// A local alternate view inside the existing preview card, never a taller
// stacked reader. The original preview return anchor remains unchanged.
fn build_recovery_recorded_text_page(
    b: &mut Builder<'_>,
    binding: &RecoveryTextBinding,
    card: Rect,
) {
    let p = b.p;
    let x = card.x + 14.0;
    let w = card.w - 28.0;
    b.text(
        "نص مسجّل من التقرير، مش متحقق منه.",
        Rect::new(x, card.y + 55.0, w, 18.0),
        11.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "بعض العلامات ظاهرة بصيغة",
        Rect::new(x + 80.0, card.y + 73.0, w - 80.0, 18.0),
        11.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        r"\u{...}",
        Rect::new(x, card.y + 73.0, 72.0, 18.0),
        11.5,
        TextWeight::Regular,
        p.muted,
        false,
        TextAlign::Left,
        VAlign::Center,
        false,
    );
    let body = Rect::new(x, card.y + 113.0, w, 97.0);
    if let Some((page, count, text)) = binding.displayed_page() {
        b.text(
            "جزء من النص المسجّل",
            Rect::new(x + w / 2.0, card.y + 93.0, w / 2.0, 18.0),
            11.5,
            TextWeight::Regular,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        b.text(
            format!("{page}/{count}"),
            Rect::new(x, card.y + 93.0, w / 2.0, 18.0),
            11.5,
            TextWeight::SemiBold,
            p.ink,
            false,
            TextAlign::Left,
            VAlign::Center,
            false,
        );
        b.text(
            text,
            body,
            11.5,
            TextWeight::Regular,
            p.ink,
            false,
            TextAlign::Left,
            VAlign::Top,
            true,
        );
        let button_w = (w - 12.0) / 4.0;
        for (index, (label, command)) in [
            ("أول", RecoveryTextCommand::First),
            ("السابق", RecoveryTextCommand::Previous),
            ("التالي", RecoveryTextCommand::Next),
            ("آخر", RecoveryTextCommand::Last),
        ]
        .into_iter()
        .enumerate()
        {
            let action = binding.action(command);
            b.button(
                Rect::new(
                    card.right() - 14.0 - button_w * (index as f32 + 1.0) - 4.0 * index as f32,
                    card.y + 216.0,
                    button_w,
                    32.0,
                ),
                label,
                p.ghost_bg,
                p.ghost_hover,
                p.ink,
                Some(p.border),
                binding.can_action(&action),
                UiAction::RecoveryRecordedText(action),
            );
        }
    } else {
        b.text(
            "النص مش متاح للعرض.",
            body,
            11.5,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Top,
            true,
        );
    }
}

// The source label describes the picker at the accepted Save request,
// never the current selector or verified physical provenance.
fn build_recovery_save_source_row(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    selected_source_letter: Option<char>,
) {
    let p = b.p;
    let value_w = 82.0;
    let (value, rtl) = if let Some(letter) = selected_source_letter {
        (format!("{letter}:"), false)
    } else {
        ("غير مسجّل".into(), true)
    };
    b.text(
        "القرص المختار وقت طلب الحفظ",
        Rect::new(x + value_w + 8.0, y, w - value_w - 8.0, 24.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        value,
        Rect::new(x, y, value_w, 24.0),
        12.0,
        TextWeight::SemiBold,
        p.ink,
        rtl,
        TextAlign::Center,
        VAlign::Center,
        false,
    );
}

fn build_recovery_receipt_detail(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    detail: &str,
    rtl: bool,
) -> f32 {
    let inner_w = (w - 24.0).max(1.0);
    let display = path_display(detail);
    // Allow wrapped details to grow in the existing scroll area. This estimate
    // never changes the independently allocated result/warning above.
    let chars_per_line = ((inner_w / 16.0) as usize).max(1);
    let lines = display.encode_utf16().count().div_ceil(chars_per_line) + 1;
    let text_h = (lines as f32 * 17.0).max(22.0);
    let card = Rect::new(x, y, w, 28.0 + text_h);
    b.card(card);
    b.text(
        label,
        Rect::new(x + 12.0, y + 3.0, inner_w, 19.0),
        11.5,
        TextWeight::SemiBold,
        b.p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        display,
        Rect::new(x + 12.0, y + 22.0, inner_w, text_h),
        11.5,
        TextWeight::Regular,
        b.p.ink,
        rtl,
        if rtl {
            TextAlign::Right
        } else {
            TextAlign::Left
        },
        VAlign::Top,
        true,
    );
    card.bottom() + 10.0
}

fn build_undelete_save_choices(
    b: &mut Builder<'_>,
    state: &AppState,
    panel: Rect,
    selected: usize,
    show_carved_save_caution: bool,
    dest_warning: Option<&str>,
) {
    let p = b.p;
    b.fill_rounded(panel, 8.0, p.card_alt);
    let inner_x = panel.x + 10.0;
    let inner_w = panel.w - 20.0;
    b.text(
        "٣. اختار مجلد على قرص تاني",
        Rect::new(inner_x, panel.y + 3.0, inner_w, 22.0),
        12.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    let mut shortcut_x = inner_x;
    for drive in &state.drives {
        if drive
            .letter
            .eq_ignore_ascii_case(&state.undelete_source_drive)
            || shortcut_x + 64.0 > panel.right() - 190.0
        {
            continue;
        }
        let shortcut = Rect::new(shortcut_x, panel.y + 3.0, 64.0, 22.0);
        b.button(
            shortcut,
            "",
            p.ghost_bg,
            p.ghost_hover,
            p.muted,
            Some(p.border),
            !state.undelete_busy(),
            UiAction::QuickSetUndeleteDestDrive(drive.letter.clone()),
        );
        // This only chooses a destination. Paint its drive token in a true LTR run.
        for (label, dx, width, rtl) in [
            ("وجهة".to_owned(), 27.0, 31.0, true),
            (format!("{}:", drive.letter), 6.0, 18.0, false),
        ] {
            b.text(
                label,
                Rect::new(shortcut.x + dx, shortcut.y, width, shortcut.h),
                13.0,
                TextWeight::SemiBold,
                p.muted,
                rtl,
                TextAlign::Center,
                VAlign::Center,
                false,
            );
        }
        shortcut_x += 70.0;
    }
    let picker = Rect::new(inner_x, panel.y + 27.0, 116.0, 32.0);
    b.button(
        picker,
        "اختيار مجلد…",
        p.ghost_bg,
        p.ghost_hover,
        p.ink,
        Some(p.border),
        !state.undelete_busy(),
        UiAction::PickUndeleteFolder,
    );
    let path = Rect::new(picker.right() + 8.0, picker.y, inner_w - 124.0, picker.h);
    b.fill_rounded(path, 7.0, p.card);
    b.stroke_rounded(
        path,
        7.0,
        1.0,
        if dest_warning.is_some() {
            p.danger_fg
        } else {
            p.border
        },
    );
    b.text(
        &state.undelete_dest_dir,
        Rect::new(path.x + 8.0, path.y, path.w - 16.0, path.h),
        12.0,
        TextWeight::Regular,
        p.ink,
        false,
        TextAlign::Left,
        VAlign::Center,
        false,
    );
    if !state.undelete_busy() {
        // The readout is a mouse alias. The labelled button owns the one keyboard stop.
        b.push_pointer_hit(path, UiAction::PickUndeleteFolder);
    }

    // Picker failure reports that the displayed path did not change. It is
    // separate from path validation and must not enable or disable saving.
    let mut action_y = panel.y + 66.0;
    for (notice, color) in [
        (state.undelete_picker_notice, p.warning_fg),
        (dest_warning, p.danger_fg),
    ] {
        if let Some(message) = notice {
            b.text(
                message,
                Rect::new(inner_x, action_y - 4.0, inner_w, 30.0),
                11.5,
                TextWeight::Regular,
                color,
                true,
                TextAlign::Right,
                VAlign::Center,
                true,
            );
            action_y += 32.0;
        }
    }
    if show_carved_save_caution {
        b.text(
            "الحجم تقديري. النسخة ممكن تكون ناقصة حتى لو الحفظ كمل.",
            Rect::new(inner_x, action_y, inner_w, CARVED_SAVE_CAUTION_ROW_H - 4.0),
            12.0,
            TextWeight::SemiBold,
            p.warning_fg,
            true,
            TextAlign::Right,
            VAlign::Center,
            true,
        );
        action_y += CARVED_SAVE_CAUTION_ROW_H;
    }
    let action = Rect::new(inner_x, action_y, 146.0, 34.0);
    let (guide_x, guide_w) = if selected > 0 {
        (action.right() + 8.0, inner_w - 154.0)
    } else {
        (inner_x, inner_w)
    };
    b.text(
        if selected > 0 {
            "٤. الحفظ بيقرأ من المصدر بس.\nلو وقف، ممكن تفضل نسخ ناقصة."
        } else {
            "٤. المعاينة مش حفظ. حدّد المتاح."
        },
        Rect::new(guide_x, action.y, guide_w, action.h),
        12.0,
        TextWeight::SemiBold,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        selected > 0,
    );
    if selected > 0 {
        let label = if matches!(state.undelete_activity, Some(UndeleteActivity::Save { .. })) {
            "طلب الحفظ قيد المعالجة".into()
        } else {
            format!("حفظ ({selected})")
        };
        b.button(
            action,
            &label,
            p.success_btn,
            Color::rgb(12, 102, 52),
            Color::WHITE,
            None,
            !state.undelete_busy() && dest_warning.is_none(),
            UiAction::RunUndeleteRecover,
        );
    }
}

// A display-only association with the recorded storage path's drive letter.
// It says nothing about volume identity, write access or quarantine contents.
fn listed_storage_free(state: &AppState) -> Option<(u8, u64)> {
    if !state.drives_loaded || state.drives_busy {
        return None;
    }
    let [letter, b':', b'\\', ..] = state.storage_root_display.as_bytes() else {
        return None;
    };
    if !letter.is_ascii_alphabetic() {
        return None;
    }
    let letter = letter.to_ascii_uppercase();
    let mut matches = state
        .drives
        .iter()
        .filter(|drive| drive.letter.as_bytes().eq_ignore_ascii_case(&[letter]));
    let drive = matches.next()?;
    if matches.next().is_some() || drive.total_bytes == 0 || drive.free_bytes > drive.total_bytes {
        return None;
    }
    Some((letter, drive.free_bytes))
}

fn build_settings_tab(b: &mut Builder<'_>, state: &AppState, x: f32, mut y: f32, w: f32) -> f32 {
    let p = b.p;
    y = build_page_header(
        b,
        x,
        y,
        w,
        "الإعدادات",
        "تحكم في المظهر والخصوصية ومكان تخزين بيانات فضّي",
        None,
    );

    // Card 1: Appearance
    let c1 = Rect::new(x, y, w, 78.0);
    b.card(c1);
    b.text(
        "المظهر الداكن",
        Rect::new(c1.x + 90.0, c1.y + 14.0, c1.w - 110.0, 24.0),
        14.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "تبديل فوري بين الوضع الفاتح والوضع الداكن مع مزامنة شريط عنوان ويندوز",
        Rect::new(c1.x + 90.0, c1.y + 40.0, c1.w - 110.0, 22.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.toggle_switch(
        Rect::new(c1.x + 22.0, c1.y + 25.0, 48.0, 28.0),
        state.theme.is_dark(),
        UiAction::ToggleTheme,
    );
    y += 92.0;

    // Card 2: Privacy & Rules
    let c2 = Rect::new(x, y, w, 152.0);
    b.card(c2);

    b.text(
        "مرجع التصنيف المحلي",
        Rect::new(c2.x + 90.0, c2.y + 14.0, c2.w - 110.0, 24.0),
        14.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "مطابقة أسماء المجلدات بقواعد ونتائج محفوظة على الجهاز",
        Rect::new(c2.x + 90.0, c2.y + 40.0, c2.w - 110.0, 22.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.toggle_switch(
        Rect::new(c2.x + 22.0, c2.y + 24.0, 48.0, 28.0),
        state.refpack_enabled,
        UiAction::ToggleRefpack,
    );

    b.hairline(c2.x + 18.0, c2.right() - 18.0, c2.y + 76.0);

    b.text(
        "الاستعلام عبر الإنترنت",
        Rect::new(c2.x + 90.0, c2.y + 88.0, c2.w - 110.0, 24.0),
        14.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "غير متاح في النسخة الحالية",
        Rect::new(c2.x + 90.0, c2.y + 114.0, c2.w - 110.0, 22.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    y += 166.0;

    // Card 2b: Quarantine retention duration selector (persisted in settings.json outside C:)
    // On compact panes show the existing expiry explanation before its controls.
    let compact_retention = w < 600.0;
    let cq = Rect::new(x, y, w, if compact_retention { 126.0 } else { 74.0 });
    b.card(cq);
    let title_rect = if compact_retention {
        Rect::new(cq.x + 18.0, cq.y + 6.0, cq.w - 36.0, 34.0)
    } else {
        Rect::new(cq.x + 280.0, cq.y + 12.0, (cq.w - 300.0).max(120.0), 24.0)
    };
    let note_rect = if compact_retention {
        Rect::new(cq.x + 18.0, cq.y + 42.0, cq.w - 36.0, 28.0)
    } else {
        Rect::new(cq.x + 280.0, cq.y + 38.0, (cq.w - 300.0).max(120.0), 20.0)
    };
    b.text(
        "مدة الاحتفاظ المحددة للحجر",
        title_rect,
        13.5,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        compact_retention,
    );
    b.text(
        "إعداد محفوظ خارج C: • انتهاء المدة لا يحذف تلقائياً",
        note_rect,
        11.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        compact_retention,
    );
    let button_y = cq.y + if compact_retention { 78.0 } else { 21.0 };
    let mut qx = cq.x + 18.0;
    for days in [7u32, 14, 30, 60] {
        let active = state.quarantine_days == days;
        b.button(
            Rect::new(qx, button_y, 58.0, 32.0),
            &format!("{days} يوم"),
            if active { p.accent } else { p.ghost_bg },
            if active {
                p.accent_hover
            } else {
                p.ghost_hover
            },
            if active { Color::WHITE } else { p.ink },
            if active { None } else { Some(p.border) },
            true,
            UiAction::SetQuarantineDays(days),
        );
        qx += 64.0;
    }
    y += cq.h + 14.0;

    // Card 3: System & Storage info
    // Keep labels, values and the existing elevation control distinct on
    // narrow panes. The actual state and action authority are unchanged.
    let compact_status = w < 680.0;
    let compact_status_h = 328.0 + if state.is_elevated { 0.0 } else { 44.0 };
    let c3 = Rect::new(
        x,
        y,
        w,
        if compact_status {
            compact_status_h
        } else {
            212.0
        },
    );
    b.card(c3);

    let rows: [(&str, String, bool); 4] = [
        (
            "مجلد تخزين فضّي (خارج C:)",
            state.storage_root_display.clone(),
            false,
        ),
        (
            "سياسة الحجر المؤقت",
            format!(
                "مدة الاحتفاظ المحددة: {} يوم خارج C: • الاسترجاع مش مضمون",
                state.quarantine_days
            ),
            true,
        ),
        (
            "مستوى الصلاحيات",
            if state.is_elevated {
                "مسؤول النظام (Administrator)".into()
            } else {
                "مستخدم قياسي (Standard)".into()
            },
            true,
        ),
        (
            "البنية التقنية",
            "Rust أصلي • Win32 + Direct2D + DirectWrite • بدون WebView".into(),
            true,
        ),
    ];

    let mut ry = c3.y;
    for (idx, (label, val, rtl_val)) in rows.iter().enumerate() {
        if idx > 0 {
            b.hairline(c3.x + 18.0, c3.right() - 18.0, ry);
        }
        let rh = if compact_status {
            if idx == 2 && !state.is_elevated {
                126.0
            } else {
                82.0
            }
        } else {
            53.0
        };
        let label_rect = if compact_status {
            Rect::new(c3.x + 18.0, ry + 6.0, c3.w - 36.0, 22.0)
        } else {
            Rect::new(c3.right() - 250.0, ry, 230.0, rh)
        };
        b.text(
            *label,
            label_rect,
            13.0,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        if compact_status {
            let color = if idx == 2 {
                if state.is_elevated {
                    p.success_fg
                } else {
                    p.warning_fg
                }
            } else {
                p.muted
            };
            b.text(
                val,
                Rect::new(c3.x + 18.0, ry + 30.0, c3.w - 36.0, 42.0),
                12.5,
                TextWeight::Regular,
                color,
                *rtl_val,
                if *rtl_val {
                    TextAlign::Right
                } else {
                    TextAlign::Left
                },
                VAlign::Center,
                true,
            );
            if idx == 2 && !state.is_elevated {
                b.button(
                    Rect::new(c3.x + 20.0, ry + 78.0, 128.0, 33.0),
                    "تشغيل كمسؤول",
                    p.accent,
                    p.accent_hover,
                    Color::WHITE,
                    None,
                    true,
                    UiAction::ElevateAdmin,
                );
            }
        } else if idx == 2 && !state.is_elevated {
            b.button(
                Rect::new(c3.x + 20.0, ry + 10.0, 128.0, 33.0),
                "تشغيل كمسؤول",
                p.accent,
                p.accent_hover,
                Color::WHITE,
                None,
                true,
                UiAction::ElevateAdmin,
            );
            b.text(
                val,
                Rect::new(c3.x + 160.0, ry, (c3.w - 420.0).max(80.0), rh),
                12.5,
                TextWeight::Regular,
                p.warning_fg,
                *rtl_val,
                TextAlign::Left,
                VAlign::Center,
                false,
            );
        } else {
            b.text(
                val,
                Rect::new(c3.x + 20.0, ry, (c3.w - 280.0).max(120.0), rh),
                12.5,
                TextWeight::Regular,
                if idx == 2 && state.is_elevated {
                    p.success_fg
                } else {
                    p.muted
                },
                *rtl_val,
                TextAlign::Left,
                VAlign::Center,
                false,
            );
        }
        ry += rh;
    }

    // A passive snapshot below the existing Settings cards. Keep their controls
    // and geometry unchanged. A stale or unavailable list supplies no value.
    let capacity = Rect::new(x, c3.bottom() + 14.0, w, 160.0);
    b.card(capacity);
    let field = |dy, h| Rect::new(capacity.x + 18.0, capacity.y + dy, capacity.w - 36.0, h);
    b.text(
        "المساحة الحرة للقرص المذكور في مسار التخزين",
        field(6.0, 34.0),
        13.5,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        true,
    );
    let (value, rtl) = match listed_storage_free(state) {
        Some((letter, free)) => (
            format!("{}: • {}", char::from(letter), format_bytes_human(free)),
            false,
        ),
        None if state.drives_busy => ("قائمة الأقراص قيد التحديث".into(), true),
        None => ("المساحة غير متاحة".into(), true),
    };
    b.text(
        value,
        field(44.0, 28.0),
        15.0,
        TextWeight::SemiBold,
        p.ink,
        rtl,
        if rtl {
            TextAlign::Right
        } else {
            TextAlign::Left
        },
        VAlign::Center,
        false,
    );
    b.text(
        "من آخر قائمة للأقراص • مساحة القرص كله، مش حجم الحجر.",
        field(76.0, 36.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        true,
    );
    b.text(
        "الحجر على نفس القرص ممكن ما يفضّيش مساحة.",
        field(116.0, 36.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        true,
    );

    capacity.bottom() + 12.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warm_unknown_candidate_scene_keeps_folders_and_hides_stale_file_actions() {
        use fadda_core::{
            DriveInventoryReport, FileCandidateCoverage, SmartFileCategory, SmartFinding,
            TreeNodeSummary,
        };
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.cleaner_drive = "G".into();
        let finding = |id: &str, is_dir| SmartFinding {
            id: id.into(),
            path: PathBuf::from(id),
            name: id.into(),
            size_bytes: 2 * 1024 * 1024,
            file_count: 1,
            age_days: 1,
            category: SmartFileCategory::LogOrDump,
            reason_ar: "مراجعة".into(),
            is_dir,
            review_origin: fadda_core::SmartReviewOrigin::Unavailable,
            selected: false,
        };
        let row = |name: &str, is_dir| TreeNodeSummary {
            frn: if is_dir { 10 } else { 0 },
            parent_frn: 5,
            name: name.into(),
            full_path: PathBuf::from(name),
            size_bytes: 2 * 1024 * 1024,
            pct_of_drive: Some(50.0),
            file_count: 1,
            is_dir,
            mtime_secs: 0,
        };
        let folder = finding("folder-observed", true);
        let stale = finding("stale-file", false);
        state.inventory = Some(DriveInventoryReport {
            drive_letter: "G".into(),
            total_files: 2,
            total_dirs: 2,
            total_bytes: 4 * 1024 * 1024,
            file_candidate_coverage: FileCandidateCoverage::RequiresFullAnalysis,
            smart_findings: vec![folder.clone(), stale.clone()],
            ..Default::default()
        });
        state.tree_nodes = vec![row("folder-observed", true), row("stale-file", false)];
        state.tree_tracked_count = Some(2); // fabricated stale mixed count
        state.selected_smart_ids.insert(stale.id.clone());
        let has = |b: &Builder<'_>, needle: &str| {
            b.cmds
                .iter()
                .any(|c| matches!(c,DrawCmd::Text{text,..} if text.contains(needle)))
        };
        for w in [352.0, 532.0] {
            let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
            build_cleaner_smart_panel(&mut b, &state, 0.0, 0.0, w);
            assert!(has(&b, "ترشيحات الملفات تحتاج فحص كامل"));
            assert!(has(&b, "folder-observed"));
            assert!(!has(&b, "stale-file"));
            assert!(!b
                .hits
                .iter()
                .any(|h| h.action == UiAction::ToggleSmartFinding(stale.id.clone())));
            assert!(b
                .hits
                .iter()
                .any(|h| h.action == UiAction::ToggleSmartFinding(folder.id.clone())));
            assert!(!has(&b, "حجر المختار (1"));
            assert!(has(&b, "أعد الاختيار"));
            assert!(!b
                .hits
                .iter()
                .any(|h| h.action == UiAction::QuarantineSelectedSmart));
            if w >= 500.0 {
                assert!(has(&b, "الاختيار اتغيّر؛ أعد تحديد العناصر."));
                assert!(!has(&b, "المختار: 1 •"));
            } else {
                assert!(!has(&b, "المختار: 0 • الحجم المنطقي:"));
            }
            let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
            build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, w);
            assert!(has(&b, "المجلدات فقط"));
            assert!(has(&b, "folder-observed"));
            assert!(!has(&b, "stale-file"));
            assert!(!has(&b, "المعروض:"));
            assert!(!b
                .hits
                .iter()
                .any(|h| h.action == UiAction::QuarantineTreePath(stale.path.clone())));
        }
        // Fresh bounded collection presents the same existing file row.
        state.inventory.as_mut().unwrap().file_candidate_coverage =
            FileCandidateCoverage::RecordedBounded { retained: 1 };
        let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
        build_cleaner_smart_panel(&mut b, &state, 0.0, 0.0, 532.0);
        assert!(has(&b, "stale-file"));
        assert!(!has(&b, "ترشيحات الملفات تحتاج فحص كامل"));
        let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
        build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, 532.0);
        assert!(has(&b, "stale-file"));
        assert!(has(&b, "المعروض: 2 من 2"));
        // Empty unknown should not imply zero observations of files.
        state.inventory.as_mut().unwrap().file_candidate_coverage =
            FileCandidateCoverage::RequiresFullAnalysis;
        state.inventory.as_mut().unwrap().smart_findings.clear();
        state.tree_nodes.clear();
        let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
        build_cleaner_smart_panel(&mut b, &state, 0.0, 0.0, 352.0);
        assert!(has(&b, "ترشيحات الملفات غير متاحة"));
        assert!(!has(&b, "مفيش ملاحظات في الفحص الحالي"));
    }

    #[test]
    fn cleaner_hero_wraps_existing_undo_without_changing_action_scope() {
        use crate::state::CleanupSelection;
        use fadda_core::{AnalyzedItem, VerdictTier};

        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Safe;
        state.cleaner_drive = "G".into();
        state.drives = vec![crate::state::archive_test_drive("G")];
        state.drives_loaded = true;
        state.drives_busy = false;
        let item = AnalyzedItem {
            path: PathBuf::from("synthetic-review-item"),
            size_bytes: 8192,
            file_count: 1,
            tier: VerdictTier::Safe,
            rule_id: None,
            owner_app: None,
            reason_ar: "synthetic review".into(),
            reason_en: "synthetic review".into(),
            ai: None,
            netref: Default::default(),
            selected: false,
        };
        state.selected_safe_paths.insert(item.path.clone());
        state.analyzed_items.push(item);
        state.completed_clean_scan = Some(1);
        state.summary = Some(crate::UiSummary::from_items(
            &state.analyzed_items,
            11,
            true,
            Some("ملاحظة فحص تجريبية".into()),
            Some("synthetic low disk".into()),
            Some("حدود فحص تجريبية".into()),
        ));
        let selected = state.selected_safe_paths.clone();
        let scan = UiAction::RunAnalyze;
        let review = UiAction::RequestConfirmClean;
        let undo = UiAction::RunUndo;
        let hit_rect = |scene: &Scene, action: &UiAction| {
            scene
                .hits
                .iter()
                .find(|hit| hit.action == *action)
                .map(|hit| hit.rect)
        };
        let text_rect = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } if text == expected => Some(*rect),
                _ => None,
            })
        };

        for (width, height) in [
            (640.0, 460.0),
            (821.0, 560.0),
            (822.0, 560.0),
            (1060.0, 620.0),
        ] {
            let wrapped = width < 822.0;
            let extra = if wrapped { 48.0 } else { 0.0 };
            let col_w = width - 288.0;
            let inner_w = col_w - 40.0;
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                state.theme = theme;
                state.can_undo = false;
                let prior = build_scene(&state, width, height, None, None);
                state.can_undo = true;
                let scene = build_scene(&state, width, height, None, None);
                let scan_rect = hit_rect(&scene, &scan).unwrap();
                let review_rect = hit_rect(&scene, &review).unwrap();
                let undo_rect = hit_rect(&scene, &undo).unwrap();
                let expected_review_w = if wrapped {
                    (inner_w - 142.0).min(186.0)
                } else {
                    186.0
                };
                assert_eq!(hit_rect(&prior, &scan), Some(scan_rect));
                assert_eq!(review_rect.w, expected_review_w);
                assert_eq!(review_rect.right() + 10.0, scan_rect.x);
                assert_eq!(review_rect.y, scan_rect.y);
                assert_eq!(
                    undo_rect,
                    if wrapped {
                        Rect::new(scan_rect.right() - 156.0, scan_rect.y + 48.0, 156.0, 38.0)
                    } else {
                        Rect::new(review_rect.x - 166.0, scan_rect.y, 156.0, 38.0)
                    }
                );
                let hero = Rect::new(28.0, scan_rect.y - 94.0, col_w, 152.0 + extra + 114.0);
                for rect in [scan_rect, review_rect, undo_rect] {
                    assert_eq!(hero.intersect(rect), Some(rect));
                    assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
                }
                assert!(review_rect.intersect(undo_rect).is_none());
                assert!(scan_rect.intersect(undo_rect).is_none());
                assert_eq!(scene.content_height, prior.content_height + extra);
                for label in [
                    "المساحة منخفضة. العناصر المختارة هتتنقل للحجر فقط، من غير مسح نهائي.",
                    "ملاحظة فحص تجريبية",
                    "حدود فحص تجريبية",
                ] {
                    let before = text_rect(&prior, label).unwrap();
                    let after = text_rect(&scene, label).unwrap();
                    assert_eq!(
                        after,
                        Rect::new(before.x, before.y + extra, before.w, before.h)
                    );
                }
                for (action, rect) in [
                    (&scan, scan_rect),
                    (&review, review_rect),
                    (&undo, undo_rect),
                ] {
                    assert_eq!(
                        scene.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
                        Some(action)
                    );
                }
                assert_eq!(scene.keyboard_target(&scan).unwrap().rect, scan_rect);
                assert_eq!(scene.keyboard_target(&review).unwrap().rect, review_rect);
                assert!(scene.keyboard_target(&undo).is_none());
                assert_eq!(state.selected_safe_paths, selected);

                let mut pending = state.clone();
                pending.pending_clean = Some(CleanupSelection {
                    scan_id: 1,
                    drive: "G".into(),
                    paths: selected.iter().cloned().collect(),
                    estimated_bytes: 8192,
                });
                pending.can_undo = false;
                let without_undo = build_scene(&pending, width, height, None, None);
                pending.can_undo = true;
                let with_undo = build_scene(&pending, width, height, None, None);
                assert!(with_undo.keyboard_target(&review).is_none());
                assert_eq!(without_undo.content_height, with_undo.content_height);
                for confirm in [UiAction::ConfirmClean, UiAction::CancelConfirmClean] {
                    assert_eq!(
                        without_undo
                            .keyboard_target(&confirm)
                            .map(|target| target.rect),
                        with_undo
                            .keyboard_target(&confirm)
                            .map(|target| target.rect)
                    );
                }
                assert_eq!(
                    hit_rect(&with_undo, &undo).unwrap().y,
                    hit_rect(&with_undo, &scan).unwrap().y
                );
                let mut busy = state.clone();
                busy.cleaner_busy = true;
                let busy_scene = build_scene(&busy, width, height, None, None);
                for action in [&scan, &review, &undo] {
                    assert!(hit_rect(&busy_scene, action).is_none());
                    assert!(busy_scene.keyboard_target(action).is_none());
                }
            }
        }
    }

    #[test]
    fn cleaner_hero_exposes_unknown_candidates_without_moving_actions() {
        use fadda_core::{
            drives::NativeDriveInfo, AnalyzedItem, DriveInventoryReport, FileCandidateCoverage,
            VerdictTier,
        };

        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Cleaner;
        state.drives = vec![NativeDriveInfo {
            letter: "G".into(),
            label: "Synthetic".into(),
            drive_type: "SSD".into(),
            filesystem: "NTFS".into(),
            total_bytes: 32_768,
            used_bytes: 16_384,
            free_bytes: 16_384,
            is_system_drive: false,
        }];
        state.drives_busy = false;
        state.drives_loaded = true;
        state.cleaner_drive = "G".into();
        state.can_undo = true;
        let label = "ترشيحات الملفات مش متاحة";
        let text_rect = |scene: &Scene, value: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text, rect, rtl, ..
                } if text == value && *rtl => Some(*rect),
                _ => None,
            })
        };
        let hit_rect = |scene: &Scene, action: &UiAction| {
            scene
                .hits
                .iter()
                .find(|hit| &hit.action == action)
                .map(|hit| hit.rect)
        };

        for populated in [false, true] {
            state.analyzed_items.clear();
            state.selected_safe_paths.clear();
            if populated {
                let item = AnalyzedItem {
                    path: PathBuf::from("synthetic-review-item"),
                    size_bytes: 8192,
                    file_count: 1,
                    tier: VerdictTier::Safe,
                    rule_id: None,
                    owner_app: None,
                    reason_ar: "synthetic review".into(),
                    reason_en: "synthetic review".into(),
                    ai: None,
                    netref: Default::default(),
                    selected: false,
                };
                state.selected_safe_paths.insert(item.path.clone());
                state.analyzed_items.push(item);
            }
            state.completed_clean_scan = Some(1);
            state.summary = Some(crate::UiSummary::from_items(
                &state.analyzed_items,
                11,
                true,
                None,
                None,
                None,
            ));
            let safe_count = state.analyzed_items.len();
            let safe_tab = format!("{} ({safe_count})", CleanerSubTab::Safe.label_ar());
            let original_status = if populated {
                format!(
                    "{safe_count} مرشح للحجر • الحجم المنطقي: {}",
                    format_bytes_human(8192)
                )
            } else {
                "ما ظهرش مرشحات للحجر في النتائج دي.".into()
            };
            for width in [640.0, 820.0] {
                for &tab in &CleanerSubTab::ALL {
                    state.cleaner_subtab = tab;
                    state.inventory = Some(DriveInventoryReport {
                        drive_letter: "G".into(),
                        file_candidate_coverage: FileCandidateCoverage::RecordedBounded {
                            retained: 0,
                        },
                        ..Default::default()
                    });
                    let known = build_scene(&state, width, 720.0, None, None);
                    let original_rect =
                        text_rect(&known, &original_status).expect("known hero status");
                    assert!(text_rect(&known, label).is_none());
                    state.inventory.as_mut().unwrap().file_candidate_coverage =
                        FileCandidateCoverage::RequiresFullAnalysis;
                    let unknown = build_scene(&state, width, 720.0, None, None);
                    assert_eq!(text_rect(&unknown, label), Some(original_rect));
                    assert!(original_rect.w >= 300.0 && original_rect.h == 22.0);
                    assert!(text_rect(&unknown, &original_status).is_none());
                    for text in ["0.01 ث • تحديث الفحص", safe_tab.as_str()] {
                        assert!(text_rect(&unknown, text).is_some(), "{text}");
                    }
                    for action in [
                        UiAction::RunAnalyze,
                        UiAction::RequestConfirmClean,
                        UiAction::RunUndo,
                    ]
                    .into_iter()
                    .chain(
                        CleanerSubTab::ALL
                            .iter()
                            .copied()
                            .map(UiAction::SetCleanerSubTab),
                    ) {
                        assert_eq!(hit_rect(&known, &action), hit_rect(&unknown, &action));
                        assert_eq!(
                            known.keyboard_target(&action).map(|target| target.rect),
                            unknown.keyboard_target(&action).map(|target| target.rect),
                        );
                    }
                    if tab == CleanerSubTab::Safe {
                        assert_eq!(known.content_height, unknown.content_height);
                        assert_eq!(known.max_scroll, unknown.max_scroll);
                        assert_eq!(
                            known
                                .hits
                                .iter()
                                .map(|hit| (&hit.action, hit.rect))
                                .collect::<Vec<_>>(),
                            unknown
                                .hits
                                .iter()
                                .map(|hit| (&hit.action, hit.rect))
                                .collect::<Vec<_>>(),
                        );
                        let title = format!("مرشحات القواعد ({safe_count})");
                        assert!(unknown.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::Text { text, .. } if text.contains(&title)
                        )));
                    }
                    state.inventory = None;
                    let absent = build_scene(&state, width, 720.0, None, None);
                    assert_eq!(text_rect(&absent, &original_status), Some(original_rect));
                    assert!(text_rect(&absent, label).is_none());
                }
            }
        }

        // A previous Unknown receipt is not a current status while work is pending.
        state.cleaner_subtab = CleanerSubTab::Safe;
        state.inventory = Some(DriveInventoryReport {
            drive_letter: "G".into(),
            file_candidate_coverage: FileCandidateCoverage::RequiresFullAnalysis,
            ..Default::default()
        });
        state.cleaner_busy = true;
        let busy = build_scene(&state, 640.0, 720.0, None, None);
        assert!(text_rect(&busy, label).is_none());
        state.cleaner_busy = false;
        let (tx, inbox) = std::sync::mpsc::channel();
        state.submit_clean_scan(&tx);
        assert!(inbox.try_recv().is_ok()); // Inert queue; no worker is connected.
        assert!(state.pending_clean_scan_drive().is_some());
        assert!(state.file_candidates_require_full_analysis());
        let pending = build_scene(&state, 640.0, 720.0, None, None);
        assert!(text_rect(&pending, label).is_none());
        assert!(text_rect(&pending, "النتائج الجديدة لسه مش جاهزة.").is_some());
    }

    // WCAG relative luminance on opaque sRGB fills. Check contrast against the
    // actual rendered label and fill, not against the nominal palette alone.
    fn text_contrast(fg: Color, bg: Color) -> f64 {
        fn luminance(color: Color) -> f64 {
            fn linear(channel: f32) -> f64 {
                let v = f64::from(channel);
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            }
            0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
        }
        assert_eq!(fg.a, 1.0);
        assert_eq!(bg.a, 1.0);
        let (x, y) = (luminance(fg), luminance(bg));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn settings_storage_snapshot_requires_settled_unique_recorded_letter() {
        let mut state = AppState::new(r"g:\Fixture".into(), false, false, false);
        let mut drive = crate::state::archive_test_drive("G");
        drive.total_bytes = 1024;
        drive.free_bytes = 0;
        state.drives = vec![drive.clone()];
        assert_eq!(listed_storage_free(&state), None);
        state.drives_loaded = true;
        assert_eq!(listed_storage_free(&state), None);
        state.drives_busy = false;
        assert_eq!(listed_storage_free(&state), Some((b'G', 0)));
        state.drives[0].free_bytes = 1024;
        assert_eq!(listed_storage_free(&state), Some((b'G', 1024)));
        state.drives[0].free_bytes = 1025;
        assert_eq!(listed_storage_free(&state), None);
        state.drives[0].total_bytes = 0;
        state.drives[0].free_bytes = 0;
        assert_eq!(listed_storage_free(&state), None);

        state.drives = vec![drive.clone(), crate::state::archive_test_drive("g")];
        assert_eq!(listed_storage_free(&state), None);
        state.drives = vec![crate::state::archive_test_drive("H")];
        assert_eq!(listed_storage_free(&state), None);
        state.drives = vec![drive];
        for spelling in [
            "",
            "G",
            "G:",
            "G:relative",
            "G:/Fixture",
            r"GG:\Fixture",
            r"1:\Fixture",
            r"\\?\G:\Fixture",
            r"\\host\share",
            r"Ｇ:\Fixture",
        ] {
            state.storage_root_display = spelling.into();
            assert_eq!(listed_storage_free(&state), None, "{spelling}");
        }
        state.storage_root_display = r"G:\".into();
        assert_eq!(listed_storage_free(&state), Some((b'G', 0)));
        state.drives[0].total_bytes = u64::MAX;
        state.drives[0].free_bytes = u64::MAX;
        assert_eq!(listed_storage_free(&state), Some((b'G', u64::MAX)));
        state.drives_busy = true;
        assert_eq!(listed_storage_free(&state), None);
        println!("STORAGE_SNAPSHOT_CASES known_zero=true unavailable_distinct=true no_probe=true");
    }

    #[test]
    fn settings_storage_snapshot_card_is_passive_and_preserves_existing_hits() {
        for width in [352.0, 679.0, 680.0, 740.0] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                for elevated in [false, true] {
                    let mut state = AppState::new(r"G:\Fixture".into(), false, false, elevated);
                    state.theme = theme;
                    state.drives_loaded = true;
                    state.drives_busy = false;
                    let mut drive = crate::state::archive_test_drive("G");
                    drive.total_bytes = 4096;
                    drive.free_bytes = 0;
                    state.drives = vec![drive];
                    let palette = Palette::for_theme(theme);
                    let mut b = Builder::new(palette, None, None);
                    let bottom = build_settings_tab(&mut b, &state, 0.0, 0.0, width);
                    let card = Rect::new(0.0, bottom - 172.0, width, 160.0);
                    assert!(b.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::FillRoundedRect { rect, radius, .. }
                            if *rect == card && *radius == 12.0
                    )));
                    let expected = [
                        (
                            "المساحة الحرة للقرص المذكور في مسار التخزين",
                            true,
                            true,
                            6.0,
                            34.0,
                        ),
                        ("G: • 0 B", false, false, 44.0, 28.0),
                        (
                            "من آخر قائمة للأقراص • مساحة القرص كله، مش حجم الحجر.",
                            true,
                            true,
                            76.0,
                            36.0,
                        ),
                        (
                            "الحجر على نفس القرص ممكن ما يفضّيش مساحة.",
                            true,
                            true,
                            116.0,
                            36.0,
                        ),
                    ];
                    for (expected, rtl, wrap, dy, h) in expected {
                        let rect = Rect::new(18.0, card.y + dy, width - 36.0, h);
                        assert!(b.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::Text { text, rect: actual, rtl: direction, wrap: actual_wrap, .. }
                                if text == expected && *actual == rect && *direction == rtl
                                    && *actual_wrap == wrap
                        )));
                        assert_eq!(card.intersect(rect), Some(rect));
                    }
                    assert!(b.hits.iter().all(|hit| hit.rect.intersect(card).is_none()));
                    assert!(b
                        .keyboard_targets
                        .iter()
                        .all(|hit| hit.rect.intersect(card).is_none()));
                    let previous_hits: Vec<_> = b
                        .hits
                        .iter()
                        .map(|hit| (hit.action.clone(), hit.rect))
                        .collect();
                    state.drives_busy = true;
                    let mut pending = Builder::new(palette, None, None);
                    let pending_bottom = build_settings_tab(&mut pending, &state, 0.0, 0.0, width);
                    assert_eq!(pending_bottom, bottom);
                    let pending_hits: Vec<_> = pending
                        .hits
                        .iter()
                        .map(|hit| (hit.action.clone(), hit.rect))
                        .collect();
                    assert_eq!(pending_hits, previous_hits);
                    assert!(pending.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::Text { text, .. } if text == "قائمة الأقراص قيد التحديث"
                    )));
                }
            }
        }
    }

    #[test]
    fn settings_compact_status_preserves_exact_values_and_elevation_hit() {
        let root = r"G:\Fixture\مجلد فضّي🙂";
        let labels = [
            "مجلد تخزين فضّي (خارج C:)",
            "سياسة الحجر المؤقت",
            "مستوى الصلاحيات",
            "البنية التقنية",
        ];
        for width in [352.0, 679.0, 680.0, 740.0] {
            let compact = width < 680.0;
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                for elevated in [false, true] {
                    let mut state = AppState::new(root.into(), false, false, elevated);
                    state.theme = theme;
                    state.quarantine_days = 14;
                    let palette = Palette::for_theme(theme);
                    let mut b = Builder::new(palette, None, None);
                    build_settings_tab(&mut b, &state, 0.0, 0.0, width);
                    let values = [
                        root,
                        "مدة الاحتفاظ المحددة: 14 يوم خارج C: • الاسترجاع مش مضمون",
                        if elevated {
                            "مسؤول النظام (Administrator)"
                        } else {
                            "مستخدم قياسي (Standard)"
                        },
                        "Rust أصلي • Win32 + Direct2D + DirectWrite • بدون WebView",
                    ];
                    let run = |value: &str| {
                        b.cmds
                            .iter()
                            .find_map(|cmd| match cmd {
                                DrawCmd::Text {
                                    text,
                                    rect,
                                    rtl,
                                    align,
                                    wrap,
                                    color,
                                    ..
                                } if text == value => Some((*rect, *rtl, *align, *wrap, *color)),
                                _ => None,
                            })
                            .expect("exact Settings status text")
                    };
                    let top = run(labels[0]).0.y - if compact { 6.0 } else { 0.0 };
                    let card_h = if compact {
                        328.0 + if elevated { 0.0 } else { 44.0 }
                    } else {
                        212.0
                    };
                    let card = Rect::new(0.0, top, width, card_h);
                    assert!(b.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::FillRoundedRect { rect, radius, .. }
                            if *rect == card && *radius == 12.0
                    )));
                    let elevation_hits: Vec<_> = b
                        .hits
                        .iter()
                        .filter(|hit| hit.action == UiAction::ElevateAdmin)
                        .map(|hit| hit.rect)
                        .collect();
                    assert_eq!(elevation_hits.len(), if elevated { 0 } else { 1 });
                    let mut y = top;
                    for (idx, (&label, &value)) in labels.iter().zip(values.iter()).enumerate() {
                        let standard_row = idx == 2 && !elevated;
                        let rh = if compact {
                            if standard_row {
                                126.0
                            } else {
                                82.0
                            }
                        } else {
                            53.0
                        };
                        let row = Rect::new(0.0, y, width, rh);
                        let label_rect = if compact {
                            Rect::new(18.0, y + 6.0, width - 36.0, 22.0)
                        } else {
                            Rect::new(width - 250.0, y, 230.0, rh)
                        };
                        let value_rect = if compact {
                            Rect::new(18.0, y + 30.0, width - 36.0, 42.0)
                        } else if standard_row {
                            Rect::new(160.0, y, (width - 420.0).max(80.0), rh)
                        } else {
                            Rect::new(20.0, y, (width - 280.0).max(120.0), rh)
                        };
                        let value_color = if standard_row {
                            palette.warning_fg
                        } else if idx == 2 {
                            palette.success_fg
                        } else {
                            palette.muted
                        };
                        let value_align = if compact && idx != 0 {
                            TextAlign::Right
                        } else {
                            TextAlign::Left
                        };
                        assert_eq!(
                            run(label),
                            (label_rect, true, TextAlign::Right, false, palette.ink)
                        );
                        assert_eq!(
                            run(value),
                            (value_rect, idx != 0, value_align, compact, value_color)
                        );
                        assert_eq!(row.intersect(label_rect), Some(label_rect));
                        assert_eq!(row.intersect(value_rect), Some(value_rect));
                        assert!(label_rect.intersect(value_rect).is_none());
                        if standard_row {
                            let button =
                                Rect::new(20.0, y + if compact { 78.0 } else { 10.0 }, 128.0, 33.0);
                            assert_eq!(elevation_hits, vec![button]);
                            assert!(button.intersect(label_rect).is_none());
                            assert!(button.intersect(value_rect).is_none());
                            assert_eq!(row.intersect(button), Some(button));
                        }
                        y += rh;
                    }
                    assert_eq!(y, card.bottom());
                    assert!(!b
                        .keyboard_targets
                        .iter()
                        .any(|hit| hit.action == UiAction::ElevateAdmin));
                    assert_eq!(state.storage_root_display, root);
                    assert_eq!(state.quarantine_days, 14);
                    assert_eq!(state.is_elevated, elevated);
                }
            }
        }
    }

    #[test]
    fn settings_retention_compact_warning_keeps_exact_day_actions_and_style() {
        const TITLE: &str = "مدة الاحتفاظ المحددة للحجر";
        const NOTE: &str = "إعداد محفوظ خارج C: • انتهاء المدة لا يحذف تلقائياً";
        for width in [352.0, 599.0, 600.0, 740.0] {
            let compact = width < 600.0;
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                for selected in [7u32, 14, 30, 60] {
                    let mut state = AppState::new("synthetic".into(), false, false, false);
                    state.theme = theme;
                    state.quarantine_days = selected;
                    let palette = Palette::for_theme(theme);
                    let mut b = Builder::new(palette, None, None);
                    build_settings_tab(&mut b, &state, 0.0, 0.0, width);
                    let text_rect = |value: &str, expected_wrap: bool| {
                        b.cmds.iter().find_map(|cmd| match cmd {
                            DrawCmd::Text {
                                text,
                                rect,
                                rtl: true,
                                wrap,
                                ..
                            } if text == value && *wrap == expected_wrap => Some(*rect),
                            _ => None,
                        })
                    };
                    let title = text_rect(TITLE, compact).expect("expiry warning");
                    let note = text_rect(NOTE, compact).expect("persistence note");
                    let top = title.y - if compact { 6.0 } else { 12.0 };
                    let card = Rect::new(0.0, top, width, if compact { 126.0 } else { 74.0 });
                    let expected_title = if compact {
                        Rect::new(18.0, top + 6.0, width - 36.0, 34.0)
                    } else {
                        Rect::new(280.0, top + 12.0, width - 300.0, 24.0)
                    };
                    let expected_note = if compact {
                        Rect::new(18.0, top + 42.0, width - 36.0, 28.0)
                    } else {
                        Rect::new(280.0, top + 38.0, width - 300.0, 20.0)
                    };
                    assert_eq!(title, expected_title);
                    assert_eq!(note, expected_note);
                    assert_eq!(card.intersect(title), Some(title));
                    assert_eq!(card.intersect(note), Some(note));
                    assert!(title.intersect(note).is_none());
                    assert!(b.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::FillRoundedRect { rect, radius, .. }
                            if *rect == card && *radius == 12.0
                    )));

                    let actions: Vec<_> = b
                        .hits
                        .iter()
                        .filter_map(|hit| match hit.action {
                            UiAction::SetQuarantineDays(days) => Some((days, hit.rect)),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(actions.len(), 4);
                    for (idx, days) in [7u32, 14, 30, 60].into_iter().enumerate() {
                        let rect = Rect::new(
                            18.0 + idx as f32 * 64.0,
                            top + if compact { 78.0 } else { 21.0 },
                            58.0,
                            32.0,
                        );
                        assert_eq!(actions[idx], (days, rect));
                        assert_eq!(card.intersect(rect), Some(rect));
                        assert!(rect.intersect(title).is_none());
                        assert!(rect.intersect(note).is_none());
                        let label = format!("{days} يوم");
                        assert_eq!(
                            text_rect(&label, false),
                            Some(Rect::new(rect.x + 8.0, rect.y, 42.0, rect.h))
                        );
                        let fill = if days == selected {
                            palette.accent
                        } else {
                            palette.ghost_bg
                        };
                        assert!(b.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::FillRoundedRect { rect: actual, color, .. }
                                if *actual == rect && *color == fill
                        )));
                        assert!(!b
                            .keyboard_targets
                            .iter()
                            .any(|hit| hit.action == UiAction::SetQuarantineDays(days)));
                    }
                    assert_eq!(state.quarantine_days, selected);
                }
            }
        }
    }

    #[test]
    fn netref_unavailable_settings_scene_preserves_local_control() {
        let has_text = |scene: &Scene, expected: &str| {
            scene.cmds.iter().any(|cmd| {
                matches!(
                    cmd, DrawCmd::Text { text, .. } if text == expected
                )
            })
        };
        for refpack_enabled in [false, true] {
            for live_query_opt_in in [false, true] {
                let mut state = AppState::new(
                    r"G:\FaddaData".into(),
                    refpack_enabled,
                    live_query_opt_in,
                    false,
                );
                state.tab = ActiveTab::Settings;
                for (width, height) in [(1280.0, 800.0), (820.0, 520.0)] {
                    let scene = build_scene(&state, width, height, None, None);
                    assert!(has_text(&scene, "مرجع التصنيف المحلي"));
                    assert!(has_text(&scene, "غير متاح في النسخة الحالية"));
                    assert!(!has_text(&scene, "الاستعلام السحابي الاختياري"));
                    assert!(!scene
                        .hits
                        .iter()
                        .any(|hit| hit.action == UiAction::ToggleLiveQuery));
                    assert!(scene.keyboard_target(&UiAction::ToggleLiveQuery).is_none());
                    assert!(scene
                        .hits
                        .iter()
                        .any(|hit| hit.action == UiAction::ToggleRefpack));
                    assert_eq!(state.live_query_opt_in, live_query_opt_in);
                    assert_eq!(state.refpack_enabled, refpack_enabled);
                }
            }
        }
    }

    #[test]
    fn cleaner_initial_retention_label_matches_configured_days_without_new_actions() {
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_drive = "G".into();
        state.drives = vec![crate::state::archive_test_drive("G")];
        state.drives_loaded = true;
        state.drives_busy = false;
        assert!(state.summary.is_none());
        for (width, height) in [(640.0, 460.0), (820.0, 560.0), (1060.0, 620.0)] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                state.theme = theme;
                state.quarantine_days = 30;
                let baseline = build_scene(&state, width, height, None, None);
                let baseline_label = "مدة الاحتفاظ المحددة للحجر: 30 يوم";
                for days in [7u32, 14, 30, 60] {
                    state.quarantine_days = days;
                    let scene = build_scene(&state, width, height, None, None);
                    let expected = format!("مدة الاحتفاظ المحددة للحجر: {days} يوم");
                    let mut normalized = scene.cmds.clone();
                    let mut found = 0;
                    for cmd in &mut normalized {
                        if let DrawCmd::Text {
                            text, rtl, wrap, ..
                        } = cmd
                        {
                            assert!(!text.contains("إمكانية الاسترجاع لمدة"));
                            if text.starts_with("مدة الاحتفاظ المحددة للحجر:")
                            {
                                assert_eq!(text.as_str(), expected.as_str());
                                assert!(*rtl && !*wrap);
                                *text = baseline_label.into();
                                found += 1;
                            }
                        }
                    }
                    assert_eq!(found, 1);
                    // Changing the synthetic configured value changes only
                    // the displayed duration, never a geometry/action/state gate.
                    assert_eq!(normalized, baseline.cmds);
                    let geometry = |hits: &[HitRegion]| {
                        hits.iter()
                            .map(|hit| (hit.action.clone(), hit.rect))
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(geometry(&scene.hits), geometry(&baseline.hits));
                    assert_eq!(
                        geometry(&scene.keyboard_targets),
                        geometry(&baseline.keyboard_targets)
                    );
                    assert!(scene.keyboard_target(&UiAction::RunAnalyze).is_some());
                    assert!(scene
                        .hits
                        .iter()
                        .any(|hit| hit.action == UiAction::RunAnalyze));
                    assert_eq!(state.quarantine_days, days);
                    assert!(state.summary.is_none());
                }
            }
        }
    }

    #[test]
    fn compact_cleaner_rescan_names_selected_drive_after_its_row_scrolls_away() {
        let mut st = AppState::new(r"G:\FaddaData".into(), false, false, true);
        let template = AppState::demo_preview(r"G:\FaddaData".into(), true).drives[0].clone();
        st.drives_busy = false;
        st.drives = ["C", "D", "E", "F", "G", "H"]
            .into_iter()
            .map(|letter| {
                let mut drive = template.clone();
                drive.letter = letter.into();
                drive
            })
            .collect();
        st.cleaner_drive = "C".into();
        st.summary = Some(crate::UiSummary::from_items(
            &[],
            60,
            false,
            None,
            None,
            None,
        ));
        assert!(st.open_home_goal(HomeGoal::Clean));

        let action = UiAction::RunAnalyze;
        let top = build_scene(&st, 640.0, 460.0, None, None);
        assert!(top
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::SelectCleanerDrive("C".into())));
        assert_eq!(
            top.next_keyboard_target(Some(&UiAction::SelectCleanerDrive("H".into())), false)
                .map(|target| &target.action),
            Some(&action)
        );
        let offset = top.reveal_keyboard_target(&action).expect("reveal rescan");
        assert_eq!(offset, 156.0);
        st.set_current_scroll(offset);
        let scene = build_scene(&st, 640.0, 460.0, None, None);
        let button = scene.keyboard_target(&action).expect("rescan button");
        assert_eq!(button.rect, Rect::new(228.0, 414.0, 132.0, 38.0));
        assert_eq!(
            scene.keyboard_activation(&action, false).as_ref(),
            Some(&action)
        );
        assert!(!scene
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::SelectCleanerDrive("C".into())));

        let visible = |value, direction| {
            scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text, rect, rtl, ..
                    } if text == value
                        && *rtl == direction
                        && scene.content_viewport.intersect(*rect) == Some(*rect) =>
                    {
                        Some(*rect)
                    }
                    _ => None,
                })
                .expect("visible target text")
        };
        let label = visible("قرص الفحص:", true);
        let drive = visible("C:", false);
        assert_eq!(label.y, drive.y);
        assert!(drive.right() < label.x && label.bottom() < button.rect.y);
        assert!(button.rect.x <= label.right() && label.x <= button.rect.right());

        // More rows than can fit in any of these viewports: the selected
        // drive must remain identifiable when its row is above the viewport.
        st.drives = ('C'..='T')
            .map(|letter| {
                let mut drive = template.clone();
                drive.letter = letter.to_string();
                drive
            })
            .collect();
        st.summary = Some(crate::UiSummary::from_items(
            &[],
            11,
            true,
            None,
            None,
            None,
        ));
        for selected in ["C", "G"] {
            st.cleaner_drive = selected.into();
            st.inventory = Some(fadda_core::DriveInventoryReport {
                drive_letter: selected.into(),
                file_candidate_coverage: fadda_core::FileCandidateCoverage::RequiresFullAnalysis,
                ..Default::default()
            });
            let selected_action = UiAction::SelectCleanerDrive(selected.into());
            let selected_letter = format!("{selected}:");
            let viewports = [
                (640.0, 460.0),
                (641.0, 460.0),
                (820.0, 560.0),
                (1060.0, 720.0),
            ];
            for (width, height) in viewports {
                st.set_current_scroll(0.0);
                let top = build_scene(&st, width, height, None, None);
                let offset = top.reveal_keyboard_target(&action).expect("reveal rescan");
                assert!(offset > 0.0);
                st.set_current_scroll(offset);
                let scene = build_scene(&st, width, height, None, None);
                let button = scene.keyboard_target(&action).expect("rescan button");
                assert_eq!(
                    button.rect,
                    Rect::new(width - 412.0, height - 46.0, 132.0, 38.0)
                );
                assert_eq!(
                    scene.keyboard_activation(&action, false).as_ref(),
                    Some(&action)
                );
                assert!(!scene.hits.iter().any(|hit| hit.action == selected_action));
                let visible = |value: &str, direction| {
                    scene
                        .cmds
                        .iter()
                        .find_map(|cmd| match cmd {
                            DrawCmd::Text {
                                text, rect, rtl, ..
                            } if text == value
                                && *rtl == direction
                                && scene.content_viewport.intersect(*rect) == Some(*rect) =>
                            {
                                Some(*rect)
                            }
                            _ => None,
                        })
                        .expect("visible selected-scope text")
                };
                let label = visible("قرص الفحص:", true);
                let drive = visible(&selected_letter, false);
                assert_eq!(label.y, drive.y);
                assert!(drive.right() < label.x && label.bottom() < button.rect.y);
                assert!(button.rect.x <= label.right() && label.x <= button.rect.right());
                assert!(visible("0.01 ث • تحديث الفحص", true).bottom() < button.rect.y);
                assert!(visible("ترشيحات الملفات مش متاحة", true).bottom() < button.rect.y);
                assert!(!scene.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text, .. } if text == "ملخص الفحص"
                )));
            }
        }

        // Keep the existing distinct pending heading; this is an inert queue.
        let (tx, inbox) = std::sync::mpsc::channel();
        st.submit_clean_scan(&tx);
        assert!(inbox.try_recv().is_ok());
        let pending = build_scene(&st, 820.0, 560.0, None, None);
        assert!(pending.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text == "في انتظار نتيجة فحص القرص G:"
        )));
        assert!(!pending.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text == "قرص الفحص:"
        )));
    }

    #[test]
    fn palette_accent_ink_and_white_label_fills_meet_normal_text_contrast() {
        let old_dark = Palette::for_theme(ThemeMode::Dark);
        assert!(text_contrast(Color::WHITE, old_dark.accent) < 4.5);
        assert!(text_contrast(Color::WHITE, old_dark.accent_hover) < 4.5);
        assert!(text_contrast(old_dark.accent, old_dark.accent_soft) < 4.5);
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let p = Palette::for_theme(theme);
            if theme == ThemeMode::Light {
                assert_eq!(p.accent_fill, p.accent);
                assert_eq!(p.accent_fill_hover, p.accent_hover);
                assert_eq!(p.accent_ink, p.accent);
            }
            for surface in [
                p.canvas,
                p.card,
                p.card_alt,
                p.accent_soft,
                p.ghost_bg,
                p.ghost_hover,
            ] {
                let ratio = text_contrast(p.accent_ink, surface);
                assert!(ratio >= 4.5, "{theme:?} accent ink contrast: {ratio:.2}");
            }
            for background in [p.accent_fill, p.accent_fill_hover] {
                let ratio = text_contrast(Color::WHITE, background);
                assert!(ratio >= 4.5, "{theme:?} white label contrast: {ratio:.2}");
            }
        }
    }

    #[test]
    fn cleaner_renders_contrasting_labels_at_rest_hover_and_press() {
        let action = UiAction::RunAnalyze;
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let mut state = AppState::demo_preview(r"G:\Synthetic".into(), false);
            state.tab = ActiveTab::Cleaner;
            state.theme = theme;
            for (hovered, pressed) in [(false, false), (true, false), (true, true)] {
                let scene = build_scene(
                    &state,
                    1060.0,
                    720.0,
                    hovered.then_some(&action),
                    pressed.then_some(&action),
                );
                let rect = scene.hits.iter().find(|h| h.action == action).unwrap().rect;
                let fill = scene
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::FillRoundedRect {
                            rect: bounds,
                            color,
                            ..
                        } if *bounds == rect => Some(*color),
                        _ => None,
                    })
                    .expect("actual Run Analyze fill");
                let ink = scene
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::Text { text, color, .. } if text == "إعادة الفحص" => {
                            Some(*color)
                        }
                        _ => None,
                    })
                    .expect("actual Run Analyze label");
                let p = Palette::for_theme(theme);
                assert_eq!(ink, Color::WHITE);
                if !pressed {
                    assert_eq!(
                        fill,
                        if hovered {
                            p.accent_fill_hover
                        } else {
                            p.accent_fill
                        }
                    );
                }
                let ratio = text_contrast(ink, fill);
                assert!(
                    ratio >= 4.5,
                    "{theme:?}, hover={hovered}, press={pressed}: {ratio:.2}"
                );

                let (ink_rect, accent_ink) = scene
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::Text {
                            text, rect, color, ..
                        } if text.contains("• تحديث الفحص") || text.contains("• فحص جديد") => {
                            Some((*rect, *color))
                        }
                        _ => None,
                    })
                    .expect("actual accent-as-ink mode badge");
                let badge_fill = scene
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::FillRoundedRect { rect, color, .. }
                            if rect.y == ink_rect.y
                                && rect.h == ink_rect.h
                                && rect.x < ink_rect.x
                                && rect.right() > ink_rect.right() =>
                        {
                            Some(*color)
                        }
                        _ => None,
                    })
                    .expect("actual mode badge background");
                assert_eq!(accent_ink, p.accent_ink);
                assert_eq!(badge_fill, p.accent_soft);
                let ratio = text_contrast(accent_ink, badge_fill);
                assert!(ratio >= 4.5, "{theme:?} visible mode badge: {ratio:.2}");
            }
        }
    }

    #[test]
    fn cleaner_first_results_do_not_claim_unverified_scan_coverage() {
        use crate::state::{WorkerCmd, WorkerEvent};
        use crate::UiSummary;
        use fadda_core::{
            drives::NativeDriveInfo, FaddaSettings, ScanCompletenessReport, ScanMode,
        };

        let build = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let has_text = |scene: &Scene, needle: &str| {
            scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text.contains(needle)))
        };
        let no_unproved_claims = |scene: &Scene| {
            for claim in ["فحص كامل", "القرص نظيف", "تقدر ترجّع"] {
                assert!(!has_text(scene, claim), "unsupported claim: {claim}");
            }
        };
        let mut state = AppState::new("اختبار".into(), false, false, false);
        assert!(state.open_home_goal(HomeGoal::Clean));
        let starting = build(&state);
        assert!(!has_text(&starting, "قرص الفحص:"));
        assert!(!has_text(&starting, "مرشحات الحجر (0)"));
        assert!(starting.keyboard_target(&UiAction::RunAnalyze).is_none());
        state.apply_event(WorkerEvent::Initialized {
            drives: vec![NativeDriveInfo {
                letter: "G".into(),
                label: "Synthetic".into(),
                drive_type: "SSD".into(),
                filesystem: "NTFS".into(),
                total_bytes: 4096,
                free_bytes: 2048,
                used_bytes: 2048,
                is_system_drive: false,
            }],
            has_quarantine: false,
            settings: FaddaSettings::default(),
        });
        let discovered = build(&state);
        assert!(discovered.keyboard_target(&UiAction::RunAnalyze).is_some());
        assert!(!has_text(&discovered, "قرص الفحص:"));
        assert!(!has_text(&discovered, "مرشحات الحجر (0)"));
        no_unproved_claims(&discovered);

        let report = ScanCompletenessReport {
            scan_mode: ScanMode::WalkFallback,
            base_index_mode: ScanMode::WalkFallback,
            indexed_dirs: 2,
            permission_denied_dirs: 1,
            ..Default::default()
        };
        let (tx, inbox) = std::sync::mpsc::channel();
        for (warm_path, coverage) in [
            (false, None),
            (false, Some(report.arabic_status_line())),
            (true, None),
        ] {
            state.submit_clean_scan(&tx);
            let WorkerCmd::Analyze { drive, scan_id } = inbox.try_recv().unwrap() else {
                panic!("expected the inert Analyze request");
            };
            assert_eq!(drive, "G");
            let pending = build(&state);
            assert!(has_text(&pending, "في انتظار نتيجة فحص القرص G:"));
            assert!(has_text(&pending, "النتائج الجديدة لسه مش جاهزة."));
            assert!(!has_text(&pending, "جارٍ فحص القرص"));
            assert!(!has_text(&pending, "تحديث الفحص") && !has_text(&pending, "فحص جديد"));
            assert!(pending.keyboard_target(&UiAction::RunAnalyze).is_none());
            assert!(pending
                .keyboard_target(&UiAction::RequestConfirmClean)
                .is_none());
            assert!(state.completed_clean_scan.is_none());

            state.apply_event(WorkerEvent::Analyzed {
                drive,
                scan_id,
                summary: UiSummary::from_items(&[], 75, warm_path, None, None, coverage.clone()),
                items: vec![],
                inventory: None,
                has_quarantine: false,
            });
            assert_eq!(state.completed_clean_scan, Some(scan_id));
            let result = build(&state);
            assert!(!has_text(&result, "في انتظار نتيجة فحص القرص"));
            assert!(has_text(&result, "قرص الفحص:"));
            assert!(has_text(&result, "ما ظهرش مرشحات للحجر في النتائج دي."));
            assert!(has_text(&result, "لا توجد عناصر معروضة للحجر"));
            assert!(has_text(
                &result,
                if warm_path {
                    "تحديث الفحص"
                } else {
                    "فحص جديد"
                }
            ));
            assert_eq!(has_text(&result, "فحص جزئي"), coverage.is_some());
            assert!(result
                .keyboard_target(&UiAction::RequestConfirmClean)
                .is_none());
            no_unproved_claims(&result);
        }
    }

    #[test]
    fn frozen_pending_rescan_never_presents_previous_analysis_as_current() {
        use crate::state::{HomeGoal, WorkerCmd, WorkerEvent};
        use crate::UiSummary;
        use fadda_core::{
            drives::NativeDriveInfo, AnalyzedItem, DriveInventoryReport, FaddaSettings,
            NetRefVerdict, SmartFileCategory, SmartFinding, TreeNodeSummary, VerdictTier,
        };

        let mut state = AppState::new("synthetic".into(), false, false, false);
        assert!(state.open_home_goal(HomeGoal::Clean));
        state.apply_event(WorkerEvent::Initialized {
            drives: vec![NativeDriveInfo {
                letter: "G".into(),
                label: "Synthetic".into(),
                drive_type: "SSD".into(),
                filesystem: "NTFS".into(),
                total_bytes: 4096,
                free_bytes: 2048,
                used_bytes: 2048,
                is_system_drive: false,
            }],
            has_quarantine: false,
            settings: FaddaSettings::default(),
        });
        let (tx, inbox) = std::sync::mpsc::channel();
        let build = |state: &AppState| build_scene(state, 1100.0, 900.0, None, None);
        let contains = |scene: &Scene, needle: &str| {
            scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text.contains(needle)))
        };
        let result = |scan_id, label: &str, files| {
            let item = AnalyzedItem {
                path: PathBuf::from(format!("{label}-safe-sentinel")),
                size_bytes: 8192,
                file_count: 1,
                tier: VerdictTier::Safe,
                rule_id: None,
                owner_app: None,
                reason_ar: "synthetic review".into(),
                reason_en: "synthetic review".into(),
                ai: None,
                netref: NetRefVerdict::default(),
                selected: false,
            };
            let summary = UiSummary::from_items(
                std::slice::from_ref(&item),
                40,
                false,
                Some(format!("{label}-fallback-sentinel")),
                None,
                Some(format!("{label}-coverage-sentinel")),
            );
            WorkerEvent::Analyzed {
                drive: "G".into(),
                scan_id,
                summary,
                items: vec![item],
                inventory: Some(DriveInventoryReport {
                    drive_letter: "G".into(),
                    file_candidate_coverage: fadda_core::FileCandidateCoverage::RecordedBounded {
                        retained: 1,
                    },
                    total_files: files,
                    total_dirs: 1,
                    total_bytes: 1000,
                    elapsed_ms: 40,
                    smart_findings: vec![SmartFinding {
                        id: format!("{label}-smart-id"),
                        path: PathBuf::from(format!("{label}-smart-sentinel")),
                        name: format!("{label}-smart-sentinel"),
                        size_bytes: 512,
                        file_count: 1,
                        age_days: 10,
                        category: SmartFileCategory::TempOrCache,
                        reason_ar: "synthetic observation".into(),
                        is_dir: false,
                        review_origin: fadda_core::SmartReviewOrigin::Unavailable,
                        selected: false,
                    }],
                    top_dirs: vec![TreeNodeSummary {
                        frn: 2,
                        parent_frn: 1,
                        name: format!("{label}-tree-sentinel"),
                        full_path: PathBuf::from(format!("{label}-tree-sentinel")),
                        size_bytes: 1000,
                        pct_of_drive: None,
                        file_count: files as u32,
                        is_dir: true,
                        mtime_secs: 0,
                    }],
                    top_dirs_tracked_count: Some(1),
                    ..Default::default()
                }),
                has_quarantine: false,
            }
        };
        state.submit_clean_scan(&tx);
        let WorkerCmd::Analyze {
            drive,
            scan_id: prior_id,
        } = inbox.try_recv().unwrap()
        else {
            panic!("inert first Analyze request not emitted");
        };
        assert_eq!(drive, "G");
        state.apply_event(result(prior_id, "prior", 77));
        assert_eq!(state.completed_clean_scan, Some(prior_id));
        state.toggle_safe_item(0);
        assert_eq!(state.selected_safe_paths.len(), 1);
        for (tab, marker) in [
            (CleanerSubTab::Safe, "prior-safe-sentinel"),
            (CleanerSubTab::Smart, "prior-smart-sentinel"),
            (CleanerSubTab::Tree, "77 ملف"),
        ] {
            state.cleaner_subtab = tab;
            let prior = build(&state);
            assert!(
                contains(&prior, marker),
                "prior accepted result fixture: {tab:?}"
            );
            assert!(contains(&prior, "prior-coverage-sentinel"));
        }

        // Normal same-drive rescan through the same UI submission; no backend.
        state.submit_clean_scan(&tx);
        let WorkerCmd::Analyze {
            drive,
            scan_id: new_id,
        } = inbox.try_recv().unwrap()
        else {
            panic!("inert second Analyze request not emitted");
        };
        assert_eq!(drive, "G");
        assert_ne!(new_id, prior_id);
        assert!(state.cleaner_busy && state.pending_clean_scan_drive() == Some("G"));
        assert!(state.completed_clean_scan.is_none());
        assert!(state.selected_safe_paths.is_empty());
        // The display policy must not erase retained prior data or manufacture
        // a new receipt while the worker has not returned.
        assert!(state.summary.is_some());
        assert_eq!(state.analyzed_items.len(), 1);
        assert_eq!(state.inventory.as_ref().unwrap().total_files, 77);

        let mut stale_notices = 0;
        let mut stale_tab_counts = 0;
        let mut stale_result_panels = 0;
        for (tab, marker) in [
            (CleanerSubTab::Safe, "prior-safe-sentinel"),
            (CleanerSubTab::Smart, "prior-smart-sentinel"),
            (CleanerSubTab::Tree, "77 ملف"),
        ] {
            state.cleaner_subtab = tab;
            let pending = build(&state);
            assert!(contains(&pending, "في انتظار نتيجة فحص القرص G:"));
            assert!(contains(&pending, "النتائج الجديدة لسه مش جاهزة."));
            let notices = contains(&pending, "prior-coverage-sentinel")
                || contains(&pending, "prior-fallback-sentinel");
            let counts = contains(&pending, &format!("{} (1)", CleanerSubTab::Safe.label_ar()))
                || contains(
                    &pending,
                    &format!("{} (1)", CleanerSubTab::Smart.label_ar()),
                );
            let panel = contains(&pending, marker);
            if notices {
                stale_notices += 1;
            }
            if counts {
                stale_tab_counts += 1;
            }
            if panel {
                stale_result_panels += 1;
            }
            assert!(pending.keyboard_target(&UiAction::RunAnalyze).is_none());
            assert!(pending
                .keyboard_target(&UiAction::RequestConfirmClean)
                .is_none());
            assert!(pending.keyboard_target(&UiAction::ConfirmClean).is_none());
            assert!(pending
                .keyboard_target(&UiAction::ToggleSafeItem(0))
                .is_none());
            assert!(pending
                .keyboard_target(&UiAction::QuarantineSelectedSmart)
                .is_none());
            println!("PENDING_RESCAN_FROZEN tab={tab:?} stale_notice={notices} stale_tab_count={counts} stale_result_panel={panel}");
        }

        state.cleaner_subtab = CleanerSubTab::Duplicates;
        let independent = build(&state);
        assert!(contains(&independent, "التحقق من تطابق البيانات الأساسية"));
        assert!(independent
            .keyboard_target(&UiAction::VerifyDuplicateFiles)
            .is_none());
        state.cleaner_subtab = CleanerSubTab::Safe;
        state.apply_event(result(new_id, "new", 18));
        assert_eq!(state.completed_clean_scan, Some(new_id));
        assert!(state.pending_clean_scan_drive().is_none());
        let fresh = build(&state);
        assert!(contains(&fresh, "new-safe-sentinel"));
        assert!(contains(&fresh, "new-coverage-sentinel"));
        assert!(!contains(&fresh, "prior-safe-sentinel"));
        assert!(!contains(&fresh, "prior-coverage-sentinel"));
        assert!(!contains(&fresh, "النتائج الجديدة لسه مش جاهزة."));
        assert!(state.selected_safe_paths.is_empty());

        println!("PENDING_RESCAN_ACCEPTANCE stale_notice_tabs={stale_notices} stale_count_tabs={stale_tab_counts} stale_result_tabs={stale_result_panels} preserved_prior_state=true fresh_only_after_result=true");
        assert_eq!(
            (stale_notices, stale_tab_counts, stale_result_panels),
            (0, 0, 0)
        );
    }

    #[test]
    fn inventory_returned_scene_is_read_only_epoch_bound_and_never_invents_zero_or_safe_results() {
        use crate::inventory_progress::{
            InventoryCoverage, InventoryProgressMessage, InventoryReturnedNotice,
        };
        use crate::state::{WorkerCmd, WorkerEvent};
        use crate::UiSummary;
        use fadda_core::{
            drives::NativeDriveInfo, AnalyzedItem, FaddaSettings, NetRefVerdict, VerdictTier,
        };

        let mut state = AppState::new("synthetic".into(), false, false, false);
        assert!(state.open_home_goal(HomeGoal::Clean));
        state.apply_event(WorkerEvent::Initialized {
            drives: vec![NativeDriveInfo {
                letter: "G".into(),
                label: "Synthetic".into(),
                drive_type: "SSD".into(),
                filesystem: "NTFS".into(),
                total_bytes: 4096,
                free_bytes: 2048,
                used_bytes: 2048,
                is_system_drive: false,
            }],
            has_quarantine: false,
            settings: FaddaSettings::default(),
        });
        let (tx, inbox) = std::sync::mpsc::channel();
        let result = |scan_id, name: &str| {
            let item = AnalyzedItem {
                path: PathBuf::from(name),
                size_bytes: 8192,
                file_count: 1,
                tier: VerdictTier::Safe,
                rule_id: None,
                owner_app: None,
                reason_ar: "synthetic result".into(),
                reason_en: "synthetic result".into(),
                ai: None,
                netref: NetRefVerdict::default(),
                selected: false,
            };
            WorkerEvent::Analyzed {
                drive: "G".into(),
                scan_id,
                summary: UiSummary::from_items(
                    std::slice::from_ref(&item),
                    1,
                    false,
                    None,
                    None,
                    None,
                ),
                items: vec![item],
                inventory: None,
                has_quarantine: false,
            }
        };
        state.submit_clean_scan(&tx);
        let WorkerCmd::Analyze { scan_id: prior, .. } = inbox.try_recv().unwrap() else {
            panic!("inert first Analyze request");
        };
        state.apply_event(result(prior, "prior-safe-fixture"));
        state.toggle_safe_item(0);
        assert_eq!(state.selected_safe_paths.len(), 1);
        state.submit_clean_scan(&tx);
        let WorkerCmd::Analyze { scan_id, .. } = inbox.try_recv().unwrap() else {
            panic!("inert pending Analyze request");
        };
        let has = |scene: &Scene, needle: &str| {
            scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text.contains(needle)))
        };
        let no_action = |scene: &Scene| {
            for action in [
                UiAction::ToggleSafeItem(0),
                UiAction::RequestConfirmClean,
                UiAction::ConfirmClean,
                UiAction::QuarantineSelectedSmart,
                UiAction::RunAnalyze,
            ] {
                assert!(scene.keyboard_target(&action).is_none(), "{action:?}");
            }
            assert!(!has(scene, "prior-safe-fixture"));
            assert!(has(scene, "النتائج الجديدة لسه مش جاهزة."));
        };
        assert!(state.summary.is_some());
        assert_eq!(state.analyzed_items.len(), 1);
        assert!(state.selected_safe_paths.is_empty() && state.completed_clean_scan.is_none());
        for width in [640.0, 1100.0] {
            let scene = build_scene(&state, width, 900.0, None, None);
            assert!(!has(&scene, "الحصر الأولي • للعرض فقط"));
            no_action(&scene);
        }
        assert!(!state.apply_inventory_returned(InventoryReturnedNotice::new(prior, "G")));
        assert!(state.apply_inventory_returned(InventoryReturnedNotice::new(scan_id, "G")));
        for width in [640.0, 1100.0] {
            let scene = build_scene(&state, width, 900.0, None, None);
            assert!(has(&scene, "الحصر الأولي • للعرض فقط"));
            assert!(has(
                &scene,
                "مرحلة جمع البيانات الأولية رجعت؛ التغطية لسه غير مؤكدة"
            ));
            assert!(has(&scene, "العدد والحجم المنطقي لسه مش متاحين."));
            assert!(has(&scene, "تغطية الحصر غير معروفة."));
            assert!(!has(&scene, "ملفات مرصودة في الفهرس:"));
            assert!(!has(&scene, "حجم منطقي مرصود:"));
            assert!(has(&scene, "المساحة القابلة للتحرير مش مقاسة."));
            no_action(&scene);
        }
        assert!(
            state.apply_inventory_progress(InventoryProgressMessage::counted(
                scan_id,
                "G",
                InventoryCoverage::Partial,
                0,
                0
            ))
        );
        for width in [640.0, 1100.0] {
            let scene = build_scene(&state, width, 900.0, None, None);
            assert!(has(&scene, "ملفات مرصودة في الفهرس: 0"));
            assert!(has(&scene, "حجم منطقي مرصود: 0 بايت"));
            assert!(has(&scene, "تغطية الحصر جزئية."));
            assert!(!has(&scene, "العدد والحجم المنطقي لسه مش متاحين."));
            assert!(!has(&scene, "فحص كامل"));
            no_action(&scene);
        }
        state.begin_safe_preview();
        assert!(state.pending_clean.is_none());
        assert_eq!(state.analyzed_items.len(), 1);
        assert!(state.completed_clean_scan.is_none());
        assert!(state.selected_safe_paths.is_empty());
        state.cleaner_subtab = CleanerSubTab::Duplicates;
        let duplicate = build_scene(&state, 1100.0, 900.0, None, None);
        assert!(has(&duplicate, "التحقق من تطابق البيانات الأساسية"));
        assert!(duplicate
            .keyboard_target(&UiAction::VerifyDuplicateFiles)
            .is_none());

        state.cleaner_subtab = CleanerSubTab::Safe;
        state.apply_event(result(scan_id, "fresh-safe-fixture"));
        assert_eq!(state.completed_clean_scan, Some(scan_id));
        let final_scene = build_scene(&state, 1100.0, 900.0, None, None);
        assert!(!has(&final_scene, "الحصر الأولي • للعرض فقط"));
        assert!(has(&final_scene, "fresh-safe-fixture"));
        assert!(!has(&final_scene, "prior-safe-fixture"));
        assert!(state.selected_safe_paths.is_empty());
        assert!(
            !state.apply_inventory_progress(InventoryProgressMessage::returned(
                scan_id,
                "G",
                InventoryCoverage::Unknown
            ))
        );

        state.submit_clean_scan(&tx);
        let WorkerCmd::Analyze { scan_id: later, .. } = inbox.try_recv().unwrap() else {
            panic!("inert later Analyze request");
        };
        assert!(
            !state.apply_inventory_progress(InventoryProgressMessage::counted(
                scan_id,
                "G",
                InventoryCoverage::Unknown,
                10,
                10
            ))
        );
        assert!(
            state.apply_inventory_progress(InventoryProgressMessage::returned(
                later,
                "G",
                InventoryCoverage::Unknown
            ))
        );
        assert!(
            state.apply_inventory_progress(InventoryProgressMessage::counted(
                later,
                "G",
                InventoryCoverage::Unknown,
                12_345,
                9_876_543_210_123_456_789
            ))
        );
        for width in [640.0, 1100.0] {
            let scene = build_scene(&state, width, 900.0, None, None);
            assert!(has(&scene, "ملفات مرصودة في الفهرس: 12345"));
            assert!(has(&scene, "حجم منطقي مرصود: 9876543210123456789 بايت"));
            assert!(has(&scene, "تغطية الحصر غير معروفة."));
            assert!(scene.cmds.iter().any(|cmd| matches!(cmd,
                DrawCmd::Text { text, wrap: true, rtl: true, .. }
                    if text == "حجم منطقي مرصود: 9876543210123456789 بايت")));
            assert!(!has(&scene, "fresh-safe-fixture"));
            assert!(scene
                .keyboard_target(&UiAction::RequestConfirmClean)
                .is_none());
            assert!(scene
                .keyboard_target(&UiAction::QuarantineSelectedSmart)
                .is_none());
        }
        assert!(state.retire_inventory_progress());
        let retired = build_scene(&state, 640.0, 900.0, None, None);
        assert!(!has(&retired, "الحصر الأولي • للعرض فقط"));
        assert!(has(&retired, "النتائج الجديدة لسه مش جاهزة."));
        assert!(
            !state.apply_inventory_progress(InventoryProgressMessage::returned(
                later,
                "G",
                InventoryCoverage::Unknown
            ))
        );
        assert!(state.completed_clean_scan.is_none());
        println!("INVENTORY_PROGRESS_SCENE compact_wide=true unknown_not_zero=true observed_zero_partial=true exact_large_logical_bytes=true stale_results_hidden=true no_action_before_final=true final_retires=true retirement_hides=true no_worker_executed=true");
    }

    #[test]
    fn compact_home_distinguishes_single_drive_recommendations_from_ntfs_inventory() {
        let state = AppState::new(r"G:\FaddaData".into(), false, false, false);
        let scene = build_scene(&state, 640.0, 460.0, None, None);
        for (goal, subtitle, y) in [
            (HomeGoal::Clean, "ترشيحات للقرص اللي تختاره.", 130.0),
            (
                HomeGoal::InspectDrives,
                "حصر الأسماء عبر أقراص NTFS الثابتة.",
                188.0,
            ),
        ] {
            let action = UiAction::OpenHomeGoal(goal);
            let row = scene.keyboard_target(&action).expect("Home task row").rect;
            assert_eq!(row, Rect::new(31.0, y, 346.0, 58.0));
            assert_eq!(
                scene.keyboard_activation(&action, false).as_ref(),
                Some(&action)
            );
            assert!(scene.cmds.iter().any(|cmd| matches!(
                cmd,
                DrawCmd::Text { text, rect, rtl: true, wrap: true, .. }
                    if text == subtitle
                        && row.intersect(*rect) == Some(*rect)
                        && scene.content_viewport.intersect(*rect) == Some(*rect)
            )));
        }
    }

    #[test]
    fn compact_home_names_local_app_moves_archives_and_windows_undelete_separately() {
        let fixture = || AppState::new(r"G:\FaddaData".into(), false, false, false);
        let scene = build_scene(&fixture(), 640.0, 460.0, None, None);
        use HomeGoal::{ArchiveFiles, MoveApps, RecoverDeleted};
        for (goal, subtitle, y) in [
            (
                RecoverDeleted,
                "فحص للمحذوف في ويندوز حتى لو برّه فضّي.",
                284.0,
            ),
            (ArchiveFiles, "أرشيف محلي لملفاتك، مش للبرامج.", 342.0),
            (MoveApps, "برامج ينفع تتنقل جوّه نفس الجهاز.", 400.0),
        ] {
            let action = UiAction::OpenHomeGoal(goal);
            let row = scene.keyboard_target(&action).expect("Home task row").rect;
            assert_eq!(row, Rect::new(31.0, y, 346.0, 58.0));
            assert_eq!(
                scene.keyboard_activation(&action, false).as_ref(),
                Some(&action)
            );
            assert!(scene.cmds.iter().any(|cmd| matches!(
                cmd,
                DrawCmd::Text { text, rect, rtl: true, wrap: true, .. }
                    if text == subtitle
                        && *rect == Rect::new(63.0, y + 28.0, 271.0, 30.0)
                        && scene.content_viewport.intersect(*rect) == Some(*rect)
            )));

            let mut state = fixture();
            assert!(state.open_home_goal(goal));
            match goal {
                RecoverDeleted => {
                    assert_eq!(state.tab, ActiveTab::Undelete);
                    assert_eq!(state.undelete_subtab, UndeleteSubTab::Recovery);
                }
                ArchiveFiles => {
                    assert_eq!(state.tab, ActiveTab::Transfer);
                    assert_eq!(state.transfer_subtab, TransferSubTab::BackupRestore);
                }
                MoveApps => {
                    assert_eq!(state.tab, ActiveTab::AppMove);
                    assert_eq!(state.app_subtab, AppSubTab::Move);
                }
                _ => unreachable!("fixture only uses the three local-file task cards"),
            }
        }
    }

    #[test]
    fn native_home_first_frame_has_only_arabic_navigation_goals() {
        let st = AppState::new("اختبار".into(), false, false, false);
        assert_eq!(st.tab, ActiveTab::Home);
        for (w, h) in [(640.0, 560.0), (820.0, 560.0), (1080.0, 720.0)] {
            let scene = build_scene(&st, w, h, None, None);
            assert_eq!(scene.max_scroll, 0.0);
            assert_eq!(scene.keyboard_targets.len(), 6);
            assert!(scene.hits.iter().all(|hit| matches!(
                hit.action,
                UiAction::OpenHomeGoal(_)
                    | UiAction::ToggleHomeTasks
                    | UiAction::SwitchTab(_)
                    | UiAction::ToggleTheme
            )));
            let mut previous = None;
            for item in HOME_SPACE.iter().chain(HOME_FILES.iter()) {
                let action = UiAction::OpenHomeGoal(item.goal);
                let target = scene
                    .next_keyboard_target(previous.as_ref(), false)
                    .unwrap();
                assert_eq!(target.action, action);
                let r = target.rect;
                assert_eq!(
                    scene.hit_test(r.x + r.w / 2.0, r.y + r.h / 2.0),
                    Some(&action)
                );
                assert_eq!(
                    scene.keyboard_activation(&action, false),
                    Some(action.clone())
                );
                assert_eq!(scene.keyboard_activation(&action, true), None);
                assert!(scene.cmds.iter().any(|paint| matches!(
                    paint, DrawCmd::Text { text, rtl: true, rect, .. }
                        if text == item.title && r.intersect(*rect) == Some(*rect)
                )));
                previous = Some(action);
            }
            assert_eq!(
                scene.next_keyboard_target(None, true).unwrap().action,
                UiAction::ToggleHomeTasks
            );
            assert!(scene
                .hits
                .iter()
                .any(|h| h.action == UiAction::SwitchTab(ActiveTab::Home)));
            assert!(scene
                .hits
                .iter()
                .any(|h| h.action == UiAction::ToggleTheme && h.rect.bottom() <= scene.height));
            for (i, target) in scene.keyboard_targets.iter().enumerate() {
                assert!(scene.keyboard_targets[i + 1..]
                    .iter()
                    .all(|other| target.rect.intersect(other.rect).is_none()));
            }
        }
    }

    #[test]
    fn compact_home_more_names_tasks_without_hiding_recovery_or_archive() {
        const SUBTITLE: &str = "الملفات المتكررة، حالة الأقراص، والإعدادات.";
        let mut st = AppState::new("اختبار".into(), false, false, false);
        st.set_current_scroll(70.0);
        for expanded in [false, true] {
            st.home_more = expanded;
            let scene = build_scene(&st, 640.0, 460.0, None, None);
            let disclosure = UiAction::ToggleHomeTasks;
            let row = scene
                .hits
                .iter()
                .find(|hit| hit.action == disclosure)
                .unwrap()
                .rect;
            assert_eq!(scene.content_viewport.intersect(row), Some(row));
            let subtitle = Rect::new(row.x + 36.0, row.y + 29.0, 302.0, 19.0);
            assert_eq!(row.intersect(subtitle), Some(subtitle));
            assert!(scene.cmds.iter().any(|cmd| matches!(
                cmd,
                DrawCmd::Text { text, rect, rtl: true, wrap: false, .. }
                    if text == SUBTITLE && *rect == subtitle
            )));
            for (goal, title) in [
                (HomeGoal::RecoverDeleted, "دوّر على ملفات اتحذفت"),
                (HomeGoal::ArchiveFiles, "اعمل نسخة أو استعد منها"),
            ] {
                let action = UiAction::OpenHomeGoal(goal);
                let rect = scene
                    .hits
                    .iter()
                    .find(|hit| hit.action == action)
                    .unwrap()
                    .rect;
                assert!(scene.cmds.iter().any(|cmd| matches!(
                    cmd,
                    DrawCmd::Text { text, rect: title_rect, rtl: true, .. }
                        if text == title && rect.intersect(*title_rect) == Some(*title_rect)
                )));
            }
        }
    }

    #[test]
    fn expanded_home_reaches_every_goal_by_keyboard_without_activating_hidden_items() {
        let mut st = AppState::new("اختبار".into(), false, false, false);
        let size = (640.0, 460.0);
        let collapsed = build_scene(&st, size.0, size.1, None, None);
        let disclosure = UiAction::ToggleHomeTasks;
        let extra = UiAction::OpenHomeGoal(HomeGoal::Settings);
        assert!(collapsed.keyboard_target(&extra).is_none());
        assert_eq!(collapsed.keyboard_activation(&extra, false), None);
        st.set_current_scroll(collapsed.reveal_keyboard_target(&disclosure).unwrap());
        let visible = build_scene(&st, size.0, size.1, None, None);
        assert_eq!(
            visible.keyboard_activation(&disclosure, false),
            Some(disclosure.clone())
        );

        st.home_more = true;
        let mut current = disclosure;
        for item in HOME_MORE {
            let live = build_scene(&st, size.0, size.1, None, None);
            let next = UiAction::OpenHomeGoal(item.goal);
            assert_eq!(
                live.next_keyboard_target(Some(&current), false)
                    .unwrap()
                    .action,
                next
            );
            st.set_current_scroll(live.reveal_keyboard_target(&next).unwrap());
            let revealed = build_scene(&st, size.0, size.1, None, None);
            assert_eq!(
                revealed.keyboard_activation(&next, false),
                Some(next.clone())
            );
            assert_eq!(revealed.keyboard_activation(&next, true), None);
            current = next;
        }
        assert!(st.current_scroll() > 0.0);
        st.home_more = false;
        let shrunk = build_scene(&st, size.0, size.1, None, None);
        assert_eq!(shrunk.keyboard_activation(&extra, false), None);
        assert!(shrunk.scroll_offset <= shrunk.max_scroll);
    }

    #[test]
    fn disk_health_keeps_the_frozen_recovery_save_receipt_private_and_intact() {
        use crate::state::WorkerEvent;

        const SAVED_NAME: &str = "تقرير_1.pdf";
        const SAVED_DIR: &str = r"G:\Recovered\Fixture";
        const SAVE_SUMMARY: &str = "اتحفظت 1 نسخة مستخرجة.";
        const UNCERTAIN: &str = "منها 1 جزئية أو غير مؤكدة.";
        const NOT_COMPARED: &str = "ما اتقارنتش بالأصل.";
        const HEALTH: &str = "مفيش قراءات S.M.A.R.T. متاحة. صحة الأقراص مش مؤكّدة.";
        const NOT_STARTED: &str = "تعذّر بدء العملية";

        let scene = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let has = |scene: &Scene, expected: &str| {
            scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text.contains(expected)))
        };
        let no_receipt = |scene: &Scene| {
            for text in [SAVED_NAME, SAVED_DIR, SAVE_SUMMARY, UNCERTAIN, NOT_COMPARED] {
                assert!(!has(scene, text), "receipt escaped Recovery: {text}");
            }
        };
        let mut state = AppState::new("synthetic".into(), false, false, false);
        assert!(state.open_home_goal(HomeGoal::RecoverDeleted));
        state.note_undelete_enqueue(
            UndeleteActivity::Save {
                destination: SAVED_DIR.into(),
                selected_source_letter: None,
            },
            true,
        );
        let transfer = state.transfer_subtab;
        state.set_navigation_view(ActiveTab::Home, transfer);
        state.undelete_dest_dir = r"H:\Other".into();
        state.apply_event(WorkerEvent::UndeleteRecovered {
            ok_cnt: 1,
            uncertain_cnt: 1,
            fail_cnt: 0,
            first_error: None,
            single_saved_name: Some(SAVED_NAME.into()),
        });
        no_receipt(&scene(&state));

        state.home_more = true;
        assert!(state.open_home_goal(HomeGoal::InspectDiskHealth));
        no_receipt(&scene(&state));
        state.note_undelete_enqueue(UndeleteActivity::DiskHealth, false);
        assert!(has(&scene(&state), NOT_STARTED));
        no_receipt(&scene(&state));
        state.note_undelete_enqueue(UndeleteActivity::DiskHealth, true);
        assert!(!has(&scene(&state), NOT_STARTED));
        no_receipt(&scene(&state));

        state.apply_event(WorkerEvent::DiskHealthLoaded(vec![]));
        let health = scene(&state);
        assert!(has(&health, HEALTH));
        no_receipt(&health);

        state.set_navigation_view(ActiveTab::Home, transfer);
        assert!(state.open_home_goal(HomeGoal::RecoverDeleted));
        let recovery = scene(&state);
        assert!(!has(&recovery, HEALTH));
        for text in [SAVE_SUMMARY, UNCERTAIN, NOT_COMPARED] {
            assert!(has(&recovery, text), "missing receipt summary: {text}");
        }
        for expected in [SAVED_NAME, SAVED_DIR] {
            assert!(recovery.cmds.iter().any(|cmd| matches!(
                cmd, DrawCmd::Text { text, rtl: false, .. } if text == expected
            )));
        }
    }

    #[test]
    fn disk_health_scene_preserves_unavailable_and_observed_warning_distinctions() {
        use crate::state::WorkerEvent;
        use fadda_undelete::{DiskHealthInfo, DiskHealthStatus::*};

        let mut state = AppState::new("synthetic-scene".into(), true, false, false);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::DiskHealth;
        let includes = |scene: &Scene, text_part: &str| {
            scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text.contains(text_part)))
        };
        let build = |state: &AppState| build_scene(state, 820.0, 620.0, None, None);
        assert!(includes(&build(&state), "مفيش قراءة معروضة لسه."));

        state.apply_event(WorkerEvent::DiskHealthLoaded(vec![]));
        let empty = build(&state);
        assert!(includes(&empty, "صحة الأقراص مش مؤكّدة."));
        assert!(includes(&empty, "مفيش قراءات أقراص للعرض."));
        assert!(!includes(&empty, "مفيش قراءة معروضة لسه."));

        let row = |index, status| DiskHealthInfo {
            index,
            status,
            device_path: format!("fixture-{index}"),
            model: String::from("Synthetic disk"),
            size_bytes: 1,
        };
        state.apply_event(WorkerEvent::DiskHealthLoaded(vec![row(0, Unavailable)]));
        let unavailable = build(&state);
        assert!(includes(&unavailable, "صحة الأقراص مش مؤكّدة."));
        assert!(includes(&unavailable, "القراءة مش متاحة"));
        assert!(includes(&unavailable, "قراءات مش متاحة: 1"));
        assert!(!includes(&unavailable, "مفيش تحذير ظاهر"));

        state.apply_event(WorkerEvent::DiskHealthLoaded(vec![
            row(0, Unavailable),
            row(1, NoWarning),
        ]));
        let mixed = build(&state);
        assert!(includes(&mixed, "مفيش تحذير S.M.A.R.T. في 1 قراءة متاحة."));
        assert!(includes(&mixed, "قراءات مش متاحة: 1"));
        assert!(includes(&mixed, "مفيش تحذير ظاهر"));

        state.apply_event(WorkerEvent::DiskHealthLoaded(vec![
            row(0, Unavailable),
            row(1, NoWarning),
            row(2, Warning),
        ]));
        let warning = build(&state);
        assert!(includes(
            &warning,
            "ظهر تحذير S.M.A.R.T. في 1 من 2 قراءة متاحة."
        ));
        assert!(includes(&warning, "قراءات مش متاحة: 1"));
        for scene in [&empty, &unavailable, &mixed, &warning] {
            assert!(!includes(scene, "الحالة سليمة"));
            assert!(!includes(scene, "شغّل فضّي كمسؤول"));
        }
    }

    #[test]
    fn compact_protection_and_recovery_keep_distinct_receipts() {
        use crate::state::WorkerEvent;
        use fadda_undelete::ByteBackupOutcome;

        let mut state = AppState::new("synthetic workspace".into(), true, false, false);
        state.tab = ActiveTab::Undelete;
        state.set_undelete_source_drive("E".into());
        const RECOVERY_PATH: &str = r"T:\Synthetic recovery folder";
        const IMAGE_PATH: &str = r"Z:\Synthetic image folder\capture.img";
        const RECOVERY_NAME: &str = "synthetic-restored-name.txt";
        let build = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let rendered = |scene: &Scene, exact: &str, rtl: bool| {
            scene.cmds.iter().any(|cmd| {
                matches!(cmd,
                DrawCmd::Text { text, rtl: actual, .. } if text == exact && *actual == rtl)
            })
        };
        let has_text = |scene: &Scene, part: &str| {
            scene.cmds.iter().any(|cmd| {
                matches!(cmd,
                DrawCmd::Text { text, .. } if text.contains(part))
            })
        };
        let start_image = |state: &mut AppState, accepted| {
            state.note_undelete_enqueue(
                UndeleteActivity::ByteBackup {
                    source_drive: "E".into(),
                },
                accepted,
            );
        };

        state.note_undelete_enqueue(
            UndeleteActivity::Save {
                destination: RECOVERY_PATH.into(),
                selected_source_letter: None,
            },
            true,
        );
        state.apply_event(WorkerEvent::UndeleteRecovered {
            ok_cnt: 1,
            uncertain_cnt: 0,
            fail_cnt: 0,
            first_error: None,
            single_saved_name: Some(RECOVERY_NAME.into()),
        });
        let recovery = build(&state);
        assert!(rendered(&recovery, RECOVERY_PATH, false));
        assert!(rendered(&recovery, RECOVERY_NAME, false));
        state.undelete_subtab = UndeleteSubTab::Protection;
        assert!(!has_text(&build(&state), RECOVERY_NAME));

        for (bytes_imaged, summary) in [
            (
                37,
                "صورة خام جزئية من وحدة E: (37 بايت). اكتمال المصدر مش متحقق منه.",
            ),
            (0, "ما اتكتبش أي بايت من وحدة E: (0 بايت)."),
        ] {
            start_image(&mut state, true);
            state.apply_event(WorkerEvent::ByteBackupDone(Ok(ByteBackupOutcome {
                output_path: IMAGE_PATH.into(),
                bytes_imaged,
                sha256: String::new(),
                message_ar: format!("backend message with {IMAGE_PATH}"),
            })));
            let protection = build(&state);
            assert!(rendered(&protection, summary, true));
            assert!(rendered(&protection, "مسار ملف الصورة", true));
            assert!(rendered(&protection, IMAGE_PATH, false));
            assert!(!has_text(&protection, "backend message with"));
            assert!(!has_text(&protection, RECOVERY_NAME));
        }
        state.undelete_subtab = UndeleteSubTab::Recovery;
        let recovery = build(&state);
        assert!(rendered(&recovery, RECOVERY_PATH, false));
        assert!(rendered(&recovery, RECOVERY_NAME, false));
        assert!(!has_text(&recovery, IMAGE_PATH));

        state.undelete_subtab = UndeleteSubTab::Protection;
        start_image(&mut state, false);
        assert!(!state.undelete_busy());
        assert!(rendered(&build(&state), "تعذّر بدء العملية", true));
        assert!(!has_text(&build(&state), IMAGE_PATH));
        assert!(state.visible_recovery_save_details().is_some());
        start_image(&mut state, true);
        state.set_undelete_source_drive("H".into());
        state.apply_event(WorkerEvent::ByteBackupDone(Ok(ByteBackupOutcome {
            output_path: IMAGE_PATH.into(),
            bytes_imaged: 37,
            sha256: String::new(),
            message_ar: String::new(),
        })));
        let after_source_change = build(&state);
        assert!(rendered(
            &after_source_change,
            "صورة خام جزئية من وحدة E: (37 بايت). اكتمال المصدر مش متحقق منه.",
            true,
        ));
        assert!(rendered(&after_source_change, IMAGE_PATH, false));

        start_image(&mut state, true);
        const ERROR: &str = "synthetic image error";
        state.apply_event(WorkerEvent::ByteBackupDone(Err(ERROR.into())));
        let protection = build(&state);
        assert!(rendered(&protection, "إنشاء الصورة الخام ما اكتملش.", true));
        assert!(rendered(&protection, ERROR, true));
        assert!(!has_text(&protection, IMAGE_PATH));
        state.undelete_subtab = UndeleteSubTab::Recovery;
        let recovery = build(&state);
        assert!(!has_text(&recovery, ERROR));
        assert!(!has_text(&recovery, RECOVERY_NAME));
        assert!(rendered(
            &recovery,
            "اختار قرص واضغط «فحص سريع» لعرض النتائج.",
            true
        ));
    }

    #[test]
    fn protection_home_route_discloses_bounded_vault_and_partial_volume_image() {
        let mut st = AppState::new(r"G:\FaddaData".into(), false, false, true);
        st.home_more = true;
        st.undelete_source_drive = "C".into();
        st.appmove_target_drive = "G".into();
        assert!(st.open_home_goal(HomeGoal::ProtectFiles));
        assert_eq!(st.undelete_subtab, UndeleteSubTab::Protection);
        assert!(st.undelete_activity.is_none());

        let wide = build_scene(&st, 820.0, 560.0, None, None);
        for (w, h) in [(640.0, 460.0), (641.0, 460.0), (820.0, 560.0)] {
            let scene = build_scene(&st, w, h, None, None);
            let texts: Vec<_> = scene
                .cmds
                .iter()
                .filter_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text, rect, rtl, ..
                    } => Some((text.as_str(), *rect, *rtl)),
                    _ => None,
                })
                .collect();
            for expected in [
                "الخزنة: نسخة محدودة",
                "انسخ ملفات للخزنة",
                "المستندات وسطح المكتب والصور، بتحديد تلقائي.",
                "حد 16 ميبيبايت للملف. مش ضمان للاستعادة.",
                "صورة خام جزئية",
                "أول 512 ميبيبايت كحد أقصى. الحرف مش دليل على قرص مختلف.",
                r"G:\FaddaData\recovery_vault",
            ] {
                assert!(
                    texts.iter().any(|(text, rect, rtl)| {
                        *text == expected
                            && scene.content_viewport.intersect(*rect) == Some(*rect)
                            && *rtl == (expected != r"G:\FaddaData\recovery_vault")
                    }),
                    "missing or out-of-view Protection copy at {w}×{h}: {expected}"
                );
            }
            let scopes: &[&str] = if w == 640.0 {
                &["المصدر C:", "حرف الحفظ المطلوب G:", "مجلد الخزنة"]
            } else {
                &["المصدر C: • حرف الحفظ المطلوب G:"]
            };
            for scope in scopes {
                assert!(texts.iter().any(|(text, rect, rtl)| {
                    text == scope && *rtl && scene.content_viewport.intersect(*rect) == Some(*rect)
                }));
            }
            for caption in [
                "حد 16 ميبيبايت للملف. مش ضمان للاستعادة.",
                "أول 512 ميبيبايت كحد أقصى. الحرف مش دليل على قرص مختلف.",
            ] {
                let (_, rect, _) = texts.iter().find(|(text, _, _)| *text == caption).unwrap();
                let expected_width =
                    w - SIDEBAR_WIDTH - 2.0 * CONTENT_PAD_X - if w == 640.0 { 32.0 } else { 222.0 };
                assert_eq!(rect.w, expected_width);
                for hit in scene.hits.iter().filter(|hit| {
                    matches!(
                        hit.action,
                        UiAction::RunVaultSnapshot | UiAction::RunByteBackup
                    )
                }) {
                    assert!(rect.intersect(hit.rect).is_none());
                }
            }
            let (_, vault_scope, _) = texts
                .iter()
                .find(|(text, _, _)| *text == "المستندات وسطح المكتب والصور، بتحديد تلقائي.")
                .unwrap();
            let (_, vault_caption, _) = texts
                .iter()
                .find(|(text, _, _)| *text == "حد 16 ميبيبايت للملف. مش ضمان للاستعادة.")
                .unwrap();
            let vault_action = scene
                .hits
                .iter()
                .find(|hit| hit.action == UiAction::RunVaultSnapshot)
                .unwrap();
            assert!(
                vault_scope.y >= vault_caption.bottom()
                    && vault_scope.y >= vault_action.rect.bottom()
            );
            assert_eq!(
                scene.hit_test(vault_action.rect.x + 8.0, vault_action.rect.y + 8.0),
                Some(&UiAction::RunVaultSnapshot)
            );
            assert!(texts.iter().all(|(text, _, _)| {
                *text != "تحديث خزنة الحماية"
                    && !text.contains("100%")
                    && !text.contains("حماية فورية")
                    && !text.contains("لا يكتب أبداً")
            }));
            for action in [UiAction::RunVaultSnapshot, UiAction::RunByteBackup] {
                let actual = scene.hits.iter().find(|hit| hit.action == action).unwrap();
                let original = wide.hits.iter().find(|hit| hit.action == action).unwrap();
                assert_eq!(actual.rect, original.rect, "{action:?} moved at {w}×{h}");
                assert!(scene.keyboard_target(&action).is_none());
            }
        }

        st.appmove_target_drive = st.undelete_source_drive.clone();
        let same_letter = build_scene(&st, 640.0, 460.0, None, None);
        assert!(!same_letter
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::RunByteBackup));
    }

    #[test]
    fn all_tabs_build_nonempty_scenes_at_multiple_sizes() {
        let mut st = AppState::demo_preview(r"G:\FaddaData".into(), true);
        for &(w, h) in &[(820.0, 560.0), (1060.0, 720.0), (1440.0, 900.0)] {
            for tab in ActiveTab::ALL {
                st.tab = tab;
                let scene = build_scene(&st, w, h, None, None);
                assert!(!scene.cmds.is_empty(), "empty scene for {tab:?} at {w}x{h}");
                assert!(!scene.hits.is_empty(), "no hit regions for {tab:?}");
                // All sidebar nav tabs must be present and inside the right-hand sidebar.
                for target_tab in ActiveTab::ALL {
                    let hit = scene
                        .hits
                        .iter()
                        .find(|r| r.action == UiAction::SwitchTab(target_tab))
                        .expect("sidebar tab hit missing");
                    assert!(
                        hit.rect.x >= w - SIDEBAR_WIDTH,
                        "RTL sidebar tab must sit on the right rail"
                    );
                    assert!(hit.rect.right() <= w);
                }
            }
        }
    }

    #[test]
    fn rescue_source_centers_select_their_own_drive_without_starting_a_scan() {
        let mut state = AppState::new(r"G:\FaddaData".into(), false, false, false);
        let template = AppState::demo_preview(r"G:\FaddaData".into(), false).drives[0].clone();
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::DataRescue;
        state.rescue_source_drive = "E".into();
        // Exercise the six-drive collision first, then the unwrapped and second-row limits.
        for (width, count) in [(640.0, 6), (640.0, 3), (640.0, 7), (1080.0, 6)] {
            state.drives = ('C'..)
                .take(count)
                .map(|letter| {
                    let mut drive = template.clone();
                    drive.letter = letter.to_string();
                    drive
                })
                .collect();
            let scene = build_scene(&state, width, 460.0, None, None);
            let scan = scene
                .hits
                .iter()
                .find(|hit| hit.action == UiAction::ScanOfflineDrive)
                .expect("explicit scan button")
                .rect;
            let sources: Vec<_> = state
                .drives
                .iter()
                .map(|d| {
                    let action = UiAction::SelectRescueSourceDrive(d.letter.clone());
                    let hit = scene
                        .hits
                        .iter()
                        .find(|hit| hit.action == action)
                        .expect("every drive has a visible source selector");
                    let rect = hit.rect;
                    assert_eq!((rect.w, rect.h), (46.0, 24.0));
                    assert_eq!(
                        scene.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
                        Some(&action),
                        "source center at width {width} with {count} drives"
                    );
                    rect
                })
                .collect();
            for (i, &source) in sources.iter().enumerate() {
                assert_eq!(scene.content_viewport.intersect(source), Some(source));
                assert!(source.intersect(scan).is_none());
                assert!(sources[..i]
                    .iter()
                    .all(|&other| source.intersect(other).is_none()));
            }
            assert_eq!(
                scene.hit_test(scan.x + scan.w / 2.0, scan.y + scan.h / 2.0),
                Some(&UiAction::ScanOfflineDrive)
            );
            assert!(!scene
                .hits
                .iter()
                .any(|hit| matches!(hit.action, UiAction::RescueOfflineProfile(_))));
        }
        assert_eq!(state.rescue_source_drive, "E");
        assert!(!state.transfer_busy);
    }

    #[test]
    fn rescue_copy_requires_displayed_g_and_a_current_different_source() {
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), false);
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::DataRescue;
        state.appmove_target_drive = "H".into();
        state.rescue_source_drive = "E".into();
        state
            .offline_profiles
            .push(fadda_mover::OfflineProfileEntry {
                id: "profile".into(),
                drive_letter: "E".into(),
                username: "أحمد".into(),
                folder_label_ar: "أحمد / المستندات".into(),
                source_path: PathBuf::from(r"E:\Users\أحمد").join("Documents"),
                size_bytes: 6,
                file_count: 1,
            });
        let action = UiAction::RescueOfflineProfile(0);
        let layout = |state: &AppState| build_scene(state, 640.0, 720.0, None, None);
        let scene = layout(&state);
        assert!(scene.hits.iter().any(|hit| hit.action == action));
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, rtl: true, .. } if text == "نسخ من قرص"
        )));
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, rtl: false, .. } if text == r"G:\FaddaRescue"
        )));
        let expected_path = Path::new(r"G:\FaddaRescue").join("أحمد").join("Documents");
        let full_target = expected_path.to_string_lossy();
        let preview_rect = |scene: &Scene| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: false,
                    wrap: true,
                    ..
                } if text == full_target.as_ref() => Some(*rect),
                _ => None,
            })
        };
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, rtl: true, .. } if text == "مسار الحفظ المقصود:"
        )));
        let target_rect = preview_rect(&scene).expect("exact intended destination");
        assert!(scene
            .content_viewport
            .contains(target_rect.x, target_rect.y));
        assert!(scene
            .content_viewport
            .contains(target_rect.right(), target_rect.bottom()));
        assert_eq!(
            scene.hit_test(target_rect.x + 2.0, target_rect.y + 2.0),
            None
        );
        assert_eq!(
            state.rescue_copy_target(&state.offline_profiles[0]),
            Some("G")
        );
        assert_eq!(state.appmove_target_drive, "H");

        state.transfer_busy = true;
        let busy = layout(&state);
        assert!(!busy
            .hits
            .iter()
            .any(|hit| { hit.action == action || hit.action == UiAction::ScanOfflineDrive }));
        assert!(busy.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, rtl: true, .. } if text == "العملية جارية…"
        )));
        assert!(!busy.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. }
                if text.contains("جارٍ الفحص") || text.contains("جارٍ النسخ") || text.contains("اتنسخ")
        )));
        state.transfer_busy = false;
        state.rescue_source_drive = "D".into(); // One stale result from E:.
        let stale = layout(&state);
        assert!(!stale.hits.iter().any(|hit| hit.action == action));
        assert!(preview_rect(&stale).is_none());
        state.rescue_source_drive = "G".into();
        state.offline_profiles[0].drive_letter = "G".into();
        assert!(!layout(&state).hits.iter().any(|hit| hit.action == action));

        state.rescue_source_drive = "E".into();
        state.offline_profiles[0].drive_letter = "E".into();
        state.drives.retain(|drive| drive.letter != "G");
        let scene = layout(&state);
        assert!(!scene.hits.iter().any(|hit| hit.action == action));
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text.contains("غير متاح")
        )));
    }

    #[test]
    fn compact_appmove_same_drive_badge_is_not_a_move_receipt() {
        let mut state = AppState::demo_preview("fixture".into(), false);
        state.tab = ActiveTab::AppMove;
        state.app_subtab = AppSubTab::Move;
        state.appmove_target_drive = "G".into();
        state.apps.truncate(2);
        state.apps[0].drive_letter = "g".into();
        assert!(!state.apps[0].is_moved);
        assert!(state.apps[1].is_moved);
        assert_eq!(state.apps[1].drive_letter, "G");

        let build = |state: &AppState| build_scene(state, 640.0, 560.0, None, None);
        let badge = |scene: &Scene| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: true,
                    ..
                } if text == "نفس القرص" => Some(*rect),
                _ => None,
            })
        };
        let restore = UiAction::RestoreApp(state.apps[1].id.clone());
        let same = build(&state);
        let badge_rect = badge(&same).expect("untouched program is already on the selected drive");
        assert_eq!(
            same.content_viewport.intersect(badge_rect),
            Some(badge_rect)
        );
        assert_eq!(same.hit_test(badge_rect.x + 2.0, badge_rect.y + 2.0), None);
        assert!(!same
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::RequestMoveApp(0)));
        let restore_rect = same
            .hits
            .iter()
            .find(|hit| hit.action == restore)
            .unwrap()
            .rect;
        let history = format!("اتنقل قبل كده • {}", state.apps[1].publisher);
        assert!(same
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == &history)));
        assert!(badge_rect.bottom() < restore_rect.y);
        assert_eq!(
            same.hit_test(restore_rect.x + 2.0, restore_rect.y + 2.0),
            Some(&restore)
        );

        state.appmove_target_drive = "H".into();
        let different = build(&state);
        assert!(badge(&different).is_none());
        assert!(different
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::RequestMoveApp(0)));
        assert!(different.hits.iter().any(|hit| hit.action == restore));
    }

    #[test]
    fn compact_appmove_review_preserves_selected_name_with_a_same_prefix_neighbor() {
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), false);
        state.tab = ActiveTab::AppMove;
        let prefix = "برنامج إدارة حسابات المعهد الدولي ".repeat(16);
        let template = state.apps[0].clone();
        state.apps = ["نسخة الطالب", "نسخة المدرّس"]
            .into_iter()
            .enumerate()
            .map(|(i, suffix)| fadda_mover::DetectedApp {
                id: format!("synthetic-app-{i}"),
                name: format!("{prefix}{suffix}"),
                install_path: PathBuf::from(format!(r"C:\Program Files\Fixture{i}")),
                ..template.clone()
            })
            .collect();

        let ready = build_scene(&state, 640.0, 720.0, None, None);
        for expected in 0..2 {
            let request = UiAction::RequestMoveApp(expected);
            let hit = ready.hits.iter().find(|h| h.action == request).unwrap();
            let Some(UiAction::RequestMoveApp(selected)) =
                ready.hit_test(hit.rect.x + 2.0, hit.rect.y + 2.0)
            else {
                panic!("review pointer must target its own row");
            };
            assert_eq!(*selected, expected);
            // Mirror the review-only dispatcher state change; no move command.
            state.pending_move_idx = Some(*selected);
            let review = build_scene(&state, 640.0, 720.0, None, None);
            let heading = review
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } if text == "٣. اتأكد من البرنامج والوجهة" => {
                        Some(*rect)
                    }
                    _ => None,
                })
                .expect("selected review must be shown");
            let name = review
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. }
                        if rect.x == heading.x
                            && rect.w == heading.w
                            && rect.y >= heading.bottom()
                            && rect.y < heading.bottom() + 8.0 =>
                    {
                        Some(text)
                    }
                    _ => None,
                })
                .expect("name in the review strip, not a list row");
            // This tests the complete payload entering the renderer, not glyph fitting.
            assert_eq!(name, &state.apps[expected].name);
            assert_ne!(name, &state.apps[1 - expected].name);
            let confirmations: Vec<_> = review
                .hits
                .iter()
                .filter_map(|hit| match hit.action {
                    UiAction::ConfirmMoveApp(index) => Some(index),
                    _ => None,
                })
                .collect();
            assert_eq!(confirmations, vec![expected]);
        }
    }

    #[test]
    fn appmove_fidelity_receipt_is_scoped_to_completed_local_app_operations() {
        use crate::state::{appmove_test_outcome, archive_test_drive, WorkerEvent};

        const MOVED: &str = "اتنقل مجلد البرنامج على الجهاز ده بس.";
        const RESTORED: &str = "رجع مجلد البرنامج على الجهاز ده بس.";
        const UNVERIFIED: &str = "تشغيل البرنامج وتفعيله ما اتختبروش.";
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::AppMove;
        state.app_subtab = AppSubTab::Move;
        let drives = || vec![archive_test_drive("C"), archive_test_drive("G")];
        let scene = |st: &AppState| build_scene(st, 820.0, 720.0, None, None);
        let run = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: true,
                    wrap: true,
                    ..
                } if text == expected => Some(*rect),
                _ => None,
            })
        };
        let assert_absent = |st: &AppState| {
            assert!(st.displayed_appmove_fidelity().is_none());
            let view = scene(st);
            for label in [MOVED, RESTORED, UNVERIFIED] {
                assert!(run(&view, label).is_none());
            }
        };
        let assert_receipt = |st: &AppState, expected: &str, absent: &str| {
            assert_eq!(
                st.displayed_appmove_fidelity(),
                Some((expected, UNVERIFIED))
            );
            let view = scene(st);
            let scope = run(&view, expected).unwrap();
            let detail = run(&view, UNVERIFIED).unwrap();
            assert!(scope.bottom() < detail.y);
            assert!(run(&view, absent).is_none());
            for rect in [scope, detail] {
                assert_eq!(view.content_viewport.intersect(rect), Some(rect));
                assert_eq!(view.hit_test(rect.x + 2.0, rect.y + 2.0), None);
            }
        };
        assert_absent(&state);

        state.apply_event(WorkerEvent::AppMoved {
            result: Ok(appmove_test_outcome(true)),
            movable_apps: vec![],
            all_apps: vec![],
            drives: drives(),
        });
        assert!(
            matches!(state.displayed_appmove_status(), Some(s) if s.tone == StatusTone::Success && s.text == "نقل مجلد تجريبي.")
        );
        assert_receipt(&state, MOVED, RESTORED);

        // The previous local receipt must not announce completion during a
        // new operation or in the unrelated personal-folders view.
        state.apps_busy = true;
        assert_absent(&state);
        assert!(state.displayed_appmove_status().is_none());
        state.apps_busy = false;
        state.app_subtab = AppSubTab::PersonalFolders;
        assert_absent(&state);
        assert!(state.displayed_appmove_status().is_none());
        state.app_subtab = AppSubTab::Move;
        assert_receipt(&state, MOVED, RESTORED);

        state.apply_event(WorkerEvent::AppRestored {
            result: Ok(appmove_test_outcome(false)),
            movable_apps: vec![],
            all_apps: vec![],
            drives: drives(),
        });
        assert_receipt(&state, RESTORED, MOVED);

        state.apply_event(WorkerEvent::AppManaged(Ok("إدارة برنامج تجريبي.".into())));
        assert_absent(&state);
        assert!(
            matches!(state.displayed_appmove_status(), Some(s) if s.tone == StatusTone::Info && s.text == "إدارة برنامج تجريبي.")
        );

        state.apply_event(WorkerEvent::AppMoved {
            result: Ok(appmove_test_outcome(true)),
            movable_apps: vec![],
            all_apps: vec![],
            drives: drives(),
        });
        state.apply_event(WorkerEvent::PersonalFolderMoved {
            result: Ok(appmove_test_outcome(false)),
            personal_folders: vec![],
            drives: drives(),
        });
        assert_absent(&state);
        state.apply_event(WorkerEvent::AppRestored {
            result: Err("توقف الاختبار الصناعي.".into()),
            movable_apps: vec![],
            all_apps: vec![],
            drives: drives(),
        });
        assert_absent(&state);
        assert!(
            matches!(state.displayed_appmove_status(), Some(s) if s.tone == StatusTone::Error && s.text == "توقف الاختبار الصناعي.")
        );

        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::LanTransfer;
        let paused = scene(&state);
        assert!(paused
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == LAN_RECEIVE_PAUSED_AR)));
        assert!(!paused
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::StartLanReceive));
    }

    #[test]
    fn appmove_recorded_row_reading_projection_preserves_cap_and_draws() {
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::AppMove;
        state.app_subtab = AppSubTab::Move;
        state.appmove_target_drive = "G".into();
        let template = state.apps[0].clone();
        state.apps = (0..201)
            .map(|idx| DetectedApp {
                id: format!("fixture-{idx}"),
                name: format!("برنامج {idx}"),
                drive_letter: "C".into(),
                install_path: PathBuf::from(format!(r"C:\Fixture\Tool{idx}")),
                is_moved: false,
                ..template.clone()
            })
            .collect();
        state.apps[1] = state.apps[0].clone();
        state.apps[2].name = "A\u{202e}ب".into();
        state.apps[2].size_origin = AppSizeOrigin::Unavailable;
        state.apps[3].drive_letter = "G".into();
        state.apps[4].is_moved = true;

        for (width, height) in [
            (640.0, 460.0),
            (787.0, 460.0),
            (788.0, 560.0),
            (1060.0, 720.0),
        ] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                state.theme = theme;
                state.set_current_scroll(0.0);
                let initial = build_scene(&state, width, height, None, None);
                assert_eq!(initial.appmove_evidence_rows.len(), 200);
                let first = initial.appmove_evidence_edge(false).unwrap().clone();
                let second = initial.step_appmove_evidence(&first, false).unwrap();
                let last = initial.appmove_evidence_edge(true).unwrap();
                assert_eq!(first.ordinal, 0);
                assert_eq!(second.ordinal, 1);
                assert_eq!(first.id, second.id);
                assert_eq!(first.install_path, second.install_path);
                assert_ne!(
                    &first, second,
                    "duplicate rows retain distinct reading ordinals"
                );
                assert_eq!(last.ordinal, 199);
                assert_eq!(initial.step_appmove_evidence(&first, true), Some(&first));
                assert_eq!(initial.step_appmove_evidence(last, false), Some(last));
                assert_eq!(initial.appmove_evidence_rows[2].key.name, "A\u{202e}ب");
                assert_eq!(initial.appmove_evidence_rows[2].key.visible_bytes, None);
                assert_eq!(initial.appmove_evidence_rows[3].key.drive, "G");
                assert!(initial.appmove_evidence_rows[4].key.moved);
                assert!(initial.next_keyboard_target(None, false).is_none());
                assert!(initial
                    .keyboard_target(&UiAction::RequestMoveApp(0))
                    .is_none());
                assert!(initial
                    .keyboard_target(&UiAction::RestoreApp(state.apps[4].id.clone()))
                    .is_none());
                assert!(initial.keyboard_target(&UiAction::RefreshApps).is_none());

                let scroll = initial.reveal_appmove_evidence(last).unwrap();
                state.set_current_scroll(scroll);
                let revealed = build_scene(&state, width, height, None, None);
                let row = revealed.appmove_evidence_rect(last).unwrap();
                assert_eq!(row.h, 62.0);
                assert_eq!(row.intersect(revealed.content_viewport), Some(row));
                assert!(revealed.appmove_evidence_overlay(last, theme).is_some());
                assert!(revealed.appmove_evidence_overlay(&first, theme).is_none());

                // Even a stale nonempty list with loaded=false keeps its old
                // rendered rows and pointer hits; only reading keys are absent.
                state.apps_loaded = false;
                let unavailable = build_scene(&state, width, height, None, None);
                assert!(unavailable.appmove_evidence_edge(false).is_none());
                assert_eq!(revealed.cmds, unavailable.cmds);
                assert_eq!(revealed.content_height, unavailable.content_height);
                assert_eq!(revealed.max_scroll, unavailable.max_scroll);
                let hits = |scene: &Scene| {
                    scene
                        .hits
                        .iter()
                        .map(|hit| (hit.action.clone(), hit.rect))
                        .collect::<Vec<_>>()
                };
                assert_eq!(hits(&revealed), hits(&unavailable));
                state.apps_loaded = true;
            }
        }
        state.set_current_scroll(0.0);
        let current = build_scene(&state, 640.0, 460.0, None, None);
        let key = current.appmove_evidence_edge(false).unwrap().clone();
        state.apps[0].install_path.push("different");
        let changed = build_scene(&state, 640.0, 460.0, None, None);
        assert!(changed.appmove_evidence_rect(&key).is_none());
        state.apps[0].install_path = state.apps[1].install_path.clone();
        state.appmove_target_drive = "H".into();
        let changed = build_scene(&state, 640.0, 460.0, None, None);
        assert!(changed.appmove_evidence_rect(&key).is_none());

        for pending in [Some(0), Some(199), Some(200), Some(usize::MAX)] {
            state.pending_move_idx = pending;
            assert!(build_scene(&state, 640.0, 460.0, None, None)
                .appmove_evidence_edge(false)
                .is_none());
        }
        state.pending_move_idx = None;
        state.apps_busy = true;
        assert!(build_scene(&state, 640.0, 460.0, None, None)
            .appmove_evidence_edge(false)
            .is_none());
        state.apps_busy = false;
        for sub in [AppSubTab::UnusedAndManage, AppSubTab::PersonalFolders] {
            state.app_subtab = sub;
            assert!(build_scene(&state, 640.0, 460.0, None, None)
                .appmove_evidence_edge(false)
                .is_none());
        }
        state.app_subtab = AppSubTab::Move;
        state.apps.clear();
        assert!(build_scene(&state, 640.0, 460.0, None, None)
            .appmove_evidence_edge(false)
            .is_none());
    }

    #[test]
    fn appmove_confirmation_reveal_is_keyed_to_actual_rendered_index() {
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::AppMove;
        state.app_subtab = AppSubTab::Move;
        let template = state.apps[0].clone();
        state.apps = (0..201)
            .map(|idx| fadda_mover::DetectedApp {
                id: format!("synthetic-{idx}"),
                name: format!("Fixture {idx}"),
                drive_letter: "C".into(),
                is_moved: false,
                ..template.clone()
            })
            .collect();
        state.appmove_target_drive = "G".into();
        for (width, height) in [(640.0, 460.0), (820.0, 560.0), (1060.0, 720.0)] {
            state.set_current_scroll(0.0);
            state.pending_move_idx = None;
            let no_review = build_scene(&state, width, height, None, None);
            assert_eq!(no_review.reveal_appmove_confirmation(199), None);

            state.pending_move_idx = Some(199);
            let initial = build_scene(&state, width, height, None, None);
            assert_eq!(initial.reveal_appmove_confirmation(198), None);
            let scroll = initial
                .reveal_appmove_confirmation(199)
                .expect("rendered capped-list review");
            assert!(scroll > 0.0 && scroll <= initial.max_scroll);
            state.set_current_scroll(scroll);
            let revealed = build_scene(&state, width, height, None, None);
            let (idx, card) = revealed.appmove_confirmation_card.unwrap();
            assert_eq!(idx, 199);
            assert!(card.y >= revealed.content_viewport.y + 8.0 - 0.001);
            assert!(card.bottom() <= revealed.content_viewport.bottom() - 8.0 + 0.001);
            assert_eq!(revealed.reveal_appmove_confirmation(199), Some(scroll));
            let confirm = UiAction::ConfirmMoveApp(199);
            let hit = revealed.hits.iter().find(|h| h.action == confirm).unwrap();
            assert_eq!(
                revealed.hit_test(hit.rect.x + 2.0, hit.rect.y + 2.0),
                Some(&confirm)
            );
            assert!(revealed.keyboard_target(&confirm).is_none());

            // A valid app index outside the displayed 200-row cap has no card
            // in the ordinary list; neither does an out-of-range pending index.
            for hidden in [200, usize::MAX] {
                state.pending_move_idx = Some(hidden);
                state.set_current_scroll(0.0);
                let absent = build_scene(&state, width, height, None, None);
                assert_eq!(absent.reveal_appmove_confirmation(hidden), None);
                assert!(absent.appmove_confirmation_card.is_none());
                assert!(!absent
                    .hits
                    .iter()
                    .any(|hit| matches!(hit.action, UiAction::ConfirmMoveApp(_))));
            }
            state.pending_move_idx = Some(0);
            state.app_subtab = AppSubTab::PersonalFolders;
            let other = build_scene(&state, width, height, None, None);
            assert_eq!(other.reveal_appmove_confirmation(0), None);
            state.app_subtab = AppSubTab::Move;
        }
    }

    #[test]
    fn appmove_walks_from_local_destination_to_explicit_app_review() {
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), false);
        state.tab = ActiveTab::AppMove;
        let prototype = state.drives[0].clone();
        state.drives = ('A'..='J')
            .map(|letter| fadda_core::drives::NativeDriveInfo {
                letter: letter.to_string(),
                ..prototype.clone()
            })
            .collect();
        let build = |state: &AppState| build_scene(state, 640.0, 500.0, None, None);

        fn pointer_for<'a>(scene: &'a Scene, action: &UiAction) -> &'a HitRegion {
            let hit = scene.hits.iter().find(|hit| &hit.action == action).unwrap();
            assert_eq!(
                scene.hit_test(hit.rect.x + 2.0, hit.rect.y + 2.0),
                Some(action)
            );
            hit
        }
        fn run_rect(scene: &Scene, word: &str, rtl_expected: bool) -> Rect {
            scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text, rect, rtl, ..
                    } if text == word && *rtl == rtl_expected => Some(*rect),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing AppMove run: {word}"))
        }

        let ready = build(&state);
        run_rect(&ready, "بين أقراص الكمبيوتر ده، مش لجهاز تاني.", true);
        let choice = run_rect(&ready, "١. اختار وجهة النقل", true);
        let heading = run_rect(&ready, "٢. اختار برنامج وراجع النقل", true);
        let drives: Vec<_> = state
            .drives
            .iter()
            .map(|d| pointer_for(&ready, &UiAction::SelectAppMoveTarget(d.letter.clone())).rect)
            .collect();
        assert!(drives.windows(2).any(|pair| pair[0].y != pair[1].y));
        for (i, rect) in drives.iter().enumerate() {
            assert!(rect.y >= choice.bottom() && rect.bottom() < heading.y);
            assert!(ready.content_viewport.contains(rect.x, rect.y));
            assert!(ready.content_viewport.contains(rect.right(), rect.bottom()));
            assert!(drives[..i]
                .iter()
                .all(|other| rect.intersect(*other).is_none()));
        }
        let review = pointer_for(&ready, &UiAction::RequestMoveApp(0)).rect;
        assert!(heading.bottom() < review.y);
        assert!(!ready
            .hits
            .iter()
            .any(|hit| matches!(hit.action, UiAction::ConfirmMoveApp(_))));

        // Open the exact pending state requested by the existing pointer action.
        state.pending_move_idx = Some(0);
        let pending = build(&state);
        let prompt = run_rect(&pending, "٣. اتأكد من البرنامج والوجهة", true);
        let old_drive = run_rect(&pending, "القرص الحالي", true);
        let new_drive = run_rect(&pending, "الوجهة المختارة", true);
        let c = run_rect(&pending, "C:", false);
        // Separate LTR drive value in confirmation (not the earlier policy label/pill).
        let g = pending
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: false,
                    ..
                } if text == "G:" && rect.y >= new_drive.bottom() => Some(*rect),
                _ => None,
            })
            .unwrap();
        assert!(review.y >= prompt.y && review.y < prompt.bottom());
        assert!(old_drive.x >= new_drive.right());
        assert_eq!(c.y, drives[2].y, "first C run is the destination selector");
        assert!(pending.cmds.iter().any(|cmd| matches!(cmd, DrawCmd::Text {
            text, rect, rtl: false, ..
        } if text == "C:" && rect.y == g.y && rect.x > g.x)));

        state.set_current_scroll(pending.max_scroll.min(130.0));
        let scrolled = build(&state);
        let confirm = pointer_for(&scrolled, &UiAction::ConfirmMoveApp(0)).rect;
        let cancel = pointer_for(&scrolled, &UiAction::CancelMoveApp).rect;
        assert!(confirm.right() < cancel.x && confirm.h == 34.0);

        state.apps_busy = true;
        state.set_current_scroll(0.0);
        let busy = build(&state);
        assert!(!busy
            .hits
            .iter()
            .any(|hit| matches!(hit.action, UiAction::ConfirmMoveApp(_))));
    }

    #[test]
    fn appmove_destination_badge_reports_volume_free_not_caller_headroom() {
        use fadda_core::drives::NativeDriveInfo;

        const GIB: u64 = 1024 * 1024 * 1024;
        const LABEL: &str = "فراغ القرص";
        const NOTE: &str = "المتاح لك غير مقاس";
        const UNKNOWN: &str = "المساحة مش معروفة";
        let scenarios = [
            // Fabricated API sample: caller headroom 7, caller total 60,
            // volume free 30 GiB. Only total/free survive in NativeDriveInfo.
            (60 * GIB, 30 * GIB, 30 * GIB, Some("30.00 GB")),
            (128 * GIB, 0, 129 * GIB, Some("129.00 GB")),
            (128 * GIB, 128 * GIB, 0, Some("0 B")),
            (0, 0, 0, None),
            (0, 0, 30 * GIB, None),
        ];

        for width in [640.0, 820.0, 1060.0] {
            for subtab in [
                AppSubTab::Move,
                AppSubTab::PersonalFolders,
                AppSubTab::UnusedAndManage,
            ] {
                let mut state = AppState::demo_preview("synthetic".into(), false);
                state.tab = ActiveTab::AppMove;
                state.app_subtab = subtab;
                state.appmove_target_drive = "G".into();
                let mut baseline_actions = None;
                for (total_bytes, used_bytes, free_bytes, expected) in scenarios {
                    state.drives = vec![NativeDriveInfo {
                        letter: "G".into(),
                        label: "Fixture drive".into(),
                        filesystem: "NTFS".into(),
                        drive_type: "Fixed".into(),
                        total_bytes,
                        used_bytes,
                        free_bytes,
                        is_system_drive: false,
                    }];
                    let scene = build_scene(&state, width, 720.0, None, None);
                    let actions: Vec<_> = scene
                        .hits
                        .iter()
                        .map(|hit| (hit.action.clone(), hit.rect))
                        .collect();
                    if let Some(ref baseline) = baseline_actions {
                        assert_eq!(baseline, &actions);
                    } else {
                        baseline_actions = Some(actions);
                    }
                    let find = |word: &str, rtl_expected: bool| {
                        scene.cmds.iter().find_map(|cmd| match cmd {
                            DrawCmd::Text {
                                text, rect, rtl, ..
                            } if text == word && *rtl == rtl_expected => Some(*rect),
                            _ => None,
                        })
                    };
                    assert!(find("المتاح على الوجهة", true).is_none());
                    let target_action = UiAction::SelectAppMoveTarget("G".into());
                    let target = scene
                        .hits
                        .iter()
                        .find(|hit| hit.action == target_action)
                        .expect("target remains selectable")
                        .rect;
                    assert_eq!(
                        scene.hit_test(target.x + 2.0, target.y + 2.0),
                        Some(&target_action)
                    );
                    let label = find(LABEL, true).expect("volume-wide free label");
                    let marker_rect = Rect::new(label.x - 30.0, label.y, 26.0, 16.0);
                    assert!(scene.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::Text { text, rect, rtl: false, .. }
                            if text == "G:" && *rect == marker_rect
                    )));
                    assert_eq!(
                        scene.hit_test(marker_rect.x + 2.0, marker_rect.y + 2.0),
                        None
                    );
                    if let Some(expected) = expected {
                        let note = find(NOTE, true).expect("caller headroom not measured");
                        let value = scene
                            .cmds
                            .iter()
                            .find_map(|cmd| match cmd {
                                DrawCmd::Text {
                                    text,
                                    rect,
                                    rtl: false,
                                    ..
                                } if text == expected
                                    && rect.x == marker_rect.x
                                    && rect.y > label.y =>
                                {
                                    Some(*rect)
                                }
                                _ => None,
                            })
                            .expect("recorded volume-free value");
                        assert!(label.bottom() <= value.y && value.bottom() <= note.y);
                        assert!(note.bottom() <= target.y);
                        for rect in [label, note, value] {
                            assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
                        }
                        assert!(find(UNKNOWN, true).is_none());
                        assert!(!scene.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::Text { text, rect, rtl: false, .. }
                                if text == "7.00 GB" && rect.x == marker_rect.x
                                    && rect.y >= label.y && rect.bottom() <= note.bottom()
                        )));
                    } else {
                        let unknown = find(UNKNOWN, true).expect("unavailable capacity label");
                        assert_eq!(scene.content_viewport.intersect(unknown), Some(unknown));
                        assert!(find(NOTE, true).is_none());
                        assert!(label.bottom() <= unknown.y);
                        assert!(!scene.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::Text { text, rect, rtl: false, .. }
                                if (text == "30.00 GB" || text == "0 B")
                                    && rect.x == unknown.x && rect.y == unknown.y
                        )));
                    }
                }
            }
        }
        println!(
            "APPMOVE_VOLUME_FREE_BADGE quota_7_60_30=true unknown_not_zero=true actions_geometry_unchanged=true three_subtabs_three_widths=true no_worker=true"
        );
    }

    #[test]
    fn appmove_selected_free_volume_letter_is_distinct_from_the_g_policy() {
        use crate::state::archive_test_drive;

        const GIB: u64 = 1024 * 1024 * 1024;
        for width in [640.0, 820.0, 1060.0] {
            for subtab in [
                AppSubTab::Move,
                AppSubTab::PersonalFolders,
                AppSubTab::UnusedAndManage,
            ] {
                let mut state = AppState::demo_preview("synthetic".into(), false);
                state.tab = ActiveTab::AppMove;
                state.app_subtab = subtab;
                for (recorded, selected, include_g, known) in [
                    ("H", "G", true, true),
                    ("H", "H", true, true),
                    ("h", "H", true, true),
                    ("h", "H", false, true),
                    ("h", "H", true, false),
                    ("H", "Z", true, true),
                ] {
                    state.drives = vec![archive_test_drive(recorded)];
                    state.drives[0].total_bytes = if known { 60 * GIB } else { 0 };
                    state.drives[0].free_bytes = 7 * GIB;
                    if include_g {
                        let mut g = archive_test_drive("G");
                        g.total_bytes = 60 * GIB;
                        g.free_bytes = 30 * GIB;
                        state.drives.push(g);
                    }
                    state.appmove_target_drive = selected.into();
                    let scene = build_scene(&state, width, 720.0, None, None);
                    let caption = if subtab == AppSubTab::UnusedAndManage {
                        "وجهة نقل البرامج والمجلدات"
                    } else {
                        "١. اختار وجهة النقل"
                    };
                    let find = |word: &str, rtl_expected: bool| {
                        scene.cmds.iter().find_map(|cmd| match cmd {
                            DrawCmd::Text {
                                text, rect, rtl, ..
                            } if text == word && *rtl == rtl_expected => Some(*rect),
                            _ => None,
                        })
                    };
                    let heading = find(caption, true).expect("unchanged target heading");
                    let x = heading.x - 16.0;
                    let y = heading.y - 8.0;
                    let w = heading.w + 32.0;
                    let gate_w = (w - 146.0).min(220.0);
                    let gate_x = x + w - 16.0 - gate_w;
                    let policy_rect = Rect::new(gate_x, y + 36.0, 34.0, 19.0);
                    assert!(scene.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::Text { text, rect, rtl: false, .. }
                            if text == "G:" && *rect == policy_rect
                    )));
                    let policy = if !include_g {
                        "قرص النقل المسموح مش ظاهر"
                    } else if selected != "G" {
                        "اختار القرص المسموح"
                    } else {
                        "النقل مسموح إلى"
                    };
                    assert_eq!(
                        find(policy, true),
                        Some(Rect::new(gate_x + 36.0, y + 36.0, gate_w - 36.0, 19.0))
                    );

                    let marker = Rect::new(x + 16.0, y + 6.0, 26.0, 16.0);
                    let label = Rect::new(x + 46.0, y + 6.0, 82.0, 16.0);
                    let value = Rect::new(x + 16.0, y + 23.0, 102.0, 19.0);
                    let unknown = Rect::new(x + 16.0, y + 36.0, 102.0, 19.0);
                    let selected_record = state
                        .drives
                        .iter()
                        .find(|d| d.letter.eq_ignore_ascii_case(selected));
                    let at_rect = |rect: Rect| {
                        scene.cmds.iter().find_map(|cmd| match cmd {
                            DrawCmd::Text {
                                text, rect: r, rtl, ..
                            } if *r == rect => Some((text.as_str(), *rtl)),
                            _ => None,
                        })
                    };
                    if let Some(d) = selected_record {
                        let exact = format!("{}:", d.letter);
                        assert_eq!(at_rect(marker), Some((exact.as_str(), false)));
                        assert_eq!(at_rect(label), Some(("فراغ القرص", true)));
                        assert_eq!(scene.hit_test(marker.x + 2.0, marker.y + 2.0), None);
                        assert_eq!(scene.hit_test(label.x + 2.0, label.y + 2.0), None);
                        assert!(marker.intersect(label).is_none());
                        assert!(label.right() < policy_rect.x);
                        if d.total_bytes == 0 {
                            assert_eq!(at_rect(unknown), Some(("المساحة مش معروفة", true)));
                            assert_eq!(at_rect(value), None);
                            assert!(find("المتاح لك غير مقاس", true).is_none());
                        } else {
                            let expected = if selected == "G" {
                                "30.00 GB"
                            } else {
                                "7.00 GB"
                            };
                            assert_eq!(at_rect(value), Some((expected, false)));
                            assert!(find("المتاح لك غير مقاس", true).is_some());
                        }
                    } else {
                        assert_eq!(at_rect(marker), None);
                        assert_eq!(at_rect(label), None);
                        assert_eq!(at_rect(value), None);
                        assert_eq!(at_rect(unknown), None);
                    }

                    let cols = (((w - 32.0 + 6.0) / 52.0).floor() as usize).max(1);
                    for (i, d) in state.drives.iter().enumerate() {
                        let action = UiAction::SelectAppMoveTarget(d.letter.clone());
                        let expected = Rect::new(
                            x + w - 16.0 - 46.0 - (i % cols) as f32 * 52.0,
                            y + 60.0 + (i / cols) as f32 * 38.0,
                            46.0,
                            32.0,
                        );
                        let hit = scene.hits.iter().find(|hit| hit.action == action).unwrap();
                        assert_eq!(hit.rect, expected);
                        assert_eq!(
                            scene.hit_test(expected.x + 2.0, expected.y + 2.0),
                            Some(&action)
                        );
                    }
                    assert_eq!(state.appmove_target_drive, selected);
                    assert_eq!(
                        scene
                            .hits
                            .iter()
                            .filter(|hit| matches!(hit.action, UiAction::SelectAppMoveTarget(_)))
                            .count(),
                        state.drives.len()
                    );
                }
            }
        }
    }

    #[test]
    fn installed_app_size_preserves_source_in_both_native_rows() {
        for width in [640.0, 1060.0] {
            for subtab in [AppSubTab::Move, AppSubTab::UnusedAndManage] {
                for (origin, bytes, label, has_bytes) in [
                    (AppSizeOrigin::ObservedFolder, 4096, "مرصود بالمجلد", true),
                    (AppSizeOrigin::InstallerEstimate, 4096, "تقدير المُثبّت", true),
                    (AppSizeOrigin::MoveRecord, 4096, "من سجل النقل", true),
                    (AppSizeOrigin::InstallerEstimate, 0, "تقدير المُثبّت", true),
                    (AppSizeOrigin::Unavailable, 0, "الحجم غير متاح", false),
                ] {
                    let mut state = AppState::demo_preview(r"G:\FaddaData".into(), false);
                    state.tab = ActiveTab::AppMove;
                    state.app_subtab = subtab;
                    let mut app = state.apps[0].clone();
                    app.size_bytes = bytes;
                    app.size_origin = origin;
                    app.is_moved = origin == AppSizeOrigin::MoveRecord;
                    // The label reports the stored observation, not a fresh
                    // measurement or an inference from the recorded file count.
                    app.file_count = 0;
                    state.apps = vec![app.clone()];
                    state.all_apps = vec![app];

                    let scene = build_scene(&state, width, 720.0, None, None);
                    let label_rect = scene
                        .cmds
                        .iter()
                        .find_map(|cmd| match cmd {
                            DrawCmd::Text {
                                text,
                                rect,
                                rtl: true,
                                ..
                            } if text == label => Some(*rect),
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("missing {label}, {subtab:?}, {width} DIP"));
                    assert!(scene.content_viewport.contains(label_rect.x, label_rect.y));
                    assert!(scene
                        .content_viewport
                        .contains(label_rect.right(), label_rect.bottom()));

                    let rendered_value = format_bytes_human(bytes);
                    let value_rect = scene.cmds.iter().find_map(|cmd| match cmd {
                        DrawCmd::Text {
                            text,
                            rect,
                            rtl: false,
                            ..
                        } if text == &rendered_value
                            && rect.x == label_rect.x
                            && rect.w == label_rect.w =>
                        {
                            Some(*rect)
                        }
                        _ => None,
                    });
                    assert_eq!(value_rect.is_some(), has_bytes);
                    if let Some(value_rect) = value_rect {
                        assert!(value_rect.bottom() <= label_rect.y);
                    }
                }
            }
        }
    }

    #[test]
    fn appmove_personal_folders_keep_direct_action_and_manage_stays_disabled() {
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), false);
        state.tab = ActiveTab::AppMove;
        state.app_subtab = AppSubTab::PersonalFolders;
        let build = |state: &AppState| build_scene(state, 640.0, 500.0, None, None);

        let folders = build(&state);
        assert!(folders
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. }
            if text == "زر «نقل المجلد» بيبدأ النقل للوجهة المختارة مباشرة.")));
        assert!(folders
            .hits
            .iter()
            .any(|hit| matches!(hit.action, UiAction::MovePersonalFolder(_))));
        assert!(!folders
            .hits
            .iter()
            .any(|hit| matches!(hit.action, UiAction::ConfirmMoveApp(_))));

        state.appmove_target_drive = "C".into();
        let blocked = build(&state);
        assert!(!blocked
            .hits
            .iter()
            .any(|hit| matches!(hit.action, UiAction::MovePersonalFolder(_))));

        state.app_subtab = AppSubTab::UnusedAndManage;
        let manage = build(&state);
        assert!(!manage.hits.iter().any(|hit| matches!(
            hit.action,
            UiAction::UninstallApp(_) | UiAction::RepairApp(_)
        )));
    }

    #[test]
    fn archive_payload_receipt_is_distinct_from_listed_container_bytes_and_headroom() {
        use crate::state::WorkerEvent;
        use fadda_mover::{BackupArchiveSummary, BackupOutcome};

        const PAYLOAD: &str = "حجم الملفات المنطقي في آخر عملية";
        const CONTAINER: &str = "حجم ملف النسخة";
        const UNMEASURED: &str = "المساحة المطلوبة للاستعادة مش مقاسة";
        let mut state = AppState::new(r"G:\FaddaData".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_loaded = true;
        let archive_path = PathBuf::from(r"G:\FaddaData\backups\capture.faddabak");
        let listed = BackupArchiveSummary {
            archive_path: archive_path.clone(),
            label: "نسخة تجريبية".into(),
            created_unix: 0,
            entry_count: 1,
            archive_bytes: 8 * 1024 * 1024,
        };
        state.backups = vec![listed.clone()];
        let measure = |scene: &Scene, value: &str, direction: bool| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text, rect, rtl, ..
                } if text == value && *rtl == direction => Some(*rect),
                _ => None,
            })
        };
        let build = |state: &AppState| build_scene(state, 640.0, 560.0, None, None);

        let initial = build(&state);
        assert!(measure(&initial, CONTAINER, true).is_some());
        assert!(measure(&initial, "8.0 MB", false).is_some());
        assert!(measure(&initial, UNMEASURED, true).is_some());
        assert!(measure(&initial, PAYLOAD, true).is_none());
        assert!(measure(&initial, "0 B", false).is_none());

        for (logical_bytes, value) in [(256, "256 B"), (0, "0 B")] {
            state.apply_event(WorkerEvent::BackupDone {
                result: Ok(BackupOutcome {
                    archive_path: archive_path.clone(),
                    files_processed: 1,
                    total_bytes: logical_bytes,
                    message_ar: "عملية نسخة تجريبية".into(),
                }),
                backups: vec![listed.clone()],
            });
            let complete = build(&state);
            let caption = measure(&complete, PAYLOAD, true).unwrap();
            let amount = measure(&complete, value, false).unwrap();
            let raw_size = measure(&complete, "8.0 MB", false).unwrap();
            let container = measure(&complete, CONTAINER, true).unwrap();
            assert_eq!(caption.y, amount.y);
            assert!(amount.right() < caption.x && caption.bottom() < container.y);
            assert!(container.bottom() <= raw_size.y);
            assert!(caption.right() <= complete.content_viewport.right());
            assert!(measure(&complete, UNMEASURED, true).is_some());
        }

        state.transfer_busy = true;
        assert!(measure(&build(&state), PAYLOAD, true).is_none());
        state.transfer_busy = false;
        state.transfer_subtab = TransferSubTab::LanTransfer;
        assert!(measure(&build(&state), PAYLOAD, true).is_none());
        state.transfer_subtab = TransferSubTab::BackupRestore;
        state.apply_event(WorkerEvent::BackupDone {
            result: Err("فشلت العملية".into()),
            backups: vec![listed],
        });
        assert!(measure(&build(&state), PAYLOAD, true).is_none());
    }

    #[test]
    fn archive_create_receipt_keeps_returned_file_separate_from_future_paths() {
        use crate::state::WorkerEvent;
        use fadda_mover::BackupOutcome;

        const SAVED: &str = r"H:\Fixture\نسخة محلية\sentinel.faddabak";
        const ROLE: &str = "ملف النسخة اللي اتحفظ";
        const PROPOSED: &str = "مكان مقترح للنسخة";
        const APPROVED: &str = "مكان حفظ النسخة الجاية";
        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_loaded = true;
        state.appmove_target_drive = "H".into();
        let build = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let shows_receipt = |state: &AppState| {
            build(state).cmds.iter().any(
                |cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == ROLE || text == SAVED),
            )
        };
        let created = || WorkerEvent::BackupDone {
            result: Ok(BackupOutcome {
                archive_path: PathBuf::from(SAVED),
                files_processed: 1,
                total_bytes: 128,
                message_ar: "اتحفظت نسخة ملفات.".into(),
            }),
            backups: vec![],
        };

        assert!(!shows_receipt(&state));
        // A late completion belongs to Archive, not the now-visible LAN pane.
        state.transfer_subtab = TransferSubTab::LanTransfer;
        state.apply_event(created());
        assert!(!shows_receipt(&state));
        state.transfer_subtab = TransferSubTab::BackupRestore;
        state.appmove_target_drive = "K".into();
        state.apply_drives(
            vec![
                crate::state::archive_test_drive("C"),
                crate::state::archive_test_drive("K"),
            ],
            false,
        );
        assert!(state.archive_reviewed_target().is_none());
        state.apply_event(WorkerEvent::TransferHubLoaded {
            backups: vec![],
            keys: vec![],
        });

        // Reveal the prior receipt and prospective path together at the minimum client size.
        state.set_current_scroll(80.0);
        let complete = build(&state);
        let find = |scene: &Scene, name: &str, direction: bool| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text, rect, rtl, ..
                } if text == name && *rtl == direction => Some(*rect),
                _ => None,
            })
        };
        let role = find(&complete, ROLE, true).expect("completed archive role");
        let file =
            find(&complete, SAVED, false).expect("exact completed archive filename in LTR run");
        let prospective = find(&complete, PROPOSED, true).expect("unapproved candidate label");
        assert_eq!((prospective.w, prospective.h), (144.0, 19.0));
        assert_eq!(
            complete.content_viewport.intersect(prospective),
            Some(prospective)
        );
        assert!(find(&complete, APPROVED, true).is_none());
        assert!(complete
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::ConfirmArchiveTarget("K".into())));
        assert!(!complete
            .hits
            .iter()
            .any(|hit| matches!(&hit.action, UiAction::CreatePersonalBackup(_))));
        if cfg!(windows) {
            let next_dir = find(&complete, r"K:\FaddaData\backups", false).unwrap();
            assert!(prospective.bottom() <= next_dir.y);
        }
        let list_scope = find(
            &complete,
            "مفيش نسخ ظاهرة في القائمة. دي بتدور في المجلد ده بس.",
            true,
        )
        .unwrap();
        let list_path = Path::new(&state.storage_root_display).join("backups");
        assert!(complete.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, rect, rtl: false, .. }
                if text == list_path.to_string_lossy().as_ref() && rect.y >= list_scope.bottom()
        )));
        assert!(role.bottom() <= file.y && file.bottom() <= prospective.y);
        assert!(prospective.bottom() <= list_scope.y);
        assert_eq!(complete.content_viewport.intersect(file), Some(file));
        assert!(!complete
            .hits
            .iter()
            .any(|hit| matches!(hit.action, UiAction::RestoreBackup(_, _))));

        state.confirm_archive_destination("K");
        let approved = build(&state);
        assert_eq!(find(&approved, APPROVED, true), Some(prospective));
        assert_eq!(find(&approved, SAVED, false), Some(file));
        assert!(find(&approved, PROPOSED, true).is_none());
        assert!(approved
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::CreatePersonalBackup("K".into())));
        assert!(!approved
            .hits
            .iter()
            .any(|hit| matches!(&hit.action, UiAction::ConfirmArchiveTarget(_))));

        state.transfer_busy = true;
        assert!(!shows_receipt(&state));
        state.apply_event(WorkerEvent::BackupDone {
            result: Err("تعذّر الحفظ.".into()),
            backups: vec![],
        });
        assert!(!shows_receipt(&state));
        assert_eq!(
            state.displayed_transfer_status().unwrap().tone,
            StatusTone::Error
        );
    }

    #[test]
    fn archive_handoff_guidance_requires_current_created_receipt_and_stays_after_hero() {
        use crate::state::WorkerEvent;
        use fadda_mover::BackupOutcome;
        const SAVED: &str = r"H:\Source\saved.faddabak";
        let mut state = AppState::new(r"G:\SourceFixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_loaded = true;
        state.appmove_target_drive = "K".into();
        state.apply_drives(
            vec![
                crate::state::archive_test_drive("C"),
                crate::state::archive_test_drive("K"),
            ],
            false,
        );
        state.confirm_archive_destination("K");
        let build = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let find = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } if text == expected => Some(*rect),
                _ => None,
            })
        };
        let has_guide = |state: &AppState| find(&build(state), ARCHIVE_HANDOFF_TITLE).is_some();
        let created = || WorkerEvent::BackupDone {
            result: Ok(BackupOutcome {
                archive_path: PathBuf::from(SAVED),
                files_processed: 1,
                total_bytes: 128,
                message_ar: "اتحفظت نسخة ملفات.".into(),
            }),
            backups: vec![],
        };
        assert!(!has_guide(&state));
        state.transfer_subtab = TransferSubTab::LanTransfer;
        state.apply_event(created());
        assert!(!has_guide(&state));
        state.transfer_subtab = TransferSubTab::BackupRestore;
        assert!(has_guide(&state));
        let top = build(&state);
        let file = find(&top, SAVED).expect("actual created file receipt");
        let hero = find(&top, "اعمل نسخة من ملفاتك").expect("existing Create hero");
        let future = find(&top, "مكان حفظ النسخة الجاية").expect("separate future path label");
        let title = find(&top, ARCHIVE_HANDOFF_TITLE).expect("contextual next step");
        let restore = find(&top, "استعد من نسخة موجودة").expect("existing restore heading");
        assert!(file.bottom() <= hero.y && future.bottom() <= title.y);
        let last = find(&top, ARCHIVE_HANDOFF_ROWS[3]).unwrap();
        assert!(title.bottom() < last.y && last.bottom() <= restore.y);

        state.set_current_scroll((title.y - 16.0).clamp(0.0, top.max_scroll));
        let scene = build(&state);
        let title = find(&scene, ARCHIVE_HANDOFF_TITLE).unwrap();
        let mut previous = title.bottom();
        assert_eq!(scene.content_viewport.intersect(title), Some(title));
        for text in ARCHIVE_HANDOFF_ROWS {
            let rect = find(&scene, text).expect("all manual steps remain available");
            assert!(previous <= rect.y);
            assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
            previous = rect.bottom();
        }
        let guidance = Rect::new(
            title.x - 16.0,
            title.y - 8.0,
            title.w + 32.0,
            previous - title.y + 16.0,
        );
        assert!(scene
            .hits
            .iter()
            .all(|hit| hit.rect.intersect(guidance).is_none()));
        assert!(scene
            .keyboard_targets
            .iter()
            .all(|hit| hit.rect.intersect(guidance).is_none()));

        // Stage16 puts the destination and unchanged Create action AFTER
        // optional source preview. The handoff remains after both.
        state.set_current_scroll(0.0);
        let (tx, rx) = std::sync::mpsc::channel();
        state.request_archive_source_paths(&tx);
        let Ok(crate::state::WorkerCmd::ReviewArchiveSourcePaths { request_id }) = rx.try_recv()
        else {
            panic!("expected synthetic source review request");
        };
        const THIRD: &str = r"K:\Synthetic\صور";
        state.apply_event(WorkerEvent::ArchiveSourcePathsReviewed {
            request_id,
            rows: [
                crate::state::ArchiveSourcePathObservation::ResolvedPathOnly(
                    r"C:\Synthetic\Docs".into(),
                ),
                crate::state::ArchiveSourcePathObservation::Unresolved(
                    crate::state::ArchiveSourcePathIssue::LookupFailed,
                ),
                crate::state::ArchiveSourcePathObservation::ResolvedPathOnly(THIRD.into()),
            ],
        });
        let previewed = build(&state);
        let last_preview = find(&previewed, THIRD).unwrap();
        let destination = find(&previewed, "مكان حفظ النسخة التلقائية").unwrap();
        let create = find(&previewed, "إنشاء نسخة ملفات فقط").unwrap();
        let title = find(&previewed, ARCHIVE_HANDOFF_TITLE).unwrap();
        assert!(last_preview.bottom() <= destination.y && destination.bottom() <= create.y);
        assert!(create.bottom() <= title.y);

        state.transfer_busy = true;
        assert!(!has_guide(&state));
        state.transfer_busy = false;
        for subtab in [
            TransferSubTab::LanTransfer,
            TransferSubTab::DataRescue,
            TransferSubTab::ProductKeys,
        ] {
            state.transfer_subtab = subtab;
            assert!(!has_guide(&state));
        }
        state.transfer_subtab = TransferSubTab::BackupRestore;
        state.apply_event(WorkerEvent::BackupDone {
            result: Err("تعذّر الحفظ.".into()),
            backups: vec![],
        });
        assert!(!has_guide(&state));
        state.apply_event(created());
        assert!(has_guide(&state));
        state.apply_event(WorkerEvent::BackupRestored {
            outcome: BackupOutcome {
                archive_path: PathBuf::from(r"K:\Fixture"),
                files_processed: 1,
                total_bytes: 128,
                message_ar: "اتحفظ ملف.".into(),
            },
            backups: vec![],
        });
        assert!(!has_guide(&state));
    }

    #[test]
    fn archive_search_directory_stays_labeled_separately_from_restore_output_with_rows() {
        let mut state = AppState::new(r"G:\ReceiverFixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_loaded = true;
        state.appmove_target_drive = "H".into();
        state.apply_drives(
            vec![
                crate::state::archive_test_drive("C"),
                crate::state::archive_test_drive("H"),
            ],
            false,
        );
        let list = Path::new(&state.storage_root_display).join("backups");
        let restore_dir = if cfg!(windows) {
            PathBuf::from(r"H:\FaddaRestored")
        } else {
            Path::new(&state.storage_root_display).join("restored")
        };
        let list_display = list.to_string_lossy();
        let restore_display = restore_dir.to_string_lossy();
        assert_ne!(list_display, restore_display);
        let build = |state: &AppState| build_scene(state, 800.0, 500.0, None, None);
        let find = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } if text == expected => Some(*rect),
                _ => None,
            })
        };

        let empty = build(&state);
        let label =
            find(&empty, ARCHIVE_LIST_DIRECTORY_LABEL).expect("configured local search directory");
        let path = find(&empty, &list_display).expect("list folder, even when no rows");
        assert!(label.bottom() <= path.y);
        assert_eq!(empty.content_viewport.intersect(path), Some(path));
        assert!(find(&empty, ARCHIVE_RESTORE_DIRECTORY_LABEL).is_none());
        assert!(find(&empty, ARCHIVE_HANDOFF_TITLE).is_none());

        let listed_path = list.join("existing.faddabak");
        state.backups.push(fadda_mover::BackupArchiveSummary {
            archive_path: listed_path.clone(),
            label: "نسخة تجريبية".into(),
            created_unix: 1,
            entry_count: 1,
            archive_bytes: 128,
        });
        let action = UiAction::RestoreBackup(listed_path, "H".into());
        let proposed = build(&state);
        assert!(proposed.hits.iter().all(|hit| hit.action != action));
        state.confirm_archive_destination("H");
        // Preserve the complete ordinary first-page Restore CTA, not merely
        // the existence of an offscreen action.
        let first_page = build_scene(&state, 820.0, 600.0, None, None);
        let first_button = first_page
            .hits
            .iter()
            .find(|hit| hit.action == action)
            .expect("ordinary first-page Restore remains visible");
        assert_eq!((first_button.rect.w, first_button.rect.h), (118.0, 32.0));
        assert_eq!(
            first_page.content_viewport.intersect(first_button.rect),
            Some(first_button.rect)
        );
        let top = build(&state);
        let list_label = find(&top, ARCHIVE_LIST_DIRECTORY_LABEL).unwrap();
        let list_value = find(&top, &list_display).unwrap();
        let restore_label = find(&top, ARCHIVE_RESTORE_DIRECTORY_LABEL).unwrap();
        let restore_value = find(&top, &restore_display).unwrap();
        assert!(list_label.bottom() <= list_value.y && list_value.bottom() <= restore_label.y);
        assert!(restore_label.bottom() <= restore_value.y);
        assert!(find(&top, ARCHIVE_HANDOFF_TITLE).is_none());
        let restore_button_text = find(&top, "استعادة النسخة").unwrap();
        state.set_current_scroll(
            (restore_button_text.bottom() + 8.0 - top.content_viewport.bottom())
                .clamp(0.0, top.max_scroll),
        );
        let ready = build(&state);
        let button = ready
            .hits
            .iter()
            .find(|hit| hit.action == action)
            .expect("existing exact listed Restore remains reachable")
            .rect;
        assert_eq!((button.w, button.h), (118.0, 32.0));
        assert_eq!(ready.content_viewport.intersect(button), Some(button));
        assert_eq!(
            ready.hit_test(button.x + 4.0, button.y + 4.0),
            Some(&action)
        );

        state.transfer_busy = true;
        let busy = build(&state);
        assert!(find(&busy, ARCHIVE_LIST_DIRECTORY_LABEL).is_some());
        assert!(busy.hits.iter().all(|hit| hit.action != action));
    }

    #[test]
    fn archive_list_minimum_framing_mismatch_is_conservative_and_overflow_safe() {
        let max_records = (u64::MAX - 32) / 77;
        for (length, records, mismatch) in [
            (0, 0, true),
            (31, 0, true),
            (32, 0, false),
            (108, 1, true),
            (109, 1, false),
            (128, 2, true),
            (185, 2, true),
            (186, 2, false),
            (u64::MAX, max_records, false),
            (u64::MAX, max_records + 1, true),
            (u64::MAX, u64::MAX, true),
        ] {
            assert_eq!(
                archive_list_minimum_framing_mismatch(length, records),
                mismatch,
                "length={length}, records={records}"
            );
        }
        // This lower bound omits label bytes and payloads. Satisfying the
        // bound is not a claim of intact or restorable archive contents.
    }

    #[test]
    fn archive_list_detail_text_bounds_preserve_escaped_scalars_and_declared_values() {
        let raw = "ع\u{200f}🙂";
        let escaped = display_fragment(raw);
        assert_eq!(
            bounded_archive_detail_text(raw, escaped.encode_utf16().count()),
            (escaped, false)
        );
        assert_eq!(bounded_archive_detail_text(raw, 2), ("ع".into(), true));
        assert_eq!(bounded_archive_detail_text("🙂x", 2), ("🙂".into(), true));
        let mut row = fadda_mover::BackupArchiveSummary {
            archive_path: PathBuf::from(if cfg!(windows) {
                r"G:\Receiver\first.faddabak"
            } else {
                "/synthetic/first.faddabak"
            }),
            label: "ع".repeat(140),
            created_unix: u64::MAX,
            entry_count: 21,
            archive_bytes: 123_456,
        };
        let fields = archive_list_detail_fields(&row);
        assert_eq!(fields[0].0, "الاسم المقروء من الترويسة (مختصر)");
        assert_eq!(fields[0].1.encode_utf16().count(), 128);
        assert_eq!(fields[1].1, "first.faddabak");
        assert_eq!(fields[3].1, "123456");
        assert_eq!(fields[4].1, "21");
        assert_eq!(fields[5].1, u64::MAX.to_string());

        const FULL: &str = "المسار المقروء من القائمة";
        const SHORT: &str = "بداية المسار (مختصر؛ البقية مش ظاهرة)";
        let prefix = "ع".repeat(254);
        let exact = format!("{prefix}🙂");
        let longer = format!("{exact}x");
        let unfit_scalar_prefix = format!("{prefix}ع");
        let unfit_scalar = format!("{unfit_scalar_prefix}🙂");
        let escaped_prefix = "ع".repeat(248);
        let escaped_exact = format!("{escaped_prefix}\u{200f}");
        let shown_escape = format!("{escaped_prefix}{}", display_fragment("\u{200f}"));
        assert_eq!(shown_escape.encode_utf16().count(), 256);
        let escaped_longer = format!("{escaped_exact}x");
        let unfit_escape_prefix = format!("{escaped_prefix}ع");
        let unfit_escape = format!("{unfit_escape_prefix}\u{200f}");
        for (raw, status, shown) in [
            (exact.as_str(), FULL, exact.as_str()),
            (longer.as_str(), SHORT, exact.as_str()),
            (unfit_scalar.as_str(), SHORT, unfit_scalar_prefix.as_str()),
            (escaped_exact.as_str(), FULL, shown_escape.as_str()),
            (escaped_longer.as_str(), SHORT, shown_escape.as_str()),
            (unfit_escape.as_str(), SHORT, unfit_escape_prefix.as_str()),
        ] {
            row.archive_path = PathBuf::from(raw);
            let fields = archive_list_detail_fields(&row);
            assert_eq!(fields[2], (status, shown.to_string()));
        }
    }

    #[test]
    fn archive_visibility_caveat_follows_settled_rows_without_moving_restore_action() {
        const EMPTY: &str = "رد القائمة وصل؛ مفيش نسخ ظاهرة.\nمش تأكيد إن المجلد فاضي أو مقروء.";
        const ROWS: &str = "لو نسختك مش ظاهرة،\nده مش دليل إن الملف مش موجود.";
        const FILTER: &str =
            "بتظهر ملفات faddabak اللي ترويستها اتقرت بس.\nراجع المجلد وامتداد الملف.";
        let mut state = AppState::new(r"G:\ReceiverFixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.appmove_target_drive = "H".into();
        state.apply_drives(
            vec![
                crate::state::archive_test_drive("C"),
                crate::state::archive_test_drive("H"),
            ],
            false,
        );
        let build = |st: &AppState| build_scene(st, 820.0, 600.0, None, None);
        let find = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } if text == expected => Some(*rect),
                _ => None,
            })
        };
        let absent = |scene: &Scene| {
            [EMPTY, ROWS, FILTER]
                .iter()
                .all(|text| find(scene, text).is_none())
        };
        assert!(absent(&build(&state)));
        state.apply_event(crate::state::WorkerEvent::TransferHubLoaded {
            backups: vec![],
            keys: vec![],
        });
        let empty = build(&state);
        let folder = Path::new(&state.storage_root_display).join("backups");
        let path_rect = find(&empty, &folder.to_string_lossy()).unwrap();
        let note = find(&empty, EMPTY).unwrap();
        let filter = find(&empty, FILTER).unwrap();
        assert!(path_rect.bottom() <= note.y && note.bottom() <= filter.y);
        assert!(find(&empty, ROWS).is_none());
        assert!(!empty
            .hits
            .iter()
            .any(|hit| matches!(hit.action, UiAction::RestoreBackup(_, _))));

        let listed = folder.join("listed.faddabak");
        state.apply_event(crate::state::WorkerEvent::TransferHubLoaded {
            backups: vec![fadda_mover::BackupArchiveSummary {
                archive_path: listed.clone(),
                label: "نسخة تجريبية".into(),
                created_unix: 1,
                entry_count: 1,
                archive_bytes: 128,
            }],
            keys: vec![],
        });
        state.confirm_archive_destination("H");
        let action = UiAction::RestoreBackup(listed.clone(), "H".into());
        let top = build(&state);
        let button = top
            .hits
            .iter()
            .find(|hit| hit.action == action)
            .unwrap()
            .rect;
        assert_eq!((button.w, button.h), (118.0, 32.0));
        assert_eq!(top.content_viewport.intersect(button), Some(button));
        let listing = find(&top, &listed.to_string_lossy()).unwrap();
        let note = find(&top, ROWS).unwrap();
        let filter = find(&top, FILTER).unwrap();
        assert!(listing.bottom() <= note.y && button.bottom() <= note.y);
        assert!(note.bottom() <= filter.y && find(&top, EMPTY).is_none());
        state.set_current_scroll((note.y - 16.0).clamp(0.0, top.max_scroll));
        let scrolled = build(&state);
        let note = find(&scrolled, ROWS).unwrap();
        let filter = find(&scrolled, FILTER).unwrap();
        assert_eq!(scrolled.content_viewport.intersect(note), Some(note));
        assert_eq!(scrolled.content_viewport.intersect(filter), Some(filter));
        let footer = Rect::new(
            note.x - 16.0,
            note.y - 6.0,
            note.w + 32.0,
            filter.bottom() - note.y + 12.0,
        );
        assert!(scrolled
            .hits
            .iter()
            .all(|hit| hit.rect.intersect(footer).is_none()));
        assert!(scrolled
            .keyboard_targets
            .iter()
            .all(|hit| hit.rect.intersect(footer).is_none()));
        state.set_current_scroll(0.0);

        state.note_transfer_hub_send(true);
        assert!(absent(&build(&state)));
        state.note_transfer_hub_send(false);
        assert!(absent(&build(&state)));
    }

    #[test]
    fn compact_archive_stop_shows_only_the_completed_write_prefix() {
        use crate::state::WorkerEvent;
        use fadda_mover::{ArchiveRestoreError, ArchiveRestoreWritePrefix};

        const CONFLICT: &str = "الاستعادة وقفت: ملف موجود ما اتبدّلش.";
        const UNKNOWN: &str = "الاستعادة وقفت: ملف موجود ما اتبدّلش.\nممكن تلاقي ملفات اتحفظت قبله.";
        let synthetic_path = format!("Selected/{}fixture.txt", "Sample folder/".repeat(20));
        let exact_detail = format!("توقفت الاستعادة: المسار {synthetic_path} موجود بالفعل.");
        const FILES: &str = "ملفات اكتمل طلب كتابتها";
        const BYTES: &str = "حجمها المنطقي فقط";
        const UNREAD: &str = "الناتج ما اتقراش؛ مش مؤكّد إنه ثبت على القرص.";
        let mut state = AppState::new(String::new(), false, false, false);
        state.tab = ActiveTab::Transfer;
        let build = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let event = || WorkerEvent::BackupRestoreFailed {
            error: ArchiveRestoreError::DestinationOccupied(exact_detail.clone()),
            backups: vec![],
        };
        fn run(scene: &Scene, name: &str, direction: bool) -> Option<Rect> {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text, rect, rtl, ..
                } if text == name && *rtl == direction => Some(*rect),
                _ => None,
            })
        }

        let hides_diagnostic = |scene: &Scene| {
            assert!(!scene.cmds.iter().any(|cmd| matches!(
                cmd, DrawCmd::Text { text, .. } if text.contains(&synthetic_path)
            )));
        };
        for (files_written, logical_bytes) in [(0, 0), (1, 0), (2, 0), (2, 37)] {
            state.apply_event_with_archive_prefix(
                event(),
                Some(ArchiveRestoreWritePrefix {
                    files_written,
                    logical_bytes,
                }),
            );
            let scene = build(&state);
            let warning = run(&scene, CONFLICT, true).expect("short path-free conflict");
            hides_diagnostic(&scene);
            let file_label = run(&scene, FILES, true).unwrap();
            let file_value = run(&scene, &files_written.to_string(), false).unwrap();
            let byte_label = run(&scene, BYTES, true).unwrap();
            let byte_value = run(&scene, &format!("{logical_bytes} B"), false).unwrap();
            for rect in [warning, file_label, file_value, byte_label, byte_value] {
                assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
            }
            assert!(warning.bottom() < file_label.y && file_label.bottom() <= byte_label.y);
            assert!(file_value.right() < file_label.x && byte_value.right() < byte_label.x);
            assert_eq!(file_value.y, file_label.y);
            assert_eq!(byte_value.y, byte_label.y);
            let unread = run(&scene, UNREAD, true);
            assert_eq!(unread.is_some(), files_written > 0);
            if let Some(note) = unread {
                assert!(byte_label.bottom() <= note.y);
                assert_eq!(scene.content_viewport.intersect(note), Some(note));
            }
            let later = run(&scene, ARCHIVE_RESTORE_LATER_MEMBER_NOTE, true).unwrap();
            assert!(unread.map_or(byte_label.bottom(), |note| note.bottom()) <= later.y);
            assert_eq!(scene.content_viewport.intersect(later), Some(later));
            assert_eq!(state.displayed_archive_logical_bytes(), None);
            assert!(state.displayed_archive_restore().is_none());
        }

        state.transfer_subtab = TransferSubTab::LanTransfer;
        assert!(run(&build(&state), FILES, true).is_none());
        assert!(run(&build(&state), ARCHIVE_RESTORE_LATER_MEMBER_NOTE, true).is_none());
        state.transfer_subtab = TransferSubTab::BackupRestore;
        state.transfer_busy = true;
        assert!(run(&build(&state), FILES, true).is_none());
        assert!(run(&build(&state), ARCHIVE_RESTORE_LATER_MEMBER_NOTE, true).is_none());

        // Older backends and public worker events have an unknown prefix, not zero.
        state.apply_event(event());
        let unknown = build(&state);
        assert!(run(&unknown, FILES, true).is_none());
        assert!(run(&unknown, ARCHIVE_RESTORE_LATER_MEMBER_NOTE, true).is_none());
        assert!(run(&unknown, UNKNOWN, true).is_some());
        hides_diagnostic(&unknown);

        state.apply_event_with_archive_prefix(
            WorkerEvent::BackupRestoreFailed {
                error: ArchiveRestoreError::Other(exact_detail.clone()),
                backups: vec![],
            },
            Some(ArchiveRestoreWritePrefix {
                files_written: 2,
                logical_bytes: 37,
            }),
        );
        let generic = build(&state);
        assert!(run(&generic, FILES, true).is_none());
        assert!(run(&generic, ARCHIVE_RESTORE_LATER_MEMBER_NOTE, true).is_none());
        assert!(run(&generic, &exact_detail, true).is_some());
    }

    #[test]
    fn compact_archive_zero_records_is_neutral_but_one_empty_file_is_a_restore() {
        use crate::state::WorkerEvent;
        use fadda_mover::BackupOutcome;

        const EMPTY: &str = "مفيش ملفات مسجّلة للاستعادة.";
        const BEFORE: &str = "بيانات الملفات طابقت بصماتها في الأرشيف قبل الحفظ.";
        const UNREAD: &str = "الناتج ما اتقراش تاني.";
        const DEST: &str = r"H:\Fixture\Restored";
        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        let restored = |files_processed| WorkerEvent::BackupRestored {
            outcome: BackupOutcome {
                archive_path: PathBuf::from(DEST),
                files_processed,
                total_bytes: 0,
                message_ar: "synthetic legacy receipt, not UI copy".into(),
            },
            backups: vec![],
        };
        let scene = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let has_text = |scene: &Scene, expected: &str| {
            scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == expected))
        };

        state.apply_event(restored(0));
        let empty = scene(&state);
        let palette = Palette::for_theme(state.theme);
        assert!(empty.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, rect, color, rtl: true, wrap: true, .. }
                if text == EMPTY && *color == palette.info_fg
                    && (rect.w, rect.h) == (324.0, 30.0)
                    && empty.content_viewport.intersect(*rect) == Some(*rect)
        )));
        for unsupported in [
            BEFORE,
            UNREAD,
            "اتحفظ 0 ملف.",
            "مجلد الحفظ",
            DEST,
            ARCHIVE_RESTORE_LATER_MEMBER_NOTE,
        ] {
            assert!(
                !has_text(&empty, unsupported),
                "zero archive records: {unsupported}"
            );
        }

        state.apply_event(restored(1));
        let one_empty_file = scene(&state);
        for evidenced in ["اتحفظ 1 ملف.", BEFORE, UNREAD, DEST] {
            assert!(
                has_text(&one_empty_file, evidenced),
                "one empty file: {evidenced}"
            );
        }
        assert!(!has_text(&one_empty_file, EMPTY));
        assert!(!has_text(
            &one_empty_file,
            ARCHIVE_RESTORE_LATER_MEMBER_NOTE
        ));
        assert!(one_empty_file.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, color, .. }
                if text == "اتحفظ 1 ملف." && *color == palette.success_fg
        )));
    }

    #[test]
    fn compact_archive_restore_shows_the_unread_output_caveat_and_actual_destination_separately() {
        use crate::state::WorkerEvent;
        use fadda_mover::BackupOutcome;

        const DEST: &str = r"H:\Restored Files\مشروع محلي\Documents\Archive checkpoint";
        const COUNT: &str = "اتحفظ 2 ملف.";
        const BEFORE: &str = "بيانات الملفات طابقت بصماتها في الأرشيف قبل الحفظ.";
        const UNREAD: &str = "الناتج ما اتقراش تاني.";
        let build = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let mut state = AppState::new(r"G:\FaddaData".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.apply_event(WorkerEvent::BackupRestored {
            outcome: BackupOutcome {
                archive_path: PathBuf::from(DEST),
                files_processed: 2,
                total_bytes: 16,
                message_ar: "synthetic legacy receipt; do not parse or show".into(),
            },
            backups: vec![],
        });
        assert_eq!(state.displayed_archive_logical_bytes(), Some(16));
        let scene = build(&state);
        let mut previous_bottom = 0.0;
        for (expected, direction) in [(COUNT, true), (BEFORE, true), (UNREAD, true), (DEST, false)]
        {
            let rect = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl,
                        wrap: true,
                        ..
                    } if text == expected && *rtl == direction => Some(*rect),
                    _ => None,
                })
                .expect("distinct archive receipt run");
            assert!(
                rect.y >= previous_bottom,
                "{expected} overlaps earlier receipt text"
            );
            assert_eq!(
                scene.content_viewport.intersect(rect),
                Some(rect),
                "{expected}"
            );
            previous_bottom = rect.bottom();
        }
        let has_restore = |state: &AppState| {
            build(state).cmds.iter().any(|cmd| {
                matches!(
                    cmd, DrawCmd::Text { text, .. } if text == UNREAD || text == DEST
                )
            })
        };
        for sub in [
            TransferSubTab::LanTransfer,
            TransferSubTab::DataRescue,
            TransferSubTab::ProductKeys,
        ] {
            state.transfer_subtab = sub;
            assert!(!has_restore(&state));
        }
        state.transfer_subtab = TransferSubTab::BackupRestore;
        state.transfer_busy = true;
        assert!(!has_restore(&state));
        state.apply_event(WorkerEvent::BackupDone {
            result: Err("archive error stays visible".into()),
            backups: vec![],
        });
        assert!(!has_restore(&state));
        assert_eq!(
            state.displayed_transfer_status().unwrap().text,
            "archive error stays visible"
        );
    }

    #[test]
    fn transfer_outcomes_stay_in_the_origin_tab_when_events_arrive_late() {
        use crate::state::WorkerEvent;
        const CREATED: &str = "اتحفظت نسخة ملفات غير مشفّرة (1 ملف). فضّي ما بعتهاش لجهاز تاني.";
        const ARCHIVE_WARNING: &str = "ملف النسخة غير مشفّر. احفظه في مكان خاص.";
        const LAN_TIMEOUT: &str = "انتهت مهلة انتظار الجهاز المرسل";
        const RESTORED: &str = "تمت الاستعادة من النسخة باء";

        let archive_done = |message: &str| WorkerEvent::BackupDone {
            result: Ok(fadda_mover::BackupOutcome {
                archive_path: PathBuf::from(r"G:\FaddaData\backups\capture.faddabak"),
                files_processed: 1,
                total_bytes: 256,
                message_ar: message.into(),
            }),
            backups: Vec::new(),
        };
        let visible = |st: &AppState, text: &str| {
            build_scene(st, 820.0, 560.0, None, None)
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text: shown, .. } if shown == text))
        };
        let mut st = AppState::new(r"G:\FaddaData".into(), false, false, false);
        st.tab = ActiveTab::Transfer;
        st.transfer_loaded = true;

        st.apply_event(archive_done(CREATED));
        assert!(visible(&st, CREATED));
        assert!(visible(&st, ARCHIVE_WARNING));
        st.transfer_subtab = TransferSubTab::LanTransfer;
        assert!(!visible(&st, CREATED));
        assert!(!visible(&st, ARCHIVE_WARNING));

        // Receive ends after the user has returned to the archive tab.
        st.transfer_busy = true;
        st.transfer_subtab = TransferSubTab::BackupRestore;
        assert!(!visible(&st, CREATED));
        st.apply_event(WorkerEvent::LanReceiveDone(Err(LAN_TIMEOUT.into())));
        assert!(!visible(&st, LAN_TIMEOUT));
        assert!(visible(&st, CREATED));

        // A new archive operation hides the previous terminal outcome; its
        // completion still returns to Archive if the user is elsewhere.
        st.transfer_busy = true;
        assert!(!visible(&st, CREATED));
        st.transfer_subtab = TransferSubTab::LanTransfer;
        assert!(!visible(&st, LAN_TIMEOUT));
        st.apply_event(archive_done(RESTORED));
        assert!(!visible(&st, RESTORED));
        assert!(visible(&st, LAN_TIMEOUT));
        assert_eq!(
            st.displayed_transfer_status().unwrap().tone,
            StatusTone::Warning
        );

        st.transfer_subtab = TransferSubTab::BackupRestore;
        assert!(visible(&st, RESTORED));
        assert!(!visible(&st, CREATED));
        assert_eq!(
            st.displayed_transfer_status().unwrap().tone,
            StatusTone::Success
        );
        for unrelated in [TransferSubTab::DataRescue, TransferSubTab::ProductKeys] {
            st.transfer_subtab = unrelated;
            assert!(!visible(&st, RESTORED));
            assert!(!visible(&st, LAN_TIMEOUT));
        }
    }

    #[test]
    fn data_rescue_destination_metadata_error_replaces_previous_receipt() {
        use crate::state::WorkerEvent;

        const OLD_RECEIPT: &str = "اتنسخ المحتوى الأساسي لـ 1 ملف عادي. ممكن تكون فيه عناصر اتخطّت.";
        const DESTINATION_ERROR: &str = "ما قدرناش نحدد قرص الحفظ G:؛ مفيش نسخ";
        const TARGET: &str = r"G:\FaddaRescue\Old\Documents";

        let mut state = AppState::new(r"G:\FaddaData".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::DataRescue;
        let build = |state: &AppState| build_scene(state, 640.0, 720.0, None, None);
        let visible = |state: &AppState, message: &str| {
            build(state)
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == message))
        };

        state.apply_event(WorkerEvent::RescueDone(Ok(fadda_mover::RescueOutcome {
            copied_files: 1,
            copied_bytes: 19,
            dest_path: TARGET.into(),
            message_ar: format!("{OLD_RECEIPT} الحفظ: {TARGET}"),
        })));
        assert!(visible(&state, OLD_RECEIPT));
        assert!(!visible(&state, DESTINATION_ERROR));
        let scene = build(&state);
        let target_rect = scene
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: false,
                    wrap: true,
                    ..
                } if text == TARGET => Some(*rect),
                _ => None,
            })
            .expect("separate completed destination");
        assert_eq!(
            scene.content_viewport.intersect(target_rect),
            Some(target_rect)
        );
        assert_eq!(
            scene.hit_test(target_rect.x + 2.0, target_rect.y + 2.0),
            None
        );
        state.transfer_subtab = TransferSubTab::ProductKeys;
        assert!(!visible(&state, TARGET));
        assert!(!visible(&state, OLD_RECEIPT));
        state.transfer_subtab = TransferSubTab::DataRescue;

        state.transfer_busy = true;
        assert!(!visible(&state, TARGET));
        assert!(!visible(&state, OLD_RECEIPT));
        state.apply_event(WorkerEvent::RescueDone(Err(DESTINATION_ERROR.into())));
        assert!(!state.transfer_busy);
        assert_eq!(
            state.displayed_transfer_status().unwrap().tone,
            StatusTone::Error
        );
        assert!(visible(&state, DESTINATION_ERROR));
        assert!(!visible(&state, OLD_RECEIPT));
        assert!(!visible(&state, TARGET));
    }

    #[test]
    fn archive_source_path_review_displays_only_observed_paths_and_limitations() {
        use crate::state::{
            ArchiveSourcePathIssue, ArchiveSourcePathObservation, WorkerCmd, WorkerEvent,
        };
        use std::sync::mpsc;

        // All strings are fabricated, not queried or opened. Keep nested
        // components short even in maximum-length lexical path fixtures.
        fn synthetic_path(letter: char, units: usize) -> String {
            let mut path = format!("{letter}:\\مستندات\\");
            let mut remaining = units - path.encode_utf16().count();
            while remaining > 128 {
                path.push_str(&"x".repeat(127));
                path.push('\\');
                remaining -= 128;
            }
            path.push_str(&"x".repeat(remaining));
            assert_eq!(path.encode_utf16().count(), units);
            path
        }

        fn text(scene: &Scene, expected: &str, rtl: bool) -> Option<Rect> {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: direction,
                    ..
                } if text == expected && *direction == rtl => Some(*rect),
                _ => None,
            })
        }

        fn button(scene: &Scene, label: &str) -> Rect {
            let r = text(scene, label, true).expect("exact button label");
            Rect::new(r.x - 8.0, r.y, r.w + 16.0, r.h)
        }

        fn assert_finite(rect: Rect) {
            assert!([rect.x, rect.y, rect.w, rect.h]
                .into_iter()
                .all(f32::is_finite));
            assert!(rect.w > 0.0 && rect.h > 0.0);
        }

        let review = UiAction::ReviewArchiveSourcePaths;
        let confirm = UiAction::ConfirmArchiveTarget("G".into());
        let create = UiAction::CreatePersonalBackup("G".into());
        let unresolved =
            ArchiveSourcePathObservation::Unresolved(ArchiveSourcePathIssue::LookupFailed);
        let mut cases = Vec::new();
        for units in [18, 127, 255, 1024, 4096, 32_767] {
            cases.push([
                ArchiveSourcePathObservation::ResolvedPathOnly(synthetic_path('D', units)),
                unresolved.clone(),
                ArchiveSourcePathObservation::ResolvedPathOnly(synthetic_path('E', 18)),
            ]);
        }
        cases.push([
            ArchiveSourcePathObservation::ResolvedPathOnly(format!(
                r"D:\{}\صور",
                "ع\u{061c}\u{200e}\u{200f}".repeat(16)
            )),
            unresolved.clone(),
            ArchiveSourcePathObservation::ResolvedPathOnly(
                "E:\\ع\u{061c}\u{200e}\u{200f}صور".into(),
            ),
        ]);
        cases.push(std::array::from_fn(|_| unresolved.clone()));
        cases.push(['D', 'E', 'F'].map(|letter| {
            ArchiveSourcePathObservation::ResolvedPathOnly(synthetic_path(letter, 32_767))
        }));

        for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
            let build = |state: &AppState| build_scene(state, width, height, None, None);
            for rows in &cases {
                let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
                state.tab = ActiveTab::Transfer;
                state.apply_drives(
                    vec![
                        crate::state::archive_test_drive("C"),
                        crate::state::archive_test_drive("G"),
                    ],
                    false,
                );
                let (tx, rx) = mpsc::channel();
                let initial = build(&state);
                assert_eq!(
                    button(&initial, "اعتمد قرص الحفظ"),
                    Rect::new(44.0, 302.0, 160.0, 36.0)
                );
                assert!(initial.hits.iter().any(|hit| hit.action == confirm));
                assert!(initial.keyboard_target(&review).is_some());
                assert!(initial.hits.iter().any(|hit| hit.action == review));
                assert!(text(&initial, ARCHIVE_SOURCE_PREVIEW_LIMIT, true).is_none());

                state.request_archive_source_paths(&tx);
                let Ok(WorkerCmd::ReviewArchiveSourcePaths { request_id }) = rx.try_recv() else {
                    panic!("expected only preview request");
                };
                let pending = build(&state);
                let pending_status = text(&pending, "جار تحديد المسارات...", true).unwrap();
                assert!(pending_status.bottom() <= button(&pending, "اعتمد قرص الحفظ").y);
                assert!(text(&pending, ARCHIVE_SOURCE_PREVIEW_AVAILABILITY, true).is_some());
                assert!(!pending.hits.iter().any(|hit| hit.action == review));
                assert!(pending.keyboard_target(&review).is_none());

                state.apply_event(WorkerEvent::ArchiveSourcePathsReviewed {
                    request_id,
                    rows: (*rows).clone(),
                });
                let received = build(&state);
                assert_eq!(state.archive_source_path_rows(), Some(rows));
                let has_direction_marks = rows[2]
                    .display_path()
                    .is_some_and(|path| path.contains('\u{061c}'));
                if has_direction_marks {
                    let expected = r"E:\ع\u{61c}\u{200e}\u{200f}صور";
                    assert!(text(&received, expected, false).is_some());
                    assert!(received.cmds.iter().all(|cmd| !matches!(
                        cmd,
                        DrawCmd::Text { text, .. }
                            if text.contains(['\u{061c}', '\u{200e}', '\u{200f}'])
                    )));
                }
                let disclaimer = text(&received, ARCHIVE_SOURCE_PREVIEW_LIMIT, true).unwrap();
                let availability =
                    text(&received, ARCHIVE_SOURCE_PREVIEW_AVAILABILITY, true).unwrap();
                assert!(disclaimer.bottom() <= availability.y);
                let mut previous_bottom = availability.bottom();
                for ((label, observation), row) in ARCHIVE_SOURCE_LABELS
                    .into_iter()
                    .zip(rows)
                    .zip(ArchivePathRow::ALL)
                {
                    let role = text(&received, label, true).expect("canonical folder label");
                    assert_finite(role);
                    assert!(previous_bottom <= role.y);
                    let status = received
                        .cmds
                        .iter()
                        .find_map(|cmd| match cmd {
                            DrawCmd::Text {
                                text,
                                rect,
                                rtl: true,
                                ..
                            } if text == observation.status_ar() && rect.y >= role.bottom() => {
                                Some(*rect)
                            }
                            _ => None,
                        })
                        .expect("exact path-only or unresolved status");
                    assert_finite(status);
                    previous_bottom = status.bottom();
                    if let Some(path) = observation.display_path() {
                        if let Some(summary) = compact_summary(path) {
                            assert!(text(&received, path, false).is_none());
                            assert!(text(&received, &summary.root, false).is_some());
                            assert!(text(&received, &summary.last_name, false).is_some());
                            let opener = received
                                .archive_path_reader_openers
                                .iter()
                                .find(|(id, source, _)| *id == request_id && *source == row)
                                .unwrap()
                                .2;
                            assert_finite(opener);
                            assert!(previous_bottom <= opener.y);
                            assert!(opener.bottom() - role.y <= 209.0);
                            previous_bottom = opener.bottom();
                        } else {
                            let path_rect = text(&received, &display_fragment(path), false)
                                .expect("exact LTR observation");
                            assert_finite(path_rect);
                            assert!(previous_bottom <= path_rect.y);
                            previous_bottom = path_rect.bottom();
                        }
                    }
                }
                let destination = text(&received, "مكان مقترح للنسخة التلقائية", true).unwrap();
                let confirm_rect = button(&received, "اعتمد قرص الحفظ");
                assert_finite(destination);
                assert!(previous_bottom <= destination.y && destination.bottom() <= confirm_rect.y);
                assert!(received.max_scroll.is_finite());
                assert!(!received.hits.iter().any(|hit| hit.action == create));
                assert!(received.keyboard_target(&confirm).is_none());

                // Open one explicitly shortened observation without changing its original.
                // Reveal against the actual content viewport, then inspect bounded page data.
                if let Some(row) = ArchivePathRow::ALL
                    .into_iter()
                    .find(|row| rows[row.index()].display_path().is_some_and(is_long))
                {
                    assert!(text(&received, ARCHIVE_PATH_SHORTENED, true).is_some());
                    assert!(!state.archive_path_reader_action(
                        request_id + 1,
                        row,
                        None,
                        ArchivePathCommand::Open
                    ));
                    assert!(state.archive_path_reader_action(
                        request_id,
                        row,
                        None,
                        ArchivePathCommand::Open
                    ));
                    let opened = build(&state);
                    assert_eq!(state.archive_source_path_rows(), Some(rows));
                    if has_direction_marks {
                        assert!(opened.cmds.iter().all(|cmd| !matches!(
                            cmd,
                            DrawCmd::Text { text, .. }
                                if text.contains(['\u{061c}', '\u{200e}', '\u{200f}'])
                        )));
                        let caption = "تحكم واتجاه وبعض التشكيل بالصيغة";
                        assert!(text(&opened, caption, true).is_some());
                    }
                    let (id, active_row, card) = opened.archive_path_reader_card.unwrap();
                    assert_eq!((id, active_row), (request_id, row));
                    assert_finite(card);
                    let raw = rows[row.index()].display_path().unwrap();
                    let viewer = state.archive_path_viewer().unwrap();
                    assert_eq!(viewer.reader.current(), 0);
                    for piece in &viewer.reader.page().pieces {
                        assert!(text(
                            &opened,
                            &display_fragment(&raw[piece.start..piece.end]),
                            false
                        )
                        .is_some());
                    }
                    state.set_current_scroll(
                        opened
                            .reveal_archive_path_reader(request_id, row, true)
                            .unwrap(),
                    );
                    let visible = build(&state);
                    assert!(visible
                        .content_viewport
                        .intersect(visible.archive_path_reader_card.unwrap().2)
                        .is_some());
                    let close = UiAction::ArchiveSourcePathReader {
                        request_id,
                        row,
                        page: Some(0),
                        command: ArchivePathCommand::Close,
                    };
                    assert!(visible.keyboard_target(&close).is_some());
                    if state.archive_path_viewer().unwrap().reader.page_count() > 1 {
                        assert!(state.archive_path_reader_action(
                            request_id,
                            row,
                            Some(0),
                            ArchivePathCommand::Last
                        ));
                        assert!(!state.archive_path_reader_action(
                            request_id,
                            row,
                            Some(0),
                            ArchivePathCommand::Close
                        ));
                    }
                    let page = state.archive_path_viewer().unwrap().reader.current();
                    assert!(state.archive_path_reader_action(
                        request_id,
                        row,
                        Some(page),
                        ArchivePathCommand::Close
                    ));
                    assert!(state.archive_path_viewer().is_none());
                    state.set_current_scroll(0.0);
                }

                // The destination is scroll-reachable even after a very long
                // preview. This is numerical scene reachability, not glyph metrics.
                let scroll = (confirm_rect.bottom() + 8.0 - received.content_viewport.bottom())
                    .clamp(0.0, received.max_scroll);
                state.set_current_scroll(scroll);
                let scrolled = build(&state);
                let current = button(&scrolled, "اعتمد قرص الحفظ");
                assert_eq!(scrolled.content_viewport.intersect(current), Some(current));
                assert_eq!(
                    scrolled.hit_test(current.x + current.w * 0.5, current.y + current.h * 0.5),
                    Some(&confirm)
                );
                state.confirm_archive_destination("G");
                let confirmed = build(&state);
                let current = button(&confirmed, "إنشاء نسخة ملفات فقط");
                assert_eq!(confirmed.content_viewport.intersect(current), Some(current));
                assert_eq!(
                    confirmed.hit_test(current.x + current.w * 0.5, current.y + current.h * 0.5),
                    Some(&create)
                );
                assert!(confirmed.keyboard_target(&create).is_none());
                assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));

                if let Some(row) = ArchivePathRow::ALL
                    .into_iter()
                    .find(|row| rows[row.index()].display_path().is_some_and(is_long))
                {
                    assert!(state.archive_path_reader_action(
                        request_id,
                        row,
                        None,
                        ArchivePathCommand::Open
                    ));
                    assert!(state.archive_path_viewer().is_some());
                }
                state.set_navigation_view(ActiveTab::Transfer, TransferSubTab::LanTransfer);
                assert!(!state.archive_source_review_started());
                assert!(state.archive_path_viewer().is_none());
                assert!(text(&build(&state), ARCHIVE_SOURCE_PREVIEW_LIMIT, true).is_none());
            }
        }
    }

    #[test]
    fn compact_archive_explains_file_fidelity_before_create() {
        const NOTE: &str =
            "المحتوى الأساسي للملفات العادية بس. من غير تدفقات بيانات NTFS إضافية أو تواريخ تعديل.";
        const SOURCE: &str =
            "بيجمع الملفات اللي يقدر يقراها تلقائيًا من المستندات وسطح المكتب والصور. انقل ملف النسخة بنفسك.";
        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.appmove_target_drive = "G".into();
        state.apply_drives(
            vec![
                crate::state::archive_test_drive("C"),
                crate::state::archive_test_drive("G"),
            ],
            false,
        );
        let build = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let text_rect = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: true,
                    wrap: true,
                    ..
                } if text == expected => Some(*rect),
                _ => None,
            })
        };
        let test_scope = |scene: &Scene, action: &UiAction| {
            let source = text_rect(scene, SOURCE).expect("automatic source scope shown");
            let note = text_rect(scene, NOTE).expect("file fidelity note shown");
            let empty = text_rect(scene, ARCHIVE_V1_FOLDER_REVIEW_NOTE)
                .expect("dedicated empty-folder limitation shown");
            let warning = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: true,
                        ..
                    } if text == "ملف النسخة غير مشفّر. احفظه في مكان خاص." => {
                        Some(*rect)
                    }
                    _ => None,
                })
                .expect("unencrypted archive warning remains visible");
            let button = scene
                .hits
                .iter()
                .find(|hit| &hit.action == action)
                .expect("scope/destination action available")
                .rect;
            for rect in [source, note, empty, warning] {
                assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
            }
            assert!(source.bottom() <= note.y && note.bottom() <= empty.y);
            assert!(empty.bottom() <= warning.y && warning.bottom() <= button.y);
            assert_eq!(scene.hit_test(empty.right() - 10.0, empty.y + 8.0), None);
            assert_eq!(scene.hit_test(button.x + 4.0, button.y + 4.0), Some(action));
        };

        // The folder limitation is explicit BEFORE the combined scope/target
        // approval, not merely before the subsequent create button.
        assert!(state.archive_reviewed_target().is_none());
        let unreviewed = build(&state);
        test_scope(&unreviewed, &UiAction::ConfirmArchiveTarget("G".into()));
        assert!(unreviewed.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text == "اعتمد قرص الحفظ"
        )));
        assert!(!unreviewed
            .hits
            .iter()
            .any(|hit| matches!(&hit.action, UiAction::CreatePersonalBackup(_))));

        state.confirm_archive_destination("G");
        let reviewed = build(&state);
        test_scope(&reviewed, &UiAction::CreatePersonalBackup("G".into()));
        assert!(reviewed.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text == "إنشاء نسخة ملفات فقط"
        )));
        state.transfer_subtab = TransferSubTab::DataRescue;
        assert!(text_rect(&build(&state), ARCHIVE_V1_FOLDER_REVIEW_NOTE).is_none());
    }

    #[test]
    fn archive_positive_receipts_repeat_file_only_scope_without_false_clone() {
        use crate::state::WorkerEvent;
        use fadda_mover::BackupOutcome;

        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::BackupRestore;
        let visible = |state: &AppState| {
            let scene = build_scene(state, 640.0, 460.0, None, None);
            scene
                .cmds
                .iter()
                .filter(|cmd| {
                    matches!(
                        cmd, DrawCmd::Text { text, rtl: true, wrap: true, .. }
                        if text == ARCHIVE_V1_FOLDER_RECEIPT_NOTE
                    )
                })
                .count()
        };
        let out = |path: &str, count| BackupOutcome {
            archive_path: PathBuf::from(path),
            files_processed: count,
            total_bytes: count * 8,
            message_ar: "اتحفظت ملفات تجريبية.".into(),
        };
        assert_eq!(visible(&state), 0);
        state.apply_event(WorkerEvent::BackupDone {
            result: Ok(out(r"G:\Fixture\example.faddabak", 2)),
            backups: vec![],
        });
        assert_eq!(visible(&state), 1);
        state.transfer_busy = true;
        assert_eq!(visible(&state), 0);
        state.transfer_busy = false;
        state.transfer_subtab = TransferSubTab::DataRescue;
        assert_eq!(visible(&state), 0);
        state.transfer_subtab = TransferSubTab::BackupRestore;
        assert_eq!(visible(&state), 1);

        state.apply_event(WorkerEvent::BackupRestored {
            outcome: out(r"G:\Fixture\Restored", 2),
            backups: vec![],
        });
        assert_eq!(visible(&state), 1);
        state.transfer_busy = true;
        assert_eq!(visible(&state), 0);
        state.transfer_busy = false;
        state.apply_event(WorkerEvent::BackupRestored {
            outcome: out(r"G:\Fixture\NoOutput", 0),
            backups: vec![],
        });
        assert_eq!(visible(&state), 0);
        state.apply_event(WorkerEvent::BackupDone {
            result: Err("عملية تجريبية توقفت.".into()),
            backups: vec![],
        });
        assert_eq!(visible(&state), 0);
    }

    #[test]
    fn archive_guidance_distinguishes_receipts_and_pending_list_requests() {
        use crate::state::{archive_test_drive, WorkerCmd, WorkerEvent};
        use fadda_mover::{ArchiveRestoreError, BackupArchiveSummary, BackupOutcome};
        use std::sync::mpsc;

        const NOT_LOADED: &str = "قائمة النسخ لسه ما اتحمّلتش. اضغط تحديث الأقراص.";
        const NOT_READY: &str = "قائمة النسخ لسه ما اتحمّلتش. بيانات الأقراص مش جاهزة.";
        const LOAD: &str = "جارٍ تحميل قائمة النسخ...";
        const WAIT: &str = "في انتظار ردّ العملية...";
        const REFRESH: &str = "جارٍ تحديث الأقراص وقائمة النسخ...";
        const EMPTY: &str = "مفيش نسخ ظاهرة في القائمة. دي بتدور في المجلد ده بس.";
        const FAIL_NONE: &str = "القائمة لسه ما وصلتش. جرّب تحديث الأقراص.";
        const FAIL_PREVIOUS: &str = "التحديث ما اكتملش. دي آخر بيانات وصلتنا؛ حدّث الأقراص.";
        const REJECTED: &str = "طلب تحميل قائمة النسخ ما اتبعتش.";
        const LOST: &str = "تحميل القائمة ما اكتملش؛ الرد ما وصلش.";
        const NO_TARGET: &str = "مفيش حرف قرص ظاهر للاعتماد من القائمة. حدّث الأقراص.";
        const APPROVE: &str = "اعتمد قرص الأرشيف الأول. الملفات الموجودة مش هتتبدّل.";
        const CHOOSE: &str = "اختار نسخة من القائمة. لو ملف موجود في الوجهة، مش هيتستبدل.";
        let labels = [
            NOT_LOADED,
            NOT_READY,
            LOAD,
            WAIT,
            REFRESH,
            EMPTY,
            FAIL_NONE,
            FAIL_PREVIOUS,
            REJECTED,
            LOST,
            NO_TARGET,
            APPROVE,
            CHOOSE,
            "مفيش حرف قرص ظاهر للاعتماد من القائمة.",
            "بيانات الأقراص مش جاهزة. استنى القراءة أو حدّث الأقراص.",
            "تحديث الأقراص ما اكتملش. حدّث الأقراص.",
            "اختيارك الحالي مش صالح. في حرف تاني ظاهر؛ غيّره في البرامج والمجلدات.",
            "التحديث ما اكتملش. دي آخر بيانات وصلتنا.",
            "القائمة لسه ما وصلتش.",
        ];
        let assert_guidance = |st: &AppState, expected: &str| {
            let scene = build_scene(st, 820.0, 720.0, None, None);
            for label in labels {
                let n = scene
                    .cmds
                    .iter()
                    .filter(|cmd| {
                        matches!(cmd,
                            DrawCmd::Text { text, rtl: true, wrap: true, .. } if text == label
                        )
                    })
                    .count();
                assert_eq!(
                    n,
                    if label == expected { 1 } else { 0 },
                    "{label}: expected {expected}"
                );
            }
        };
        let fresh = || {
            let mut st = AppState::new(r"G:\Fixture".into(), false, false, false);
            assert!(st.open_home_goal(HomeGoal::ArchiveFiles));
            st
        };
        let ready = || {
            let mut st = fresh();
            st.apply_drives(
                vec![archive_test_drive("C"), archive_test_drive("G")],
                false,
            );
            st
        };
        let listing = || BackupArchiveSummary {
            archive_path: PathBuf::from(r"G:\Fixture\backups\sample.faddabak"),
            label: "نسخة تجريبية".into(),
            created_unix: 1,
            entry_count: 1,
            archive_bytes: 12,
        };
        let result = || BackupOutcome {
            archive_path: PathBuf::from(r"G:\Fixture\saved"),
            files_processed: 1,
            total_bytes: 12,
            message_ar: "اكتملت العملية التجريبية.".into(),
        };
        let hub = |backups| WorkerEvent::TransferHubLoaded {
            backups,
            keys: vec![],
        };
        let fail_refresh = |st: &mut AppState| {
            let (tx, rx) = mpsc::channel::<WorkerCmd>();
            drop(rx);
            st.request_transfer_hub_refresh(&tx);
        };

        // First Home navigation itself has received no list; don't silently show empty.
        assert_guidance(&fresh(), NOT_READY);
        let st = ready();
        assert_guidance(&st, NOT_LOADED);
        assert!(!st.transfer_loaded);
        assert!(build_scene(&st, 820.0, 720.0, None, None)
            .hits
            .iter()
            .any(|h| h.action == UiAction::RefreshTransferHub));

        // Direct list send observed, and explicit receipt (even no visible rows).
        let mut loading = ready();
        loading.transfer_busy = true;
        loading.note_transfer_hub_send(true);
        assert_guidance(&loading, LOAD);
        loading.apply_event(hub(vec![]));
        assert_guidance(&loading, EMPTY);

        // Direct send failure and loss of the worker reply are not loading or empty.
        let mut rejected = ready();
        rejected.transfer_busy = true;
        rejected.note_transfer_hub_send(false);
        assert_guidance(&rejected, REJECTED);
        assert!(!rejected.note_transfer_hub_disconnect());
        let mut lost = ready();
        lost.transfer_busy = true;
        lost.note_transfer_hub_send(true);
        assert!(lost.note_transfer_hub_disconnect());
        assert!(!lost.note_transfer_hub_disconnect());
        assert_guidance(&lost, LOST);
        // Presentation observation does not loosen the existing operational guard.
        assert!(lost.transfer_busy && !lost.can_refresh_transfer_hub());

        // Create from a Home goal can precede any hub request.
        let mut create = ready();
        create.confirm_archive_destination("G");
        let (tx, rx) = mpsc::channel();
        create.request_archive_operation(&tx, None, "G");
        assert!(matches!(rx.try_recv(), Ok(WorkerCmd::CreatePersonalBackup(d)) if d == "G"));
        assert_guidance(&create, WAIT);
        assert!(!create.transfer_loaded);
        create.apply_event(WorkerEvent::BackupDone {
            result: Ok(result()),
            backups: vec![],
        });
        assert!(!create.transfer_loaded);
        assert_guidance(&create, EMPTY);

        // All three other list-bearing replies count even without a hub receipt.
        for event in [
            WorkerEvent::BackupDone {
                result: Err("تجربة".into()),
                backups: vec![listing()],
            },
            WorkerEvent::BackupRestored {
                outcome: result(),
                backups: vec![listing()],
            },
            WorkerEvent::BackupRestoreFailed {
                error: ArchiveRestoreError::Other("تجربة".into()),
                backups: vec![listing()],
            },
        ] {
            let mut st = ready();
            st.apply_event(event);
            assert!(!st.transfer_loaded);
            assert_guidance(&st, APPROVE);
            st.confirm_archive_destination("G");
            assert_guidance(&st, CHOOSE);
            st.apply_drives(vec![archive_test_drive("C")], false);
            assert_guidance(&st, NO_TARGET);
            let scene = build_scene(&st, 820.0, 720.0, None, None);
            assert!(scene.cmds.iter().any(|cmd| matches!(cmd,
                DrawCmd::Text { text, rtl: true, .. } if text == "الوجهة غير جاهزة")));
            assert!(!scene.hits.iter().any(|h| matches!(
                &h.action,
                UiAction::ConfirmArchiveTarget(_)
                    | UiAction::CreatePersonalBackup(_)
                    | UiAction::RestoreBackup(_, _)
            )));
        }

        // Refresh covers both inventory and list replies; failed refresh keeps prior list separate.
        let mut refreshing = ready();
        let (tx, rx) = mpsc::channel::<WorkerCmd>();
        refreshing.request_transfer_hub_refresh(&tx);
        assert!(matches!(rx.try_recv(), Ok(WorkerCmd::RefreshDrives)));
        assert!(matches!(rx.try_recv(), Ok(WorkerCmd::LoadTransferHub)));
        assert_guidance(&refreshing, REFRESH);
        refreshing.apply_event(WorkerEvent::Drives(vec![
            archive_test_drive("C"),
            archive_test_drive("G"),
        ]));
        assert_guidance(&refreshing, REFRESH);
        refreshing.apply_event(hub(vec![listing()]));
        assert_guidance(&refreshing, APPROVE);
        fail_refresh(&mut refreshing);
        assert_guidance(&refreshing, FAIL_PREVIOUS);
        let mut never_received = ready();
        fail_refresh(&mut never_received);
        assert_guidance(&never_received, FAIL_NONE);

        // A previous failed archive refresh remains visible even if a later
        // inventory request leaves the refresh control disabled.
        for (st, expected) in [
            (&mut refreshing, "التحديث ما اكتملش. دي آخر بيانات وصلتنا."),
            (&mut never_received, "القائمة لسه ما وصلتش."),
        ] {
            st.drives_busy = true;
            assert!(!st.can_refresh_transfer_hub());
            assert_guidance(st, expected);
            // Restore fixture state; production behavior is unchanged.
            st.drives_busy = false;
        }

        refreshing.transfer_subtab = TransferSubTab::LanTransfer;
        let paused = build_scene(&refreshing, 820.0, 720.0, None, None);
        assert!(paused.cmds.iter().any(|cmd| matches!(cmd,
            DrawCmd::Text { text, .. } if text == LAN_RECEIVE_PAUSED_AR)));
        assert!(!paused
            .hits
            .iter()
            .any(|h| h.action == UiAction::StartLanReceive));
        refreshing.transfer_subtab = TransferSubTab::BackupRestore;
        assert_guidance(&refreshing, FAIL_PREVIOUS);
    }

    #[test]
    fn transfer_guides_first_backup_and_restores_only_listed_archives() {
        const SCOPE: &str = "مش لنقل ويندوز أو البرامج أو الإعدادات.";
        const CREATE_TITLE: &str = "اعمل نسخة من ملفاتك";
        const RESTORE_TITLE: &str = "استعد من نسخة موجودة";
        let mut state = AppState::new(r"G:\FaddaData".into(), true, false, false);
        state.tab = ActiveTab::Transfer;
        state.appmove_target_drive = "H".into();
        state.apply_drives(
            vec![
                crate::state::archive_test_drive("C"),
                crate::state::archive_test_drive("H"),
            ],
            false,
        );
        state.transfer_loaded = true;
        let build = |state: &AppState| build_scene(state, 800.0, 500.0, None, None);
        let text_rect = |scene: &Scene, needle: &str, rtl_expected| {
            scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text, rect, rtl, ..
                    } if text.contains(needle) && *rtl == rtl_expected => Some(*rect),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing Transfer text: {needle}"))
        };

        fn pointer_target<'a>(scene: &'a Scene, action: &UiAction) -> Option<&'a HitRegion> {
            scene.hits.iter().find(|hit| &hit.action == action)
        }
        let unconfirmed = build(&state);
        for label in [SCOPE, CREATE_TITLE, RESTORE_TITLE] {
            assert!(
                unconfirmed.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text, rtl: true, .. } if text == label
                )),
                "missing unnumbered Transfer scope or choice: {label}"
            );
        }
        let approval = UiAction::ConfirmArchiveTarget("H".into());
        let approve = pointer_target(&unconfirmed, &approval)
            .expect("the archive drive is only proposed")
            .rect;
        assert_eq!(
            unconfirmed.hit_test(approve.x + 4.0, approve.y + 4.0),
            Some(&approval)
        );
        assert!(
            pointer_target(&unconfirmed, &UiAction::CreatePersonalBackup("H".into())).is_none()
        );
        state.confirm_archive_destination("H");
        let empty = build(&state);
        let boundary = text_rect(&empty, SCOPE, true);
        let create = pointer_target(&empty, &UiAction::CreatePersonalBackup("H".into()))
            .expect("first useful action while idle")
            .rect;
        assert_eq!(
            empty.hit_test(create.x + 4.0, create.y + 4.0),
            Some(&UiAction::CreatePersonalBackup("H".into()))
        );
        let heading = text_rect(&empty, CREATE_TITLE, true);
        let source = text_rect(&empty, "المستندات وسطح المكتب والصور", true);
        let manual_carry = "انقل ملف النسخة بنفسك.";
        assert_eq!(text_rect(&empty, manual_carry, true), source);
        let disclosure_text = "ملف النسخة غير مشفّر. احفظه في مكان خاص.";
        let disclosure = text_rect(&empty, disclosure_text, true);
        let restore = text_rect(&empty, RESTORE_TITLE, true);
        let next = text_rect(&empty, "القائمة. دي بتدور في المجلد ده بس.", true);
        let list_path = Path::new(&state.storage_root_display).join("backups");
        let list_folder = empty
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: false,
                    ..
                } if rect.y >= next.bottom() && text == list_path.to_string_lossy().as_ref() => {
                    Some(*rect)
                }
                _ => None,
            })
            .expect("restore list's separate LTR directory after guidance");
        assert!(boundary.bottom() <= heading.y && heading.bottom() <= source.y);
        assert!(source.bottom() <= disclosure.y && disclosure.bottom() <= create.y);
        assert!(create.bottom() <= restore.y);
        assert!(restore.bottom() <= next.y && next.bottom() <= list_folder.y);
        for rect in [
            boundary,
            heading,
            source,
            disclosure,
            create,
            restore,
            next,
            list_folder,
        ] {
            assert!(empty.content_viewport.contains(rect.x, rect.y));
            assert!(empty.content_viewport.contains(rect.right(), rect.bottom()));
        }
        if cfg!(windows) {
            let elsewhere = text_rect(&empty, r"H:\FaddaData\backups", false);
            assert!(create.right() < elsewhere.x);
        }
        assert!(!empty
            .hits
            .iter()
            .any(|hit| matches!(hit.action, UiAction::RestoreBackup(_, _))));

        let compact = build_scene(&state, 640.0, 460.0, None, None);
        for label in [SCOPE, CREATE_TITLE, RESTORE_TITLE] {
            let rect = text_rect(&compact, label, true);
            assert_eq!(compact.content_viewport.intersect(rect), Some(rect));
        }
        let compact_disclosure = text_rect(&compact, disclosure_text, true);
        let compact_manual = text_rect(&compact, manual_carry, true);
        assert!(compact_manual.bottom() <= compact_disclosure.y);
        let compact_create = pointer_target(&compact, &UiAction::CreatePersonalBackup("H".into()))
            .expect("creation remains available at the minimum size")
            .rect;
        assert!(compact_disclosure.bottom() <= compact_create.y);
        assert!(compact
            .content_viewport
            .contains(compact_disclosure.right(), compact_disclosure.bottom()));

        state.transfer_loaded = false;
        state.transfer_busy = true;
        state.note_transfer_hub_send(true);
        let loading = build(&state);
        text_rect(&loading, "جارٍ تحميل قائمة النسخ", true);
        assert!(pointer_target(&loading, &UiAction::CreatePersonalBackup("H".into())).is_none());
        assert!(pointer_target(&loading, &UiAction::RefreshTransferHub).is_none());

        state.apply_event(crate::state::WorkerEvent::TransferHubLoaded {
            backups: vec![],
            keys: vec![],
        });
        let fake = list_path.join("sample.faddabak");
        state.backups.push(fadda_mover::BackupArchiveSummary {
            archive_path: fake.clone(),
            label: "نسخة تجريبية".into(),
            created_unix: 0,
            entry_count: 3,
            archive_bytes: 1234,
        });
        // A listed archive can be restored after drive approval without a prior Create.
        assert!(state.displayed_created_archive_path().is_none());
        let ready = build(&state);
        text_rect(&ready, disclosure_text, true);
        text_rect(&ready, manual_carry, true);
        text_rect(&ready, "3 ملف مُسجّل", true);
        let restore_action = UiAction::RestoreBackup(fake, "H".into());
        // The explicit source/folder disclosure adds a short row. The exact
        // listed restore must remain reachable by ordinary content scrolling.
        let restore_label = text_rect(&ready, "استعادة النسخة", true);
        let scroll = (restore_label.bottom() + 8.0 - ready.content_viewport.bottom())
            .clamp(0.0, ready.max_scroll);
        state.set_current_scroll(scroll);
        let ready = build(&state);
        let button = pointer_target(&ready, &restore_action)
            .expect("exact listed archive reachable after scroll")
            .rect;
        assert_eq!((button.w, button.h), (118.0, 32.0));
        assert_eq!(ready.content_viewport.intersect(button), Some(button));
        assert_eq!(
            ready.hit_test(button.x + 4.0, button.y + 4.0),
            Some(&restore_action)
        );
        let no_overwrite = text_rect(&ready, "مش هيتستبدل", true);
        let expected = if cfg!(windows) {
            PathBuf::from(r"H:\FaddaRestored")
        } else {
            Path::new(&state.storage_root_display).join("restored")
        };
        let dest = text_rect(&ready, &expected.to_string_lossy(), false);
        assert!(no_overwrite.bottom() <= dest.y && dest.bottom() <= button.y);

        state.transfer_busy = true;
        let busy = build(&state);
        assert!(pointer_target(&busy, &restore_action).is_none());
        assert!(pointer_target(&busy, &UiAction::CreatePersonalBackup("H".into())).is_none());
    }

    #[test]
    fn compact_safe_confirm_focus_mark_contrasts_after_cancel_in_both_themes() {
        use crate::state::CleanupSelection;

        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_drive = "G".into();
        state.drives.retain(|drive| drive.letter == "G");
        let selection = CleanupSelection {
            scan_id: 73,
            drive: "G".into(),
            paths: vec![r"G:\Sandbox\synthetic.bin".into()],
            estimated_bytes: 4,
        };
        state.pending_clean = Some(selection.clone());
        let confirm = UiAction::ConfirmClean;
        let cancel = UiAction::CancelConfirmClean;
        let top = build_scene(&state, 640.0, 460.0, None, None);
        state.set_current_scroll(top.reveal_keyboard_target(&confirm).unwrap());
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for (hovered, pressed) in [(false, false), (true, false), (true, true)] {
                let scene = build_scene(
                    &state,
                    640.0,
                    460.0,
                    hovered.then_some(&confirm),
                    pressed.then_some(&confirm),
                );
                let from = scene.next_keyboard_target(None, false).unwrap();
                assert_eq!(from.action, cancel);
                assert!(matches!(
                    scene.keyboard_focus_overlay(&cancel, theme),
                    Some(DrawCmd::StrokeRoundedRect { rect, width: 2.5, .. }) if rect == from.rect
                ));
                let to = scene
                    .next_keyboard_target(Some(&from.action), false)
                    .unwrap();
                assert_eq!(to.action, confirm);
                let fill = scene
                    .cmds
                    .iter()
                    .find_map(|paint| match paint {
                        DrawCmd::FillRoundedRect { rect, color, .. } if *rect == to.rect => {
                            Some(*color)
                        }
                        _ => None,
                    })
                    .expect("production confirm button fill");
                let Some(DrawCmd::StrokeRoundedRect {
                    rect, width, color, ..
                }) = scene.keyboard_focus_overlay(&confirm, theme)
                else {
                    panic!("confirm must have a focus indicator");
                };
                let ratio = text_contrast(color, fill);
                assert!(
                    ratio >= 3.0,
                    "{theme:?} hovered={hovered} pressed={pressed}: focus paint vs fill {ratio:.2}"
                );
                // The inset must leave the button fill visible on both sides
                // of the stroke, never use the caveat or Cancel as its backdrop.
                assert!(rect.x >= to.rect.x + 2.0 && rect.right() <= to.rect.right() - 2.0);
                assert!(rect.y >= to.rect.y + 2.0 && rect.bottom() <= to.rect.bottom() - 2.0);
                assert!(width >= 3.0);
                assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
                for target in [from, to] {
                    let r = target.rect;
                    assert_eq!(
                        scene.hit_test(r.x + r.w / 2.0, r.y + r.h / 2.0),
                        Some(&target.action)
                    );
                }
            }
        }
        assert_eq!(state.pending_clean.as_ref(), Some(&selection));
        state.cleaner_busy = true;
        let busy = build_scene(&state, 640.0, 460.0, None, None);
        assert!(busy.keyboard_focus_overlay(&confirm, state.theme).is_none());
    }

    #[test]
    fn cleaner_safe_totals_label_all_vs_selected_logical_not_measured() {
        use crate::state::CleanupSelection;
        use fadda_core::{
            drives::NativeDriveInfo, AnalyzedItem, DriveInventoryReport, FileCandidateCoverage,
            VerdictTier,
        };

        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Cleaner;
        state.drives = vec![NativeDriveInfo {
            letter: "G".into(),
            label: "Synthetic".into(),
            drive_type: "SSD".into(),
            filesystem: "NTFS".into(),
            total_bytes: 65_536,
            used_bytes: 32_768,
            free_bytes: 32_768,
            is_system_drive: false,
        }];
        state.drives_loaded = true;
        state.drives_busy = false;
        state.cleaner_drive = "G".into();

        let has = |scene: &Scene, needle: &str| {
            scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == needle))
        };
        for width in [640.0, 820.0] {
            let idle = build_scene(&state, width, 720.0, None, None);
            assert!(has(&idle, "قرص واحد • راجع قبل الحجر"));
            assert!(!idle.cmds.iter().any(|cmd| matches!(
                cmd, DrawCmd::Text { text, .. } if text.contains("ملفاتك وبرامجك محمية")
            )));
            assert!(!has(&idle, "حجم منطقي"));
        }

        state.analyzed_items = (0..3)
            .map(|i| AnalyzedItem {
                path: PathBuf::from(format!("synthetic-review-{i}")),
                size_bytes: 8192,
                file_count: 1,
                tier: VerdictTier::Safe,
                rule_id: None,
                owner_app: None,
                reason_ar: "synthetic review".into(),
                reason_en: "synthetic review".into(),
                ai: None,
                netref: Default::default(),
                selected: false,
            })
            .collect();
        state.completed_clean_scan = Some(73);
        state.summary = Some(crate::UiSummary::from_items(
            &state.analyzed_items,
            11,
            true,
            None,
            None,
            None,
        ));
        state.inventory = Some(DriveInventoryReport {
            drive_letter: "G".into(),
            file_candidate_coverage: FileCandidateCoverage::RequiresFullAnalysis,
            ..Default::default()
        });
        let chosen = state.analyzed_items[0].path.clone();
        state.selected_safe_paths.insert(chosen.clone());
        let selection = CleanupSelection {
            scan_id: 73,
            drive: "G".into(),
            paths: vec![chosen.clone()],
            estimated_bytes: 8192,
        };

        let check_cell = |scene: &Scene, title: &str, amount: String| {
            let title_rect = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: true,
                        ..
                    } if text == title => Some(*rect),
                    _ => None,
                })
                .expect("explicit scope title");
            let label = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: true,
                        ..
                    } if text == "حجم منطقي" => Some(*rect),
                    _ => None,
                })
                .expect("logical-size qualifier");
            assert_eq!(
                label,
                Rect::new(title_rect.x - 122.0, title_rect.y, 110.0, 18.0)
            );
            assert!(scene.cmds.iter().any(|cmd| matches!(
                cmd, DrawCmd::Text { text, rect, rtl: false, .. }
                    if text == &amount
                        && *rect == Rect::new(label.x, label.bottom(), 110.0, 24.0)
            )));
            assert_eq!(title_rect.h, 42.0);
        };

        for width in [640.0, 820.0] {
            state.pending_clean = None;
            let all = build_scene(&state, width, 720.0, None, None);
            assert!(has(&all, "ترشيحات الملفات مش متاحة"));
            check_cell(&all, "مرشحات القواعد (3)", format_bytes_human(24_576));
            assert!(!has(&all, "المختار للحجر (1)"));
            assert_eq!(state.selected_safe_paths.len(), 1);
            assert_eq!(state.analyzed_items.len(), 3);

            state.pending_clean = Some(selection.clone());
            let selected = build_scene(&state, width, 720.0, None, None);
            check_cell(&selected, "المختار للحجر (1)", format_bytes_human(8192));
            assert!(!has(&selected, "مرشحات القواعد (3)"));
            assert!(has(&selected, "يشمل محتويات المجلد. مش مساحة مضمونة."));
            assert_eq!(state.pending_clean.as_ref(), Some(&selection));
            assert!(state.selected_safe_paths.contains(&chosen));
            assert_eq!(state.selected_safe_paths.len(), 1);
        }
    }

    #[test]
    fn compact_safe_confirmation_keeps_logical_size_and_caveat_above_controls() {
        use crate::state::CleanupSelection;

        const SCOPE: &str = "1 عنصر من G للحجر فقط • الحجم المنطقي: 8.00 GB";
        const CAVEAT: &str = "يشمل محتويات المجلد. مش مساحة مضمونة.";
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), false);
        state.cleaner_drive = "G".into();
        state.drives.retain(|drive| drive.letter == "G");
        let empty = build_scene(&state, 640.0, 460.0, None, None);
        assert!(empty.keyboard_target(&UiAction::ConfirmClean).is_none());
        let selection = CleanupSelection {
            scan_id: 73,
            drive: "G".into(),
            paths: vec![r"G:\Sandbox\synthetic-sparse.bin".into()],
            estimated_bytes: 8 * 1024 * 1024 * 1024,
        };
        state.pending_clean = Some(selection.clone());
        let initial = build_scene(&state, 640.0, 460.0, None, None);
        let confirm = initial
            .keyboard_target(&UiAction::ConfirmClean)
            .expect("explicit confirm target")
            .rect;
        state.set_current_scroll(
            (confirm.bottom() + 8.0 - initial.content_viewport.bottom())
                .clamp(0.0, initial.max_scroll),
        );
        let scene = build_scene(&state, 640.0, 460.0, None, None);
        let shown = |expected| {
            let rect = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: true,
                        wrap: true,
                        ..
                    } if text == expected => Some(*rect),
                    _ => None,
                })
                .expect("separate wrapped Arabic confirmation text");
            assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
            rect
        };
        let scope = shown(SCOPE);
        let caveat = shown(CAVEAT);
        assert_eq!(scope.w, 292.0);
        assert_eq!((scope.x, scope.w), (caveat.x, caveat.w));
        assert!(scope.bottom() <= caveat.y);

        for (action, button_w) in [
            (UiAction::ConfirmClean, 96.0),
            (UiAction::CancelConfirmClean, 80.0),
        ] {
            let rect = scene
                .keyboard_target(&action)
                .expect("existing target")
                .rect;
            assert_eq!((rect.w, rect.h), (button_w, 34.0));
            assert!(caveat.bottom() < rect.y);
            assert_eq!(
                scene.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
                Some(&action)
            );
        }
        assert_eq!(state.pending_clean.as_ref(), Some(&selection));

        state.cleaner_busy = true;
        let busy = build_scene(&state, 640.0, 460.0, None, None);
        assert!(busy.keyboard_target(&UiAction::ConfirmClean).is_none());
        assert!(busy
            .keyboard_target(&UiAction::CancelConfirmClean)
            .is_some());
    }

    #[test]
    fn cleaner_tree_back_keyboard_target_matches_the_current_pointer_control() {
        let mut state = AppState::demo_preview(r"G:\Fixture".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Tree;
        let back = UiAction::TreeGoUp;
        let make_scene = |state: &AppState| build_scene(state, 820.0, 360.0, None, None);
        assert!(state.summary.is_some());
        assert!(make_scene(&state).keyboard_target(&back).is_none());

        state.tree_stack.push((17, "فقرة".into()));
        let initial = make_scene(&state);
        assert_eq!(
            initial.next_keyboard_target(None, true).map(|h| &h.action),
            Some(&back)
        );
        assert_eq!(initial.keyboard_activation(&back, false), None);
        let scroll = initial.reveal_keyboard_target(&back).expect("Tree Back");
        assert!(scroll > 0.0);
        state.set_current_scroll(scroll);
        let visible = make_scene(&state);
        let target = visible.keyboard_target(&back).unwrap().rect;
        assert_eq!(target.intersect(visible.content_viewport), Some(target));
        assert_eq!(
            visible.hit_test(target.x + target.w / 2.0, target.y + target.h / 2.0),
            Some(&back)
        );
        assert_eq!(
            visible.keyboard_activation(&back, false),
            Some(back.clone())
        );
        assert_eq!(visible.keyboard_activation(&back, true), None);
        assert!(!scoped_keyboard_action(&UiAction::QuarantineTreePath(
            PathBuf::from(r"G:\Fixture")
        )));

        // A remembered focus is inert after changing the view or losing the summary.
        state.cleaner_subtab = CleanerSubTab::Safe;
        assert_eq!(make_scene(&state).keyboard_activation(&back, false), None);
        state.cleaner_subtab = CleanerSubTab::Tree;
        state.summary = None;
        assert_eq!(make_scene(&state).keyboard_activation(&back, false), None);
    }

    #[test]
    fn indexed_share_display_preserves_unknown_and_exact_endpoints() {
        let mib = 1_u64 << 20;
        let tib = 1_u64 << 40;
        let cases = [
            (1, None, Some(1.0), "غير متاح"),
            (mib, Some(tib), None, "غير متاح"),
            (0, Some(0), Some(0.0), "غير متاح"),
            (11, Some(10), Some(100.0), "غير متاح"),
            (1, Some(10), Some(f32::NAN), "غير متاح"),
            (1, Some(10), Some(-1.0), "غير متاح"),
            (1, Some(10), Some(101.0), "غير متاح"),
            (0, Some(tib), Some(0.0), "0.0%"),
            (mib, Some(tib), Some(0.0), "<0.1%"),
            (tib - mib, Some(tib), Some(100.0), ">99.9%"),
            (u64::MAX - 1, Some(u64::MAX), Some(100.0), ">99.9%"),
            (tib / 4, Some(tib), Some(25.0), "25.0%"),
            (tib, Some(tib), Some(100.0), "100.0%"),
            (u64::MAX, Some(u64::MAX), Some(100.0), "100.0%"),
            (1, Some(3), Some(33.33333), "33.3%"),
            (9994, Some(10000), Some(99.94), "99.9%"),
            (1, Some(1000), Some(0.1), "0.1%"),
            (5, Some(10000), Some(0.05), "0.1%"),
        ];
        for (bytes, total, reported, expected) in cases {
            let (label, fraction) = indexed_share_display(bytes, reported, total);
            assert_eq!(label, expected);
            assert_eq!(fraction.is_none(), expected == "غير متاح");
            if let Some(fraction) = fraction {
                assert_eq!(fraction, bytes as f64 / total.unwrap() as f64);
                assert!((0.0..=1.0).contains(&fraction));
            }
        }
    }

    #[test]
    fn cleaner_tree_share_bar_has_no_minimum_and_unknown_has_no_fill() {
        use fadda_core::{DriveInventoryReport, TreeNodeSummary};

        let mib = 1_u64 << 20;
        let tib = 1_u64 << 40;
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.cleaner_drive = "G".into();
        let name = "مجلد طويل للملفات المفهرسة والبيانات التجريبية 123";
        state.tree_nodes.push(TreeNodeSummary {
            frn: 1,
            parent_frn: 0,
            name: name.into(),
            full_path: PathBuf::from("fixture-row"),
            size_bytes: mib,
            pct_of_drive: Some(0.0),
            file_count: 1,
            is_dir: false,
            mtime_secs: 0,
        });
        let palette = Palette::for_theme(state.theme);
        for (width, track_width) in [(352.0, 110.0), (512.0, 270.0)] {
            for (drive, label, expected_fill) in [
                ("G", "<0.1%", Some(track_width / 1_048_576.0)),
                ("H", "غير متاح", None),
            ] {
                state.inventory = Some(DriveInventoryReport {
                    file_candidate_coverage: fadda_core::FileCandidateCoverage::RecordedBounded {
                        retained: 1,
                    },
                    drive_letter: drive.into(),
                    total_bytes: tib,
                    total_files: 2,
                    total_dirs: 1,
                    ..Default::default()
                });
                let mut b = Builder::new(palette, None, None);
                build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, width);
                assert!(b.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text, rtl, rect, .. }
                        if text == label && *rtl == (drive == "H") && rect.w == 88.0
                )));
                assert!(b.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text, .. } if text == name
                )));
                let track = b
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::FillRoundedRect { rect, color, .. }
                            if rect.h == 7.0 && *color == palette.track =>
                        {
                            Some(*rect)
                        }
                        _ => None,
                    })
                    .expect("indexed share track");
                assert_eq!(track.w, track_width);
                let fills = b
                    .cmds
                    .iter()
                    .filter_map(|cmd| match cmd {
                        DrawCmd::FillRoundedRect {
                            rect,
                            color,
                            radius,
                        } if rect.h == 7.0 && *color == palette.accent => Some((rect.w, *radius)),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                if let Some(fill) = expected_fill {
                    assert_eq!(fills, vec![(fill, fill / 2.0)]);
                    assert!(fill < 0.001);
                } else {
                    assert!(fills.is_empty());
                }
            }
        }
    }

    #[test]
    fn cleaner_tree_read_only_disclosure_keeps_existing_drill_hit() {
        use fadda_core::TreeNodeSummary;

        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tree_nodes = [
            ("fixture-folder", 10, true),
            ("fixture-file", 11, false),
            ("fixture-observed-folder", 0, true),
        ]
        .into_iter()
        .map(|(name, frn, is_dir)| TreeNodeSummary {
            frn,
            parent_frn: 5,
            name: name.into(),
            full_path: PathBuf::from(name),
            size_bytes: 8192,
            pct_of_drive: None,
            file_count: 1,
            is_dir,
            mtime_secs: 0,
        })
        .collect();
        state.tree_tracked_count = Some(3);
        let drill = UiAction::DrillTreeNode(10, "fixture-folder".into());
        let unavailable = UiAction::DrillTreeNode(0, "fixture-observed-folder".into());
        for (w, first_y) in [(352.0, 126.0), (532.0, 108.0)] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let p = Palette::for_theme(theme);
                assert!(text_contrast(p.muted, p.card) >= 3.0);
                for hovered in [None, Some(&drill), Some(&unavailable)] {
                    let mut b = Builder::new(p, hovered, None);
                    build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, w);
                    for (index, node) in state.tree_nodes.iter().enumerate().take(3) {
                        let kind = match index {
                            0 => Some(IconKind::ChevronLeft),
                            1 => None,
                            _ => Some(IconKind::Folder),
                        };
                        let row_y = first_y + index as f32 * 54.0;
                        let rect = Rect::new(w - 42.0, row_y + 15.0, 24.0, 24.0);
                        let icons: Vec<_> = b
                            .cmds
                            .iter()
                            .filter_map(|cmd| match cmd {
                                DrawCmd::Icon {
                                    kind, rect: actual, ..
                                } if *actual == rect => Some(*kind),
                                _ => None,
                            })
                            .collect();
                        assert_eq!(icons, kind.into_iter().collect::<Vec<_>>());
                        if kind.is_none() {
                            let page = Rect::new(rect.x + 5.0, rect.y + 3.0, 14.0, 18.0);
                            assert!(b.cmds.iter().any(|cmd| {
                                matches!(
                                    cmd, DrawCmd::StrokeRoundedRect {
                                        rect: actual, radius, width, color
                                    } if *actual == page && *radius == 2.0
                                        && *width == 1.5 && *color == p.muted
                                )
                            }));
                            for (dy, length) in [(10.0, 8.0), (14.0, 6.0)] {
                                assert!(b.cmds.iter().any(|cmd| {
                                    matches!(
                                        cmd, DrawCmd::Line { x0, y0, x1, y1, width, color }
                                            if *x0 == rect.x + 8.0 && *y0 == rect.y + dy
                                                && *x1 == rect.x + 8.0 + length
                                                && *y1 == rect.y + dy
                                                && *width == 1.5 && *color == p.muted
                                    )
                                }));
                            }
                        }
                        let retired = UiAction::QuarantineTreePath(node.full_path.clone());
                        assert!(!b.hits.iter().any(|hit| hit.action == retired));
                        let former_slot = Rect::new(14.0, row_y + 12.0, 74.0, 30.0);
                        assert!(b
                            .hits
                            .iter()
                            .all(|hit| hit.rect.intersect(former_slot).is_none()));
                    }

                    // Only the valid folder has the existing drill region.
                    let drill_hits: Vec<_> = b
                        .hits
                        .iter()
                        .filter(|hit| matches!(hit.action, UiAction::DrillTreeNode(..)))
                        .map(|hit| (&hit.action, hit.rect))
                        .collect();
                    assert_eq!(
                        drill_hits,
                        vec![(&drill, Rect::new(190.0, first_y, w - 192.0, 54.0))]
                    );
                    let hover_rect = Rect::new(6.0, first_y + 2.0, w - 12.0, 50.0);
                    let invalid_hover_rect = Rect::new(6.0, first_y + 110.0, w - 12.0, 50.0);
                    let painted = |rect| {
                        b.cmds.iter().any(|cmd| {
                            matches!(
                                cmd, DrawCmd::FillRoundedRect { rect: actual, color, .. }
                                    if *actual == rect && *color == p.card_alt
                            )
                        })
                    };
                    assert_eq!(painted(hover_rect), hovered == Some(&drill));
                    assert!(!painted(invalid_hover_rect));
                }
            }
        }
    }

    // Current read-only Tree behavior intentionally supersedes direct-action
    // hit expectations on the historical verified Stage44 c0af4eb6.
    #[test]
    fn cleaner_tree_read_only_retires_direct_action_and_shows_scope() {
        let mut state = AppState::new("synthetic".into(), false, false, false);
        let path = PathBuf::from("fixture-row");
        state.tree_nodes.push(fadda_core::TreeNodeSummary {
            frn: 1,
            parent_frn: 0,
            name: "fixture-row".into(),
            full_path: path.clone(),
            size_bytes: 1,
            pct_of_drive: None,
            file_count: 1,
            is_dir: false,
            mtime_secs: 0,
        });
        state.tree_tracked_count = Some(1);
        let action = UiAction::QuarantineTreePath(path);
        let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
        build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, 352.0);
        assert!(!b.hits.iter().any(|hit| hit.action == action));
        assert!(b.cmds.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::Text { text, .. }
                if text == "للعرض فقط • الحجم المفهرس، مش استخدام القرص"
        )));
        assert!(!b.cmds.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::Text { text, .. } if text == "نقل للحجر"
        )));
        assert!(!b
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == "حجر آمن")));
    }

    #[test]
    fn cleaner_tree_discloses_display_cap_without_faking_unavailable_counts() {
        use fadda_core::TreeNodeSummary;

        let mut state = AppState::new(r"G:\FaddaData".into(), true, false, false);
        state.cleaner_drive = "G".into();
        let tracked_rows = (1..=150_u64)
            .map(|i| TreeNodeSummary {
                frn: i + 5,
                parent_frn: 5,
                name: format!("tracked-row-{i:03}"),
                full_path: PathBuf::from(format!(r"G:\tracked-row-{i:03}")),
                size_bytes: 151 - i,
                pct_of_drive: None,
                file_count: 1,
                is_dir: false,
                mtime_secs: 0,
            })
            .collect::<Vec<_>>();
        let count_label = "المعروض: 120 من 151 عنصر مسجّل هنا";
        let draws = |b: &Builder<'_>, text_value: &str| {
            b.cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text.contains(text_value)))
        };
        for nested in [false, true] {
            if nested {
                state.tree_stack.push((10, "ليلى".into()));
            }
            state.tree_nodes = tracked_rows.clone();
            state.tree_tracked_count = Some(151);
            let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
            build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, 352.0);
            assert!(draws(&b, count_label));
            assert!(draws(&b, "tracked-row-120"));
            assert!(!draws(&b, "tracked-row-121"));
        }

        state.tree_nodes.clear();
        state.tree_tracked_count = None;
        state.tree_loading = true;
        let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
        build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, 352.0);
        assert!(draws(&b, "جارٍ تحميل عناصر المجلد"));
        assert!(!draws(&b, "المعروض:"));

        state.tree_loading = false;
        state.tree_tracked_count = Some(0);
        let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
        build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, 352.0);
        assert!(draws(&b, "المعروض: 0 من 0"));
    }

    #[test]
    fn cleaner_tree_read_only_escapes_names_and_preserves_raw_drill_and_paths() {
        use fadda_core::TreeNodeSummary;

        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.cleaner_drive = "G".into();
        let shallow = "أ\u{200f}ب";
        let deep = "x\u{202e}y";
        let dir = "ع\u{061c}b";
        let file = "a\u{200e}ب";
        state.tree_nodes = [(dir, 10, true), (file, 11, false)]
            .into_iter()
            .map(|(name, frn, is_dir)| TreeNodeSummary {
                frn,
                parent_frn: 5,
                name: name.into(),
                full_path: PathBuf::from(format!("fixture-{name}")),
                size_bytes: 8192,
                pct_of_drive: None,
                file_count: 3,
                is_dir,
                mtime_secs: 0,
            })
            .collect();
        state.tree_tracked_count = Some(2);
        let original_paths: Vec<_> = state
            .tree_nodes
            .iter()
            .map(|node| node.full_path.clone())
            .collect();
        let drill = UiAction::DrillTreeNode(10, dir.into());
        let back = UiAction::TreeGoUp;
        const RAW_MARKS: [char; 4] = ['\u{061c}', '\u{200e}', '\u{200f}', '\u{202e}'];
        let shown_dir = r"ع\u{61c}b";
        let shown_file = r"a\u{200e}ب";
        for (w, first_y) in [(352.0, 126.0), (532.0, 108.0)] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let palette = Palette::for_theme(theme);
                let text_rect = |commands: &[DrawCmd], expected: &str, direction| {
                    commands.iter().find_map(|cmd| match cmd {
                        DrawCmd::Text {
                            text, rect, rtl, ..
                        } if text == expected && *rtl == direction => Some(*rect),
                        _ => None,
                    })
                };
                state.tree_stack = vec![(5, shallow.into())];
                let mut b = Builder::new(palette, None, None);
                build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, w);
                assert!(text_rect(&b.cmds, r"G:\أ\u{200f}ب\", false).is_some());
                let mid_w = w - 242.0;
                assert_eq!(
                    text_rect(&b.cmds, shown_dir, false),
                    Some(Rect::new(190.0, first_y + 6.0, mid_w, 22.0))
                );
                assert_eq!(
                    text_rect(&b.cmds, "(3 ملف)", true),
                    Some(Rect::new(190.0, first_y + 28.0, mid_w, 14.0))
                );
                assert_eq!(
                    text_rect(&b.cmds, shown_file, false),
                    Some(Rect::new(190.0, first_y + 60.0, mid_w, 22.0))
                );
                for y in [first_y + 43.0, first_y + 88.0] {
                    let track = Rect::new(190.0, y, mid_w, 7.0);
                    assert!(b.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::FillRoundedRect { rect, color, .. }
                            if *rect == track && *color == palette.track
                    )));
                }
                let expected_drill = Rect::new(190.0, first_y, w - 192.0, 54.0);
                assert_eq!(
                    b.hits
                        .iter()
                        .find(|hit| hit.action == drill)
                        .map(|hit| hit.rect),
                    Some(expected_drill)
                );
                assert!(!b
                    .hits
                    .iter()
                    .any(|hit| hit.action == UiAction::DrillTreeNode(10, shown_dir.into())));
                let detail_y = if w < 400.0 { 45.0 } else { 27.0 };
                assert_eq!(
                    b.hits
                        .iter()
                        .find(|hit| hit.action == back)
                        .map(|hit| hit.rect),
                    Some(Rect::new(12.0, detail_y + 2.0, 110.0, 34.0))
                );
                for (index, node) in state.tree_nodes.iter().enumerate() {
                    let retired = UiAction::QuarantineTreePath(node.full_path.clone());
                    assert!(!b.hits.iter().any(|hit| hit.action == retired));
                    let former_slot =
                        Rect::new(14.0, first_y + index as f32 * 54.0 + 12.0, 74.0, 30.0);
                    assert!(b
                        .hits
                        .iter()
                        .all(|hit| hit.rect.intersect(former_slot).is_none()));
                }
                assert!(b.cmds.iter().all(|cmd| !matches!(
                    cmd,
                    DrawCmd::Text { text, .. } if text.contains(RAW_MARKS)
                )));

                state.tree_stack.push((6, deep.into()));
                let mut nested = Builder::new(palette, None, None);
                build_cleaner_tree_panel(&mut nested, &state, 0.0, 0.0, w);
                assert!(text_rect(&nested.cmds, r"G:\…\", false).is_some());
                assert!(text_rect(&nested.cmds, r"x\u{202e}y", false).is_some());
                assert!(nested.cmds.iter().all(|cmd| !matches!(
                    cmd,
                    DrawCmd::Text { text, .. } if text.contains(RAW_MARKS)
                )));
                assert_eq!(
                    nested
                        .hits
                        .iter()
                        .map(|h| (&h.action, h.rect))
                        .collect::<Vec<_>>(),
                    b.hits
                        .iter()
                        .map(|h| (&h.action, h.rect))
                        .collect::<Vec<_>>()
                );
                assert_eq!(state.tree_stack[0].1, shallow);
                assert_eq!(state.tree_stack[1].1, deep);
                assert_eq!(state.tree_nodes[0].name, dir);
                assert_eq!(state.tree_nodes[1].name, file);
                assert_eq!(
                    state
                        .tree_nodes
                        .iter()
                        .map(|node| node.full_path.clone())
                        .collect::<Vec<_>>(),
                    original_paths
                );
            }
        }
    }

    #[test]
    fn cleaner_tree_nested_location_keeps_exact_leaf_with_abbreviated_ancestor_marker() {
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Tree;
        state.cleaner_drive = "G".into();
        state.tree_nodes.clear();
        let parent = format!("parent-{}", "x".repeat(80));
        let second = format!("مشروع-{}", "y".repeat(80));
        let leaf = "نهائي-2026";
        let prefix = r"G:\…\";
        let back = UiAction::TreeGoUp;
        for (w, detail_y) in [(352.0, 45.0), (532.0, 27.0)] {
            state.tree_stack = vec![
                (10, parent.clone()),
                (11, second.clone()),
                (12, leaf.into()),
            ];
            let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
            build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, w);
            let text_rect = |cmds: &[DrawCmd], label: &str, direction| {
                cmds.iter().find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text, rect, rtl, ..
                    } if text == label && *rtl == direction => Some(*rect),
                    _ => None,
                })
            };
            let prefix_rect = Rect::new(132.0, detail_y + 22.0, 52.0, 18.0);
            let leaf_rect = Rect::new(188.0, detail_y + 22.0, w - 202.0, 18.0);
            assert_eq!(text_rect(&b.cmds, prefix, false), Some(prefix_rect));
            assert_eq!(text_rect(&b.cmds, leaf, false), Some(leaf_rect));
            assert!(prefix_rect.right() < leaf_rect.x);
            assert!(!b.cmds.iter().any(|cmd| matches!(
                cmd, DrawCmd::Text { text, .. } if text.contains(&parent) || text.contains(&second)
            )));
            let original_back = Rect::new(12.0, detail_y + 2.0, 110.0, 34.0);
            assert_eq!(
                b.hits
                    .iter()
                    .find(|hit| hit.action == back)
                    .map(|hit| hit.rect),
                Some(original_back)
            );
            assert_eq!(b.hits.len(), 1);

            // Pop only the inert presentation stack; no navigation worker runs.
            state.tree_stack.pop();
            let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
            build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, w);
            assert_eq!(text_rect(&b.cmds, prefix, false), Some(prefix_rect));
            assert_eq!(text_rect(&b.cmds, &second, false), Some(leaf_rect));
            assert!(text_rect(&b.cmds, leaf, false).is_none());

            state.tree_stack.last_mut().unwrap().1.clear();
            let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
            build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, w);
            assert_eq!(text_rect(&b.cmds, prefix, false), Some(prefix_rect));
            assert_eq!(
                text_rect(&b.cmds, "اسم المجلد غير متاح", true),
                Some(leaf_rect)
            );
            assert!(text_rect(&b.cmds, &second, false).is_none());

            state.tree_stack.pop();
            let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
            build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, w);
            assert_eq!(
                text_rect(&b.cmds, &format!("G:\\{parent}\\"), false),
                Some(Rect::new(132.0, detail_y + 22.0, w - 146.0, 18.0))
            );
            assert!(text_rect(&b.cmds, prefix, false).is_none());
            state.tree_stack.clear();
            let mut b = Builder::new(Palette::for_theme(state.theme), None, None);
            build_cleaner_tree_panel(&mut b, &state, 0.0, 0.0, w);
            assert_eq!(
                text_rect(&b.cmds, r"G:\", false),
                Some(Rect::new(14.0, detail_y + 22.0, w - 28.0, 18.0))
            );
            assert!(!b.hits.iter().any(|hit| hit.action == back));
        }

        // The existing keyboard reveal remains a Back target and exposes the
        // compact location at the same time in the completed Tree scene.
        state.tree_stack = vec![(10, parent), (11, second), (12, leaf.into())];
        for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
            state.set_current_scroll(0.0);
            let initial = build_scene(&state, width, height, None, None);
            let offset = initial.reveal_keyboard_target(&back).expect("Tree Back");
            state.set_current_scroll(offset);
            let scene = build_scene(&state, width, height, None, None);
            let target = scene.keyboard_target(&back).expect("Tree Back").rect;
            assert_eq!((target.w, target.h), (110.0, 34.0));
            assert_eq!(target.intersect(scene.content_viewport), Some(target));
            assert_eq!(
                scene.hit_test(target.x + target.w / 2.0, target.y + target.h / 2.0),
                Some(&back)
            );
            assert_eq!(scene.keyboard_activation(&back, false), Some(back.clone()));
            for label in [prefix, leaf] {
                assert!(scene.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text, rect, .. }
                        if text == label && scene.content_viewport.intersect(*rect) == Some(*rect)
                )));
            }
        }
    }

    #[test]
    fn cleaner_tree_read_only_scope_explains_indexed_sizes_without_claiming_usage() {
        use fadda_core::DriveInventoryReport;

        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, false);
        st.cleaner_drive = "G".into();
        st.inventory = Some(DriveInventoryReport {
            file_candidate_coverage: fadda_core::FileCandidateCoverage::RecordedBounded {
                retained: 1,
            },
            total_bytes: 2 * 1024 * 1024 * 1024,
            total_files: 123,
            total_dirs: 7,
            elapsed_ms: 456,
            ..Default::default()
        });

        let width = 800.0 - SIDEBAR_WIDTH - 2.0 * CONTENT_PAD_X;
        let compact = 640.0 - SIDEBAR_WIDTH - 2.0 * CONTENT_PAD_X;
        for (width, nested) in [
            (compact, false),
            (compact, true),
            (width, false),
            (width, true),
        ] {
            st.tree_stack.clear();
            let path = if nested {
                st.tree_stack.push((1, "ليلى".into()));
                r"G:\ليلى\"
            } else {
                r"G:\"
            };
            let mut b = Builder::new(Palette::for_theme(st.theme), None, None);
            build_cleaner_tree_panel(&mut b, &st, 0.0, 0.0, width);
            let scope = b
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: true,
                        wrap: true,
                        ..
                    } if text == "للعرض فقط • الحجم المفهرس، مش استخدام القرص" => {
                        Some(*rect)
                    }
                    _ => None,
                })
                .expect("Arabic metric scope");
            let total = b
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: true,
                        ..
                    } if text.contains("123 ملف")
                        && text.contains(&format_bytes_human(2 * 1024 * 1024 * 1024)) =>
                    {
                        Some(*rect)
                    }
                    _ => None,
                })
                .expect("unchanged indexed total");
            let crumb = b
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: false,
                        ..
                    } if text == path => Some(*rect),
                    _ => None,
                })
                .expect("separate left-to-right path");
            assert_eq!(scope.x, 14.0);
            assert_eq!(scope.right(), width - 14.0);
            assert_eq!(scope.h, if width == compact { 40.0 } else { 22.0 });
            assert!(scope.bottom() <= total.y && total.bottom() <= crumb.y);
            let back = b.hits.iter().find(|hit| hit.action == UiAction::TreeGoUp);
            assert_eq!(back.is_some(), nested);
            if let Some(back) = back {
                assert_eq!((back.rect.w, back.rect.h), (110.0, 34.0));
                assert!(scope.bottom() <= back.rect.y && back.rect.right() < total.x);
                assert!(back.rect.right() < crumb.x);
            }
        }

        st.inventory = None;
        let mut b = Builder::new(Palette::for_theme(st.theme), None, None);
        build_cleaner_tree_panel(&mut b, &st, 0.0, 0.0, width);
        assert!(b.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text == "اضغط «فحص الآن» عشان تبني فهرس الملفات"
        )));
        assert!(!b.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text.contains("خريطة المساحة الكاملة")
        )));
    }

    #[test]
    fn cleaner_tree_distinguishes_missing_inventory_measurement_from_indexed_zero() {
        use crate::state::WorkerEvent;
        use crate::UiSummary;
        use fadda_core::{DriveInventoryReport, ScanMode};

        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.cleaner_drive = "G".into();
        state.cleaner_subtab = CleanerSubTab::Tree;

        for (dirs, tracked, unmeasured) in [(0, None, true), (1, Some(0), false)] {
            let scan_id = state.begin_clean_scan();
            state.apply_event(WorkerEvent::Analyzed {
                drive: "G".into(),
                scan_id,
                summary: UiSummary::from_items(&[], 10, false, None, None, None),
                items: vec![],
                inventory: Some(DriveInventoryReport {
                    drive_letter: "G".into(),
                    total_dirs: dirs,
                    elapsed_ms: 10,
                    file_candidate_coverage: fadda_core::FileCandidateCoverage::RecordedBounded {
                        retained: 1,
                    },
                    scan_mode: ScanMode::WalkFallback,
                    top_dirs_tracked_count: tracked,
                    ..Default::default()
                }),
                has_quarantine: false,
            });
            assert_eq!(state.completed_clean_scan, Some(scan_id));

            let scene = build_scene(&state, 640.0, 720.0, None, None);
            let has_text = |needle: &str| {
                scene
                    .cmds
                    .iter()
                    .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text.contains(needle)))
            };
            assert_eq!(has_text("حجم الملفات المفهرسة مش متاح"), unmeasured);
            assert_eq!(has_text("الإجمالي 0 B"), !unmeasured);
            assert_eq!(has_text("القائمة مش متاحة هنا"), unmeasured);
            assert_eq!(has_text("مافيش عناصر مسجّلة للعرض هنا"), !unmeasured);
        }
    }

    #[test]
    fn cleaner_drive_badge_distinguishes_known_zero_from_unavailable_capacity() {
        use fadda_core::drives::NativeDriveInfo;

        const GIB: u64 = 1024 * 1024 * 1024;
        let scenarios = [
            (128 * GIB, 32 * GIB, 96 * GIB, Some("96.00 GB")),
            (128 * GIB, 128 * GIB, 0, Some("0 B")),
            (128 * GIB, 0, 128 * GIB, Some("128.00 GB")),
            // A 7/60/30 caller-headroom/caller-total/volume-free sample
            // retains only 60/30/30 as total/derived-used/free in this DTO.
            (60 * GIB, 30 * GIB, 30 * GIB, Some("30.00 GB")),
            // Volume-free can exceed a caller-quota-limited total.
            (128 * GIB, 0, 129 * GIB, Some("129.00 GB")),
            (0, 0, 0, None),
            (0, 0, 30 * GIB, None),
        ];

        let mut state = AppState::new(r"G:\FaddaData".into(), true, false, false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_drive = "G".into();
        for (total_bytes, used_bytes, free_bytes, expected) in scenarios {
            state.drives = vec![NativeDriveInfo {
                letter: "G".into(),
                label: "Fixture drive".into(),
                filesystem: "NTFS".into(),
                drive_type: "Fixed".into(),
                total_bytes,
                used_bytes,
                free_bytes,
                is_system_drive: false,
            }];
            for width in [640.0, 820.0, 1440.0] {
                let scene = build_scene(&state, width, 560.0, None, None);
                let action = UiAction::SelectCleanerDrive("G".into());
                let row = scene
                    .keyboard_target(&action)
                    .expect("drive still selectable")
                    .rect;
                assert_eq!(
                    scene.hit_test(row.x + row.w / 2.0, row.y + row.h / 2.0),
                    Some(&action)
                );
                let find_text = |needle: &str, direction: bool| {
                    scene.cmds.iter().find_map(|cmd| match cmd {
                        DrawCmd::Text {
                            text, rect, rtl, ..
                        } if text == needle
                            && *rtl == direction
                            && row.intersect(*rect) == Some(*rect) =>
                        {
                            Some(*rect)
                        }
                        _ => None,
                    })
                };
                let label = find_text("Fixture drive", false).expect("drive label");
                assert!(find_text("مُستخدم", true).is_none());
                let usage_unknown = find_text("الاستخدام غير مقاس", true);
                let free_label = find_text("فارغ", true);
                let unknown = find_text("السعة غير متاحة", true);
                match expected {
                    Some(free) => {
                        let usage_unknown = usage_unknown.expect("no quota-derived used value");
                        let free_label = free_label.expect("explicit volume-free label");
                        let free_value = find_text(free, false).expect("LTR free value");
                        assert_eq!(free_label.y, free_value.y);
                        assert!(usage_unknown.bottom() <= free_value.y);
                        assert!(free_value.right() < free_label.x);
                        assert!(usage_unknown.right() < label.x && free_label.right() < label.x);
                        assert!(unknown.is_none());
                        // Includes the balanced fixture in which fake used and
                        // genuine volume free would both be displayed as 30 GB.
                        let numeric_runs = scene.cmds.iter().filter(|cmd| matches!(
                            cmd, DrawCmd::Text { text, rect, rtl: false, .. }
                                if row.intersect(*rect) == Some(*rect)
                                    && text.chars().next().is_some_and(|c| c.is_ascii_digit())
                        )).count();
                        assert_eq!(numeric_runs, 1);
                    }
                    None => {
                        assert!(unknown.expect("capacity unavailable").right() < label.x);
                        assert!(usage_unknown.is_none() && free_label.is_none());
                        assert!(find_text("0 B", false).is_none());
                        assert!(find_text("30.00 GB", false).is_none());
                    }
                }
                assert!(!scene.cmds.iter().any(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } =>
                        row.intersect(*rect) == Some(*rect) && text.ends_with('%'),
                    DrawCmd::FillRoundedRect { rect, .. } =>
                        row.intersect(*rect) == Some(*rect) && rect.h == 10.0,
                    _ => false,
                }));
            }
        }
    }

    #[test]
    fn overview_compact_scope_banner_keeps_exact_counts_and_downstream_actions() {
        use OverviewBannerFixture::*;

        for case in [
            BusyMixed,
            CancelledMixed,
            IncompleteMixed,
            Complete,
            UnclassifiedOnly,
            NoCounts,
        ] {
            let state = overview_banner_fixture(case);
            let before = state.fast_overview.progress_summary();
            let counts = before.map(|p| {
                (
                    p.confirmed,
                    p.scanning,
                    p.waiting,
                    p.unconfirmed,
                    p.duplicate_letters,
                    p.unclassified_letters,
                )
            });
            assert_eq!(
                counts,
                match case {
                    BusyMixed => Some((1, 1, 1, 1, 1, 1)),
                    CancelledMixed | IncompleteMixed => Some((1, 0, 0, 3, 1, 1)),
                    Complete => Some((1, 0, 0, 0, 1, 0)),
                    UnclassifiedOnly => Some((0, 0, 0, 0, 0, 1)),
                    NoCounts => None,
                }
            );
            let rows: Vec<_> = state
                .fast_overview
                .rows()
                .map(|row| (row.letter, row.label.clone(), row.status))
                .collect();
            let end = state.fast_overview.end();
            let busy = state.fast_overview.busy();
            for width in [352.0, 599.0, 600.0, 740.0] {
                let compact = width < 600.0;
                for theme in [ThemeMode::Light, ThemeMode::Dark] {
                    let mut b = Builder::new(Palette::for_theme(theme), None, None);
                    build_overview_tab(&mut b, &state, 0.0, 0.0, width);
                    let expected = case.expected(compact);
                    let height = case.height(compact);
                    let mut banner_texts = b.cmds.iter().filter_map(|cmd| match cmd {
                        DrawCmd::Text {
                            text,
                            rect,
                            rtl: true,
                            wrap: true,
                            ..
                        } if text == &expected => Some(*rect),
                        _ => None,
                    });
                    let text_rect = banner_texts.next().expect("exact scope banner");
                    assert!(banner_texts.next().is_none());
                    let banner_top = text_rect.y - 4.0;
                    assert_eq!(
                        text_rect,
                        Rect::new(14.0, banner_top + 4.0, width - 28.0, height - 8.0)
                    );
                    let first_row_y = banner_top + height + 12.0;
                    for (index, (letter, _, _)) in rows.iter().enumerate() {
                        let badge = format!("{}:", char::from(*letter));
                        assert!(b.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::Text { text, rect, rtl: false, .. }
                                if text == &badge && *rect == Rect::new(
                                    width - 52.0,
                                    first_row_y + index as f32 * 72.0 + 14.0,
                                    39.0,
                                    33.0,
                                )
                        )));
                    }
                    let advisory_y = first_row_y + rows.len() as f32 * 72.0 + 10.0;
                    assert_eq!(
                        b.advisory_controls,
                        Some(Rect::new(0.0, advisory_y + 82.0, width, 34.0))
                    );
                    let action = if busy {
                        UiAction::CancelFastOverview
                    } else {
                        UiAction::RunFastOverview
                    };
                    let actions: Vec<_> = b.hits.iter().map(|hit| &hit.action).collect();
                    assert_eq!(actions, vec![&action, &UiAction::PickAdvisoryProfile]);
                    assert_eq!(
                        b.keyboard_targets
                            .iter()
                            .map(|hit| &hit.action)
                            .collect::<Vec<_>>(),
                        actions
                    );
                    assert_eq!(state.fast_overview.progress_summary(), before);
                    assert_eq!(
                        state
                            .fast_overview
                            .rows()
                            .map(|row| (row.letter, row.label.clone(), row.status))
                            .collect::<Vec<_>>(),
                        rows
                    );
                    assert_eq!(state.fast_overview.end(), end);
                    assert_eq!(state.fast_overview.busy(), busy);
                }
            }
        }
    }

    #[test]
    fn overview_scope_replacement_clamps_visual_and_pointer_geometry_in_one_frame() {
        use crate::profile_advisory::{AdvisoryCompletion, AdvisoryReport, ProfileObservation};

        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, false);
        st.tab = ActiveTab::Overview;
        st.profile_advisory.select(PathBuf::from(r"X:\Users\First"));
        let job = st.profile_advisory.begin().unwrap();
        st.profile_advisory.finish(AdvisoryCompletion {
            epoch: job.epoch,
            result: Ok(AdvisoryReport {
                elapsed_ms: 1,
                omitted: 0,
                items: (0..16)
                    .map(|i| ProfileObservation {
                        relative: format!(
                            "appdata\\local\\mozilla\\firefox\\profiles\\profile{i}\\cache2"
                        ),
                        rule: ObservationRule::FirefoxCache,
                        files: 1,
                        logical_bytes: 4096,
                    })
                    .collect(),
            }),
        });
        let tall = build_scene(&st, 820.0, 460.0, None, None);
        assert!(tall.max_scroll > 1_000.0);
        st.set_current_scroll(tall.max_scroll);
        st.profile_advisory
            .select(PathBuf::from(r"Y:\Users\Second"));

        let shrunk = build_scene(&st, 820.0, 460.0, None, None);
        assert_eq!(shrunk.scroll_offset, shrunk.max_scroll);
        assert!(shrunk.scroll_offset < st.current_scroll());
        let pick = UiAction::PickAdvisoryProfile;
        let rect = shrunk.keyboard_target(&pick).unwrap().rect;
        assert_eq!(
            shrunk.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
            Some(&pick)
        );
        assert_eq!(shrunk.keyboard_activation(&pick, false), Some(pick.clone()));
        assert_eq!(
            shrunk.reveal_keyboard_target(&pick),
            Some(shrunk.max_scroll)
        );
    }

    #[test]
    fn overview_restores_chooser_or_enabled_start_without_activating_it() {
        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, false);
        st.tab = ActiveTab::Overview;
        let pick = UiAction::PickAdvisoryProfile;
        let mut scene = build_scene(&st, 820.0, 460.0, None, None);
        assert_eq!(scene.overview_replacement_focus(&pick), Some(pick.clone()));
        assert_eq!(
            scene.overview_replacement_focus(&UiAction::CancelFastOverview),
            Some(UiAction::RunFastOverview)
        );

        st.profile_advisory.select(PathBuf::from(r"X:\Users\ليلى"));
        scene = build_scene(&st, 820.0, 460.0, None, None);
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, rtl: false, wrap: true, .. } if text == r"X:\Users\ليلى"
        )));
        assert_eq!(scene.overview_replacement_focus(&pick), Some(pick));
        assert_eq!(
            scene.overview_replacement_focus(&UiAction::CancelProfileAdvisory),
            Some(UiAction::RunProfileAdvisory)
        );
        assert_eq!(
            scene.keyboard_activation(&UiAction::RunProfileAdvisory, false),
            Some(UiAction::RunProfileAdvisory)
        );
        assert_eq!(
            scene.keyboard_activation(&UiAction::RunProfileAdvisory, true),
            None
        );
        assert!(st.profile_advisory.outcome().is_none());
    }

    #[test]
    fn overview_user_actions_reveal_profile_controls_and_first_status() {
        use crate::fast_overview::OverviewState;
        use crate::profile_advisory::{AdvisoryCompletion, AdvisoryReport};

        let mut st = AppState::new("عرض تجريبي".into(), false, false, false);
        st.tab = ActiveTab::Overview;
        st.fast_overview = OverviewState::synthetic_demo();
        let build = |state: &AppState| build_scene(state, 800.0, 500.0, None, None);
        let pick = UiAction::PickAdvisoryProfile;
        let run = UiAction::RunProfileAdvisory;
        let stop = UiAction::CancelProfileAdvisory;

        let initial = build(&st);
        assert_eq!(
            initial.keyboard_activation(&pick, false),
            Some(pick.clone())
        );
        assert!(initial.keyboard_target(&run).is_none());

        assert!(st.profile_advisory.select(PathBuf::from(r"C:\Users\ليلى")));
        let chosen = build(&st);
        assert_eq!(chosen.keyboard_activation(&run, false), None);
        assert!(chosen.reveal_advisory_status().is_none());
        st.set_current_scroll(chosen.reveal_advisory_controls().expect("profile actions"));
        let chosen = build(&st);
        assert_eq!(chosen.keyboard_activation(&pick, false), Some(pick));
        assert_eq!(chosen.keyboard_activation(&run, false), Some(run.clone()));
        let button = chosen.keyboard_target(&run).unwrap().rect;
        assert_eq!(chosen.hit_test(button.x + 1.0, button.y + 1.0), Some(&run));
        assert!(!st.profile_advisory.busy());

        let job = st.profile_advisory.begin().unwrap();
        let busy = build(&st);
        let scroll = busy.reveal_advisory_status().expect("review status");
        assert!(scroll > st.current_scroll());
        st.set_current_scroll(scroll);
        let busy = build(&st);
        assert_eq!(busy.keyboard_activation(&stop, false), Some(stop.clone()));
        assert_status_visible(&busy, "جارٍ رصد خصائص الملفات");

        assert!(st.profile_advisory.finish(AdvisoryCompletion {
            epoch: job.epoch,
            result: Ok(AdvisoryReport {
                elapsed_ms: 11,
                omitted: 0,
                items: vec![],
            }),
        }));
        let done = build(&st);
        assert_eq!(
            done.scroll_offset, scroll,
            "completion does not require another reveal"
        );
        assert_status_visible(&done, "لم تُرصد ملاحظات ضمن الحدود دي");

        // If a keyboard user has since browsed elsewhere, repairing the retired
        // target alone does not make an offscreen Run activation possible.
        st.set_current_scroll(0.0);
        let away = build(&st);
        assert_eq!(away.overview_replacement_focus(&stop), Some(run.clone()));
        assert_eq!(away.keyboard_activation(&run, false), None);
        assert_eq!(away.scroll_offset, 0.0);

        fn assert_status_visible(scene: &Scene, expected: &str) {
            let rect = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } if text.contains(expected) => Some(*rect),
                    _ => None,
                })
                .expect("advisory status banner text");
            let viewport = scene.content_viewport;
            assert!(viewport.contains(rect.x, rect.y));
            assert!(viewport.contains(rect.right(), rect.bottom()));
        }
    }

    #[test]
    fn overview_followed_advisory_reveals_only_the_first_result_at_compact_size() {
        use crate::fast_overview::OverviewState;
        use crate::profile_advisory::{
            AdvisoryCompletion, AdvisoryReport, ObservationRule, ProfileObservation,
        };
        use crate::state::WorkerEvent;

        const FIRST: &str = r"appdata\local\temp";
        const SECOND: &str = r"appdata\local\mozilla\firefox\profiles\fixture.default\cache2";
        let mut st = AppState::new("synthetic".into(), false, false, false);
        st.tab = ActiveTab::Overview;
        st.fast_overview = OverviewState::synthetic_demo();
        let build = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let visible = |scene: &Scene, needle: &str| {
            scene.cmds.iter().any(|cmd| matches!(
                cmd, DrawCmd::Text { text, rect, .. }
                    if text.contains(needle) && rect.intersect(scene.content_viewport) == Some(*rect)
            ))
        };

        assert!(st
            .profile_advisory
            .select(PathBuf::from(r"X:\Users\Fixture")));
        let job = st.profile_advisory.begin().unwrap();
        assert!(!build(&st).follows_advisory_status());
        let before = build(&st).reveal_advisory_status().unwrap();
        st.set_current_scroll(before);
        let pending = build(&st);
        assert!(pending.follows_advisory_status());
        assert!(visible(&pending, "جارٍ رصد خصائص الملفات"));

        st.apply_event(WorkerEvent::ProfileAdvisory(AdvisoryCompletion {
            epoch: job.epoch,
            result: Ok(AdvisoryReport {
                elapsed_ms: 11,
                omitted: 0,
                items: vec![
                    ProfileObservation {
                        relative: FIRST.into(),
                        rule: ObservationRule::UserTemp,
                        files: 2,
                        logical_bytes: 36_864,
                    },
                    ProfileObservation {
                        relative: SECOND.into(),
                        rule: ObservationRule::FirefoxCache,
                        files: 1,
                        logical_bytes: 4096,
                    },
                ],
            }),
        }));
        let terminal = build(&st);
        assert!(visible(&terminal, "2 ملاحظة للعرض فقط"));
        assert!(
            !visible(&terminal, FIRST),
            "the summary alone is not a visible row"
        );
        let follow = terminal.reveal_advisory_status().unwrap();
        assert!(follow > before);
        st.set_current_scroll(follow);
        let revealed = build(&st);
        for needle in [
            "2 ملاحظة للعرض فقط",
            "أسماء ملفات مؤقتة في مجلّد Temp المعروف",
            FIRST,
            "2 ملف • حجم منطقي مرصود:",
            "36.0 KB",
        ] {
            assert!(
                visible(&revealed, needle),
                "expected fully visible: {needle}"
            );
        }
        assert!(!visible(&revealed, SECOND));
        assert_eq!(revealed.reveal_advisory_status(), Some(follow));
        assert_eq!(
            revealed.keyboard_activation(&UiAction::RunProfileAdvisory, false),
            Some(UiAction::RunProfileAdvisory)
        );
        assert!(revealed.keyboard_target(&UiAction::ConfirmClean).is_none());
    }

    #[test]
    fn overview_guides_an_independent_read_only_profile_review_at_minimum_size() {
        use crate::profile_advisory::{AdvisoryCompletion, AdvisoryError, AdvisoryReport};

        let mut st = AppState::new("اختبار".into(), false, false, false);
        st.tab = ActiveTab::Overview;
        let build = |st: &AppState| build_scene(st, 640.0, 460.0, None, None);
        let visible_label = |scene: &Scene, label: &str| {
            scene.cmds.iter().any(|cmd| {
                matches!(cmd, DrawCmd::Text { text, rect, rtl: true, .. }
                    if text == label && rect.intersect(scene.content_viewport) == Some(*rect))
            })
        };
        let ready = build(&st);
        let pick = UiAction::PickAdvisoryProfile;
        let run = UiAction::RunProfileAdvisory;
        let stop = UiAction::CancelProfileAdvisory;
        assert!(visible_label(&ready, "مساران منفصلان • للقراءة فقط"));
        assert!(visible_label(&ready, "اختار حساب للمراجعة"));
        assert_eq!(
            ready.keyboard_activation(&UiAction::RunFastOverview, false),
            Some(UiAction::RunFastOverview)
        );
        assert_eq!(ready.keyboard_activation(&pick, false), Some(pick));
        assert!(ready.keyboard_activation(&run, false).is_none());

        // Profile review does not depend on starting or completing the disk census.
        assert!(st.profile_advisory.select(PathBuf::from(r"X:\Users\ليلى")));
        let selected = build(&st);
        assert!(visible_label(&selected, "ابدأ مراجعة الحساب"));
        assert_eq!(selected.keyboard_activation(&run, false), Some(run.clone()));
        let run_rect = selected.keyboard_target(&run).unwrap().rect;
        let job = st.profile_advisory.begin().unwrap();
        let checking = build(&st);
        assert!(visible_label(&checking, "مراجعة الحساب المختار"));
        assert_eq!(
            checking.keyboard_activation(&stop, false),
            Some(stop.clone())
        );
        assert_eq!(checking.keyboard_target(&stop).unwrap().rect, run_rect);
        assert!(checking
            .keyboard_target(&UiAction::RunFastOverview)
            .is_none());

        // Stop is a request: do not show elapsed/omitted figures or restart while
        // the worker is still outstanding, even if its eventual reply is successful.
        let completion = |epoch| AdvisoryCompletion {
            epoch,
            result: Ok(AdvisoryReport {
                elapsed_ms: 61_940,
                omitted: 37,
                items: vec![],
            }),
        };
        let contains_text = |scene: &Scene, text: &str| {
            scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text: shown, .. } if shown.contains(text)))
        };
        st.profile_advisory.cancel();
        assert!(st.profile_advisory.busy() && st.profile_advisory.cancelling());
        assert!(st.profile_advisory.outcome().is_none());
        let stopping = build(&st);
        assert!(visible_label(&stopping, "جارٍ إيقاف مراجعة الحساب"));
        assert!(stopping.keyboard_activation(&run, false).is_none());
        assert!(stopping.keyboard_activation(&stop, false).is_none());
        assert!(stopping
            .keyboard_activation(&UiAction::RunFastOverview, false)
            .is_none());

        st.apply_event(crate::state::WorkerEvent::ProfileAdvisory(completion(
            job.epoch,
        )));
        assert!(matches!(
            st.profile_advisory.outcome(),
            Some(Err(AdvisoryError::Cancelled))
        ));
        let cancelled = build(&st);
        assert!(visible_label(&cancelled, "مراجعة الحساب لم تكتمل"));
        assert!(!visible_label(&cancelled, "نتيجة مراجعة الحساب"));
        for counter in ["37 موضع غير مُقيّم", "61.94 ثانية"] {
            assert!(!contains_text(&stopping, counter));
            assert!(!contains_text(&cancelled, counter));
        }

        let retry = st.profile_advisory.begin().unwrap();
        st.apply_event(crate::state::WorkerEvent::ProfileAdvisory(completion(
            retry.epoch,
        )));
        let outcome = build(&st);
        assert!(visible_label(&outcome, "نتيجة مراجعة الحساب"));
        for counter in ["37 موضع غير مُقيّم", "61.94 ثانية"] {
            assert!(contains_text(&outcome, counter));
        }
        assert_eq!(outcome.keyboard_target(&run).unwrap().rect, run_rect);
    }

    #[test]
    fn profile_observation_requires_a_choice_and_never_offers_cleanup() {
        use crate::profile_advisory::{AdvisoryCompletion, AdvisoryReport, ProfileObservation};

        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, false);
        st.tab = ActiveTab::Overview;
        let scene = build_scene(&st, 820.0, 700.0, None, None);
        assert!(scene
            .keyboard_target(&UiAction::PickAdvisoryProfile)
            .is_some());
        assert!(scene
            .keyboard_target(&UiAction::RunProfileAdvisory)
            .is_none());
        st.profile_advisory
            .select(PathBuf::from(r"X:\Users\FaddaA"));
        let chosen = build_scene(&st, 820.0, 700.0, None, None);
        assert!(chosen
            .keyboard_target(&UiAction::RunProfileAdvisory)
            .is_some());
        let job = st.profile_advisory.begin().unwrap();
        let busy = build_scene(&st, 820.0, 700.0, None, None);
        assert!(busy
            .keyboard_target(&UiAction::CancelProfileAdvisory)
            .is_some());
        assert!(busy.keyboard_target(&UiAction::RunFastOverview).is_none());

        st.profile_advisory.finish(AdvisoryCompletion {
            epoch: job.epoch,
            result: Ok(AdvisoryReport {
                elapsed_ms: 12,
                omitted: 1,
                items: vec![ProfileObservation {
                    relative: r"appdata\local\temp".into(),
                    rule: ObservationRule::UserTemp,
                    files: 2,
                    logical_bytes: 6144,
                }],
            }),
        });
        let bottom = build_scene(&st, 820.0, 460.0, None, None).max_scroll;
        st.set_current_scroll(bottom);
        let ready = build_scene(&st, 820.0, 460.0, None, None);
        assert!(ready
            .cmds
            .iter()
            .any(|c| matches!(c, DrawCmd::Text { text, .. }
                if text.contains("للعرض فقط") && text.contains("ليست مساحة قابلة للاسترجاع")
            )));
        let label = ready
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: true,
                    ..
                } if text == "2 ملف • حجم منطقي مرصود:" => Some(*rect),
                _ => None,
            })
            .expect("separate Arabic label");
        let value = ready
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: false,
                    ..
                } if text == "6.0 KB" => Some(*rect),
                _ => None,
            })
            .expect("separate LTR size");
        for rect in [label, value] {
            let vp = ready.content_viewport;
            assert!(rect.x >= vp.x && rect.right() <= vp.right());
            assert!(rect.y >= vp.y && rect.bottom() <= vp.bottom());
        }
        assert!(value.right() < label.x);
        assert!(value.intersect(label).is_none());
        assert!(!ready.hits.iter().any(|h| matches!(
            h.action,
            UiAction::ElevateAdmin
                | UiAction::ConfirmClean
                | UiAction::QuarantineSelectedSmart
                | UiAction::QuarantineTreePath(_)
        )));
        assert!(
            st.fast_overview.end().is_none(),
            "profile does not alter volume coverage"
        );
    }

    #[test]
    fn drive_overview_has_no_cleaning_or_elevation_affordance() {
        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, false);
        st.tab = ActiveTab::Overview;
        let scene = build_scene(&st, 820.0, 460.0, None, None);
        assert!(scene.keyboard_target(&UiAction::RunFastOverview).is_some());
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text.contains("ترشيحات الحذف غير متاحة")
        )));
        assert!(!scene.hits.iter().any(|h| matches!(
            h.action,
            UiAction::ElevateAdmin
                | UiAction::RunAnalyze
                | UiAction::ConfirmClean
                | UiAction::QuarantineSelectedSmart
                | UiAction::QuarantineTreePath(_)
        )));
        st.fast_overview.begin().unwrap();
        let running = build_scene(&st, 820.0, 460.0, None, None);
        assert!(running
            .keyboard_target(&UiAction::CancelFastOverview)
            .is_some());
        assert!(running
            .keyboard_target(&UiAction::RunFastOverview)
            .is_none());
        st.fast_overview.cancel();
        let cancelling = build_scene(&st, 820.0, 460.0, None, None);
        assert!(cancelling
            .keyboard_target(&UiAction::CancelFastOverview)
            .is_none());
    }

    #[test]
    fn cleaner_recovery_warning_requires_accepted_activity_or_scoped_held_report() {
        use crate::state::WorkerEvent;

        const ACTIVE: &str = "طلبات الحجر والتراجع الجديدة متوقفة";
        const HELD: &str = "تقرير استرجاع • أجّل التنظيف";
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::Cleaner;
        let mut report = state.undelete_report.take().unwrap();
        let source = report.drive_letter.clone();
        state.undelete_source_drive = source.clone();
        state.undelete_activity = None;
        state.undelete_status = None;
        assert_eq!(cleaner_recovery_warning_title(&state), None);

        // A failed enqueue with no report is not an accepted request.
        state.note_undelete_enqueue(
            UndeleteActivity::Scan {
                source_drive: source.clone(),
            },
            false,
        );
        assert_eq!(cleaner_recovery_warning_title(&state), None);
        state.note_undelete_enqueue(
            UndeleteActivity::Scan {
                source_drive: source.clone(),
            },
            true,
        );
        assert_eq!(cleaner_recovery_warning_title(&state), Some(ACTIVE));
        // Source choice can change while the typed request is pending.
        state.undelete_source_drive = "Z".into();
        assert_eq!(cleaner_recovery_warning_title(&state), Some(ACTIVE));
        for tab in ActiveTab::ALL {
            state.tab = tab;
            assert_eq!(
                cleaner_recovery_warning_title(&state),
                (tab == ActiveTab::Cleaner).then_some(ACTIVE)
            );
        }
        state.tab = ActiveTab::Cleaner;
        state.undelete_source_drive = source.clone();
        state.undelete_activity = None;

        for activity in [
            UndeleteActivity::DiskHealth,
            UndeleteActivity::VaultSnapshot,
            UndeleteActivity::ByteBackup {
                source_drive: source.clone(),
            },
        ] {
            state.undelete_activity = Some(activity);
            assert_eq!(cleaner_recovery_warning_title(&state), None);
        }
        state.undelete_activity = None;
        report.files.clear(); // An empty held report still describes a review context.
        state.undelete_report = Some(report);
        assert_eq!(cleaner_recovery_warning_title(&state), Some(HELD));
        state.undelete_source_drive = "Z".into();
        assert_eq!(cleaner_recovery_warning_title(&state), None);
        state.undelete_source_drive = source.to_ascii_lowercase();
        assert_eq!(cleaner_recovery_warning_title(&state), Some(HELD));
        // Use only the accepted typed activity, even when the report is absent
        // or its displayed source choice is not current.
        state.undelete_source_drive = "Z".into();
        state.note_undelete_enqueue(
            UndeleteActivity::Save {
                destination: PathBuf::from("synthetic-destination"),
                selected_source_letter: None,
            },
            true,
        );
        assert_eq!(cleaner_recovery_warning_title(&state), Some(ACTIVE));
        state.undelete_source_drive = source;
        state.apply_event(WorkerEvent::UndeleteRecovered {
            ok_cnt: 0,
            uncertain_cnt: 0,
            fail_cnt: 1,
            first_error: Some("synthetic failure".into()),
            single_saved_name: None,
        });
        assert!(state.visible_recovery_save_details().is_some());
        assert_eq!(cleaner_recovery_warning_title(&state), Some(HELD));
        state.undelete_report = None;
        assert_eq!(cleaner_recovery_warning_title(&state), None);
    }

    fn cleaner_pending_recovery_fixture_action(action: &UiAction) -> bool {
        matches!(
            action,
            UiAction::RequestConfirmClean
                | UiAction::ConfirmClean
                | UiAction::RunUndo
                | UiAction::QuarantineSelectedSmart
                | UiAction::QuarantineTreePath(_)
        )
    }

    #[test]
    fn cleaner_pending_recovery_denies_four_current_controls_and_tree_stays_read_only() {
        use crate::state::CleanupSelection;
        use fadda_core::{DriveInventoryReport, FileCandidateCoverage, TreeNodeSummary};

        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for width in [352.0, 532.0] {
                let mut state = AppState::demo_preview("synthetic".into(), false);
                state.tab = ActiveTab::Cleaner;
                state.theme = theme;
                state.cleaner_drive = "G".into();
                state.clean_scan_id = 73;
                state.completed_clean_scan = Some(73);
                let safe = PathBuf::from(r"G:\Fixture\safe-review");
                state.analyzed_items[0].path = safe.clone();
                state.selected_safe_paths.clear();
                state.selected_safe_paths.insert(safe.clone());
                let smart =
                    smart_layout_finding("eligible-review", SmartFileCategory::OldInstaller, 2);
                assert!(smart.offers_manual_quarantine());
                state.selected_smart_ids.insert(smart.id.clone());
                state.inventory = Some(DriveInventoryReport {
                    drive_letter: "G".into(),
                    total_files: 1,
                    total_dirs: 1,
                    total_bytes: 4 * 1024 * 1024,
                    file_candidate_coverage: FileCandidateCoverage::RecordedBounded { retained: 1 },
                    smart_findings: vec![smart],
                    ..Default::default()
                });
                let tree = PathBuf::from("fixture-cleaner-tree-review");
                assert!(fadda_core::tree_path_offers_manual_quarantine(&tree));
                state.tree_nodes = vec![TreeNodeSummary {
                    frn: 10,
                    parent_frn: 5,
                    name: "fixture-folder".into(),
                    full_path: tree.clone(),
                    size_bytes: 8192,
                    pct_of_drive: None,
                    file_count: 1,
                    is_dir: true,
                    mtime_secs: 0,
                }];
                state.can_undo = true;
                let selected_safe = state.selected_safe_paths.clone();
                let selected_smart = state.selected_smart_ids.clone();
                for (subtab, action) in [
                    (CleanerSubTab::Safe, UiAction::RequestConfirmClean),
                    (CleanerSubTab::Safe, UiAction::ConfirmClean),
                    (CleanerSubTab::Smart, UiAction::QuarantineSelectedSmart),
                    (
                        CleanerSubTab::Tree,
                        UiAction::QuarantineTreePath(tree.clone()),
                    ),
                ] {
                    state.cleaner_subtab = subtab;
                    state.pending_clean =
                        (action == UiAction::ConfirmClean).then(|| CleanupSelection {
                            scan_id: 73,
                            drive: "G".into(),
                            paths: vec![safe.clone()],
                            estimated_bytes: 8192,
                        });
                    state.undelete_activity = None;
                    let pending = state.pending_clean.clone();
                    let mut idle = Builder::new(Palette::for_theme(theme), None, None);
                    let idle_height = build_cleaner_tab(&mut idle, &state, 0.0, 0.0, width);
                    let tree_retired = matches!(&action, UiAction::QuarantineTreePath(_));
                    assert_eq!(
                        idle.hits.iter().any(|hit| hit.action == action),
                        !tree_retired,
                        "idle fixture differs for {action:?}"
                    );
                    for target in [&UiAction::RunUndo, &UiAction::RunAnalyze] {
                        assert!(
                            idle.hits.iter().any(|hit| &hit.action == target),
                            "idle fixture missing {target:?}"
                        );
                    }
                    let hits = |regions: &[HitRegion], remove_blocked: bool| {
                        regions
                            .iter()
                            .filter(|hit| {
                                !remove_blocked
                                    || !cleaner_pending_recovery_fixture_action(&hit.action)
                            })
                            .map(|hit| (hit.action.clone(), hit.rect))
                            .collect::<Vec<_>>()
                    };
                    for activity in [
                        UndeleteActivity::Scan {
                            source_drive: "C".into(),
                        },
                        UndeleteActivity::Save {
                            destination: PathBuf::from("synthetic-destination"),
                            selected_source_letter: None,
                        },
                    ] {
                        state.undelete_activity = Some(activity);
                        let mut busy = Builder::new(Palette::for_theme(theme), None, None);
                        assert_eq!(
                            build_cleaner_tab(&mut busy, &state, 0.0, 0.0, width),
                            idle_height
                        );
                        assert_eq!(hits(&busy.hits, false), hits(&idle.hits, true));
                        assert_eq!(
                            hits(&busy.keyboard_targets, false),
                            hits(&idle.keyboard_targets, true)
                        );
                        assert!(busy
                            .hits
                            .iter()
                            .all(|hit| { !cleaner_pending_recovery_fixture_action(&hit.action) }));
                        assert!(busy
                            .hits
                            .iter()
                            .any(|hit| hit.action == UiAction::RunAnalyze));
                        if pending.is_some() {
                            assert!(busy
                                .hits
                                .iter()
                                .any(|hit| hit.action == UiAction::CancelConfirmClean));
                        }
                        assert_eq!(state.pending_clean, pending);
                        assert_eq!(state.selected_safe_paths, selected_safe);
                        assert_eq!(state.selected_smart_ids, selected_smart);
                    }
                }
            }
        }
    }

    #[test]
    fn cleaner_recovery_warning_is_fixed_advice_with_exact_scene_authority_parity() {
        const ACTIVE: &str = "طلبات الحجر والتراجع الجديدة متوقفة";
        const HELD: &str = "تقرير استرجاع • أجّل التنظيف";
        const RISK: &str = "الكتابة قد تقلل فرص الاسترجاع";
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for (width, height) in [(640.0, 460.0), (820.0, 560.0)] {
                for subtab in CleanerSubTab::ALL {
                    let mut state = AppState::demo_preview("synthetic".into(), false);
                    state.tab = ActiveTab::Cleaner;
                    state.cleaner_subtab = subtab;
                    state.theme = theme;
                    let report = state.undelete_report.take().unwrap();
                    state.undelete_source_drive = report.drive_letter.clone();
                    state.undelete_activity = None;
                    let selected = state.selected_undelete_ids.clone();
                    let safe_selected = state.selected_safe_paths.clone();
                    let smart_selected = state.selected_smart_ids.clone();
                    let top = build_scene(&state, width, height, None, None);
                    assert!(top.max_scroll > 0.0);
                    for scroll in [0.0, top.max_scroll] {
                        state.set_current_scroll(scroll);
                        let baseline = build_scene(&state, width, height, None, None);
                        for mode in 0..3 {
                            state.undelete_report = (mode == 0).then(|| report.clone());
                            state.undelete_activity = match mode {
                                1 => Some(UndeleteActivity::Scan {
                                    source_drive: report.drive_letter.clone(),
                                }),
                                2 => Some(UndeleteActivity::Save {
                                    destination: PathBuf::from("synthetic-destination"),
                                    selected_source_letter: None,
                                }),
                                _ => None,
                            };
                            let scene = build_scene(&state, width, height, None, None);
                            let title = if mode == 0 { HELD } else { ACTIVE };
                            let card = Rect::new(width - SIDEBAR_WIDTH + 12.0, 64.0, 208.0, 30.0);
                            let palette = neutral_shell_palette(theme);
                            assert!(text_contrast(palette.warning_fg, palette.warning_bg) >= 4.5);

                            // One advisory fill and two text runs. Held-report
                            // scenes retain exact parity; active-request scenes
                            // differ otherwise only in the five disabled controls.
                            let advice: Vec<_> = scene
                                .cmds
                                .iter()
                                .filter(|cmd| match cmd {
                                    DrawCmd::FillRoundedRect { rect, color, .. } => {
                                        *rect == card && *color == palette.warning_bg
                                    }
                                    DrawCmd::Text {
                                        text, rect, color, ..
                                    } => {
                                        [title, RISK].contains(&text.as_str())
                                            && card.intersect(*rect) == Some(*rect)
                                            && *color == palette.warning_fg
                                    }
                                    _ => false,
                                })
                                .cloned()
                                .collect();
                            assert_eq!(advice.len(), 3);
                            let mut ordinary = scene.cmds.clone();
                            ordinary.retain(|cmd| !advice.contains(cmd));
                            let mut expected = baseline.cmds.clone();
                            if mode != 0 {
                                let blocked_label = |text: &str| {
                                    text.starts_with("مراجعة المختار (")
                                        || text == "استرجاع آخر تنظيف"
                                        || text == "تأكيد الحجر"
                                        || text == "حدد عناصر للحجر"
                                        || text.starts_with("حجر المختار")
                                        || text == "نقل للحجر"
                                };
                                let feature = Palette::for_theme(theme);
                                let button_rects: Vec<_> = baseline
                                    .cmds
                                    .iter()
                                    .filter_map(|cmd| match cmd {
                                        DrawCmd::FillRoundedRect { rect, .. }
                                            if baseline.cmds.iter().any(|label| {
                                                matches!(
                                                    label,
                                                    DrawCmd::Text { text, rect: text_rect, .. }
                                                        if blocked_label(text)
                                                            && *text_rect == Rect::new(
                                                                rect.x + 8.0, rect.y,
                                                                (rect.w - 16.0).max(8.0), rect.h
                                                            )
                                                )
                                            }) =>
                                        {
                                            Some(*rect)
                                        }
                                        _ => None,
                                    })
                                    .collect();
                                for cmd in &mut expected {
                                    match cmd {
                                        DrawCmd::FillRoundedRect { rect, color, .. }
                                            if button_rects.contains(rect) =>
                                        {
                                            *color = feature.track;
                                        }
                                        DrawCmd::StrokeRoundedRect { rect, color, .. }
                                            if button_rects.contains(rect) =>
                                        {
                                            *color = feature.border;
                                        }
                                        DrawCmd::Text {
                                            text, rect, color, ..
                                        } if blocked_label(text)
                                            && button_rects.iter().any(|button| {
                                                *rect
                                                    == Rect::new(
                                                        button.x + 8.0,
                                                        button.y,
                                                        (button.w - 16.0).max(8.0),
                                                        button.h,
                                                    )
                                            }) =>
                                        {
                                            *color = feature.muted;
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            assert_eq!(ordinary, expected);
                            let hits = |regions: &[HitRegion], remove_blocked: bool| {
                                regions
                                    .iter()
                                    .filter(|hit| {
                                        !remove_blocked
                                            || !cleaner_pending_recovery_fixture_action(&hit.action)
                                    })
                                    .map(|hit| (hit.action.clone(), hit.rect))
                                    .collect::<Vec<_>>()
                            };
                            assert_eq!(hits(&scene.hits, false), hits(&baseline.hits, mode != 0));
                            assert_eq!(
                                hits(&scene.keyboard_targets, false),
                                hits(&baseline.keyboard_targets, mode != 0)
                            );
                            assert!(scene
                                .hits
                                .iter()
                                .all(|hit| hit.rect.intersect(card).is_none()));
                            assert_eq!(scene.content_viewport, baseline.content_viewport);
                            assert_eq!(scene.content_height, baseline.content_height);
                            assert_eq!(scene.max_scroll, baseline.max_scroll);
                            assert_eq!(scene.scroll_offset, baseline.scroll_offset);
                            assert_eq!(state.selected_undelete_ids, selected);
                            assert_eq!(state.selected_safe_paths, safe_selected);
                            assert_eq!(state.selected_smart_ids, smart_selected);

                            state.undelete_report = None;
                            state.undelete_activity = None;
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn neutral_shell_matches_home_without_moving_sidebar_hits_or_feature_colors() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let shell = neutral_shell_palette(theme);
            let feature = Palette::for_theme(theme);
            assert!(text_contrast(shell.accent, shell.nav_active) >= 4.5);
            assert!(text_contrast(shell.ink, shell.sidebar) >= 4.5);
            assert!(text_contrast(shell.muted, shell.sidebar) >= 4.5);
            for tone in [StatusTone::Warning, StatusTone::Error] {
                assert_eq!(shell.tone_colors(tone), feature.tone_colors(tone));
            }

            let mut st = AppState::new("اختبار".into(), false, false, false);
            st.theme = theme;
            for (width, height) in [(820.0, 560.0), (1080.0, 720.0)] {
                let rail = Rect::new(width - SIDEBAR_WIDTH, 0.0, SIDEBAR_WIDTH, height);
                st.tab = ActiveTab::Home;
                let home = build_scene(&st, width, height, None, None);
                let controls = |scene: &Scene| {
                    scene
                        .hits
                        .iter()
                        .filter(|hit| {
                            hit.rect.x >= rail.x
                                && matches!(
                                    hit.action,
                                    UiAction::SwitchTab(_) | UiAction::ToggleTheme
                                )
                        })
                        .map(|hit| (hit.action.clone(), hit.rect))
                        .collect::<Vec<_>>()
                };
                for tab in ActiveTab::ALL {
                    st.tab = tab;
                    let scene = build_scene(&st, width, height, None, None);
                    assert_eq!(
                        controls(&scene),
                        controls(&home),
                        "rail targets moved in {tab:?}"
                    );
                    assert!(scene.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::FillRect { rect, color } if *rect == rail && *color == shell.sidebar
                    )));
                    let active = scene
                        .hits
                        .iter()
                        .find(|hit| hit.action == UiAction::SwitchTab(tab))
                        .unwrap();
                    assert!(scene.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::FillRoundedRect { rect, color, .. }
                            if *rect == active.rect && *color == shell.nav_active
                    )));
                    let expected_canvas = if tab == ActiveTab::Home {
                        shell.canvas
                    } else {
                        feature.canvas
                    };
                    assert!(matches!(
                        scene.cmds.first(), Some(DrawCmd::FillRect { color, .. }) if *color == expected_canvas
                    ));
                    if !matches!(tab, ActiveTab::Home | ActiveTab::Overview) {
                        assert!(scene.cmds.iter().any(|cmd| matches!(
                            cmd, DrawCmd::Text { text, color, .. }
                                if text == "تشغيل كمسؤول" && *color == feature.warning_fg
                        )));
                    }
                }
            }
        }
    }

    #[test]
    fn sidebar_tabs_never_overlap_each_other() {
        let st = AppState::demo_preview(r"G:\FaddaData".into(), false);
        let scene = build_scene(&st, 1060.0, 720.0, None, None);
        let tab_rects: Vec<Rect> = scene
            .hits
            .iter()
            .filter(|h| matches!(h.action, UiAction::SwitchTab(_)))
            .map(|h| h.rect)
            .collect();
        assert_eq!(tab_rects.len(), ActiveTab::ALL.len());
        for i in 0..tab_rects.len() {
            for j in (i + 1)..tab_rects.len() {
                assert!(
                    tab_rects[i].intersect(tab_rects[j]).is_none(),
                    "sidebar tabs {i} and {j} overlapped"
                );
            }
        }
    }

    #[test]
    fn revealing_duplicate_entry_keeps_the_subtab_and_picker_visible() {
        let mut st = AppState::demo_preview(r"X:\Synthetic".into(), false);
        let picker = UiAction::PickDuplicateFiles;
        let subtab = UiAction::SetCleanerSubTab(CleanerSubTab::Duplicates);
        let build = |state: &AppState| build_scene(state, 800.0, 500.0, None, None);

        assert_eq!(build(&st).reveal_duplicate_entry(), None);
        st.cleaner_subtab = CleanerSubTab::Duplicates;
        let top = build(&st);
        assert_eq!(top.keyboard_activation(&picker, false), None);
        let next = top.reveal_duplicate_entry().expect("duplicate entry");
        assert!(next > 0.0 && next <= top.max_scroll);
        st.set_current_scroll(next);
        let shown = build(&st);
        assert_eq!(shown.reveal_duplicate_entry(), Some(next));
        assert_eq!(
            shown.keyboard_activation(&subtab, false),
            Some(subtab.clone())
        );
        assert_eq!(
            shown.keyboard_activation(&picker, false),
            Some(picker.clone())
        );
        assert_eq!(shown.keyboard_activation(&picker, true), None);
        let rect = shown.keyboard_target(&picker).unwrap().rect;
        assert_eq!(
            shown.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
            Some(&picker)
        );

        assert!(st.duplicate_review.select(vec![
            PathBuf::from(r"X:\Synthetic\one.bin"),
            PathBuf::from(r"X:\Synthetic\two.bin"),
        ]));
        assert!(st.duplicate_review.begin().is_some());
        st.set_current_scroll(0.0);
        let busy = build(&st);
        assert!(busy.keyboard_target(&picker).is_none());
        let busy_scroll = busy
            .reveal_duplicate_entry()
            .expect("busy card remains discoverable");
        st.set_current_scroll(busy_scroll);
        let busy = build(&st);
        let card = busy.duplicate_entry.unwrap();
        assert!(busy.content_viewport.contains(card.x, card.y));
        assert!(busy.content_viewport.contains(card.right(), card.bottom()));
        assert_eq!(busy.keyboard_activation(&subtab, false), Some(subtab));
        assert!(busy.keyboard_target(&picker).is_none());
    }

    #[test]
    fn explicit_duplicate_tab_reports_main_data_only_and_never_exposes_cleanup() {
        use crate::duplicate_review::{DuplicateReview, MatchGroup};

        let mut st = AppState::demo_preview(r"G:\FaddaData".into(), true);
        st.cleaner_subtab = CleanerSubTab::Duplicates;
        let p = Palette::for_theme(st.theme);
        let mut b = Builder::new(p, None, None);
        build_cleaner_duplicates_panel(&mut b, &st, 0.0, 0.0, 500.0);
        assert!(b
            .hits
            .iter()
            .any(|h| h.action == UiAction::PickDuplicateFiles));
        assert!(!b
            .hits
            .iter()
            .any(|h| h.action == UiAction::VerifyDuplicateFiles));
        assert!(b.cmds.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::Text { text, rtl: true, .. }
                if text.contains("البيانات الأساسية فقط")
                    && text.contains("من غير بيانات NTFS الإضافية أو خصائص الملف")
                    && text.contains("مفيش حذف أو حجر")
        )));

        st.duplicate_review
            .select(vec![PathBuf::from(r"C:\a.bin"), PathBuf::from(r"C:\b.bin")]);
        let mut b = Builder::new(p, None, None);
        build_cleaner_duplicates_panel(&mut b, &st, 0.0, 0.0, 500.0);
        assert!(b
            .hits
            .iter()
            .any(|h| h.action == UiAction::VerifyDuplicateFiles));

        let request = st.duplicate_review.begin().unwrap();
        let mut b = Builder::new(p, None, None);
        build_cleaner_duplicates_panel(&mut b, &st, 0.0, 0.0, 500.0);
        assert!(b.cmds.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::Text { text, rtl: true, .. }
                if text == "جارٍ التحقق من البيانات الأساسية للملفات المختارة فقط"
        )));

        let report = DuplicateReview {
            groups: vec![MatchGroup {
                input_numbers: vec![1, 2],
                logical_bytes_per_file: 2 * 1024 * 1024,
            }],
            accepted_inputs: 2,
            ..DuplicateReview::default()
        };
        assert!(st.duplicate_review.finish(request.id, Ok(report)));
        let mut b = Builder::new(p, None, None);
        build_cleaner_duplicates_panel(&mut b, &st, 0.0, 0.0, 500.0);
        assert!(b.cmds.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::Text { text, rtl: true, .. }
                if text.starts_with("1 مجموعة تطابقت بياناتها الأساسية وقت التحقق • للعرض فقط\n")
        )));
        assert!(b.cmds.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::Text { text, .. } if text.contains("حجم البيانات الأساسية لكل ملف:")
        )));
        assert!(b.cmds.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::Text { text, rtl: true, .. }
                if text == "المساحة اللي ممكن تتحرّر مش محسوبة."
        )));
        assert!(b.cmds.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::Text { text, rtl: true, .. }
                if text == "الأسماء المختلفة لنفس الملف مش نسخ منفصلة."
        )));
        // Intentional UX extension: exactly the two original operational
        // actions, plus only two typed local review-intent keys. No cleanup,
        // writer, Smart selection or save action has been added.
        let mut operational = Vec::new();
        let mut local = Vec::new();
        for hit in &b.hits {
            match &hit.action {
                UiAction::PickDuplicateFiles | UiAction::VerifyDuplicateFiles => {
                    operational.push(hit.action.clone())
                }
                UiAction::SetDuplicateRetentionIntent { .. } => local.push(hit.action.clone()),
                unexpected => panic!("unexpected duplicate review target: {unexpected:?}"),
            }
        }
        assert_eq!(
            operational,
            [UiAction::PickDuplicateFiles, UiAction::VerifyDuplicateFiles]
        );
        assert_eq!(
            local,
            [1, 2].map(|input_number| UiAction::SetDuplicateRetentionIntent {
                report_id: request.id,
                group_index: 0,
                revision: 0,
                input_number,
                keep: true,
            })
        );
    }

    #[test]
    fn duplicate_local_intent_partial_identifying_row_has_no_pointer_hit_and_reveals_before_key() {
        use crate::duplicate_review::{DuplicateReview, MatchGroup};
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Duplicates;
        let paths: Vec<_> = (1..=16)
            .map(|n| PathBuf::from(format!(r"G:\Fixture\file-{n}.bin")))
            .collect();
        assert!(state.duplicate_review.select(paths.clone()));
        let id = state.duplicate_review.begin().unwrap().id;
        assert!(state.duplicate_review.finish(
            id,
            Ok(DuplicateReview {
                groups: vec![MatchGroup {
                    input_numbers: vec![1, 16],
                    logical_bytes_per_file: 2 * 1024 * 1024
                }],
                accepted_inputs: 16,
                unverified: 14,
                ..Default::default()
            })
        ));
        let key = retention_action(state.duplicate_review.retention_offer(1).unwrap().intent);
        let top = build_scene(&state, 640.0, 460.0, None, None);
        let button = top.keyboard_target(&key).unwrap().rect;
        // Button alone is fully visible after manual scroll, but its identifying
        // row starts above the viewport. It must not accept pointer or Enter.
        state.set_current_scroll((button.y - 8.0).clamp(0.0, top.max_scroll));
        let clipped = build_scene(&state, 640.0, 460.0, None, None);
        let button = clipped.keyboard_target(&key).unwrap().rect;
        let view = clipped.content_viewport;
        let row = clipped.keyboard_evidence_rect(&key).unwrap();
        assert_eq!(view.intersect(button), Some(button));
        assert_ne!(view.intersect(row), Some(row));
        assert_eq!(clipped.keyboard_activation(&key, false), None);
        assert_eq!(clipped.keyboard_activation(&key, true), None);
        assert!(!clipped.hits.iter().any(|hit| hit.action == key));
        assert_ne!(
            clipped.hit_test(button.x + button.w / 2.0, button.y + button.h / 2.0),
            Some(&key)
        );
        for operational in [UiAction::PickDuplicateFiles, UiAction::VerifyDuplicateFiles] {
            assert_eq!(
                clipped.keyboard_evidence_rect(&operational),
                Some(clipped.keyboard_target(&operational).unwrap().rect)
            );
        }
        let anchor = state.duplicate_review.retention_offer(1).unwrap().anchor;
        assert!(anchor.is_none());
        state.set_current_scroll(clipped.reveal_keyboard_target(&key).unwrap());
        let revealed = build_scene(&state, 640.0, 460.0, None, None);
        let button = revealed.keyboard_target(&key).unwrap().rect;
        let whole_row = revealed.keyboard_evidence_rect(&key).unwrap();
        assert_eq!(
            revealed.content_viewport.intersect(whole_row),
            Some(whole_row)
        );
        assert!(revealed
            .hits
            .iter()
            .any(|hit| hit.action == key && hit.rect == button));
        assert_eq!(
            revealed.hit_test(button.x + button.w / 2.0, button.y + button.h / 2.0),
            Some(&key)
        );
        assert_eq!(revealed.keyboard_activation(&key, false), Some(key.clone()));
        assert!(state
            .duplicate_review
            .retention_offer(1)
            .unwrap()
            .anchor
            .is_none());
        println!("RETENTION_ROW_POINTER_GATE clipped_identity_no_pointer_or_enter=true full_row_reveal_then_separate_activation=true other_operational_geometry_unchanged=true no_worker_or_action_invoked=true");
    }

    #[test]
    fn duplicate_local_intent_scene_keys_are_exact_read_only_and_scope_bound() {
        use crate::duplicate_review::retention_anchor::{OTHER_AR, SCOPE_AR, UNMARKED_AR};
        use crate::duplicate_review::{DuplicateReview, MatchGroup, RejectedInput};
        use crate::state::TransferSubTab;
        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Duplicates;
        state.selected_smart_ids.insert("independent-smart".into());
        state
            .selected_safe_paths
            .insert(PathBuf::from(r"G:\Fixture\independent-safe"));
        let original_smart = state.selected_smart_ids.clone();
        let original_safe = state.selected_safe_paths.clone();
        let paths = vec![
            PathBuf::from(r"G:\Fixture\one.bin"),
            PathBuf::from(r"G:\Fixture\ليلى\نسخة.bin"),
            PathBuf::from(r"G:\Fixture\alias.bin"),
            PathBuf::from(r"G:\Fixture\four.bin"),
            PathBuf::from(r"G:\Fixture\five.bin"),
            PathBuf::from(r"G:\Fixture\unverified.bin"),
        ];
        assert!(state.duplicate_review.select(paths.clone()));
        let request = state.duplicate_review.begin().unwrap();
        let report = DuplicateReview {
            groups: vec![
                MatchGroup {
                    input_numbers: vec![1, 2],
                    logical_bytes_per_file: 2 * 1024 * 1024,
                },
                MatchGroup {
                    input_numbers: vec![4, 5],
                    logical_bytes_per_file: 3 * 1024 * 1024,
                },
            ],
            rejected: vec![RejectedInput {
                input_number: 3,
                reason: "same file or hard-link alias".into(),
            }],
            accepted_inputs: 5,
            unverified: 1,
            limit_reached: true,
            ..Default::default()
        };
        assert!(state
            .duplicate_review
            .finish(request.id, Ok(report.clone())));
        let action_for = |state: &AppState, n| {
            retention_action(state.duplicate_review.retention_offer(n).unwrap().intent)
        };
        let two = action_for(&state, 2);
        let other_group = action_for(&state, 4);
        let old_one = action_for(&state, 1);
        let has_text = |scene: &Scene, needle: &str| {
            scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == needle))
        };
        let local_keys = |scene: &Scene| {
            scene
                .keyboard_targets
                .iter()
                .filter_map(|target| match &target.action {
                    UiAction::SetDuplicateRetentionIntent { input_number, .. } => {
                        Some(*input_number)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };

        // Existing operational actions can never enter the local dispatcher.
        for action in [
            UiAction::PickDuplicateFiles,
            UiAction::VerifyDuplicateFiles,
            UiAction::RequestConfirmClean,
            UiAction::ConfirmClean,
            UiAction::QuarantineSelectedSmart,
            UiAction::ToggleSmartSelectAll,
            UiAction::QuarantineTreePath(PathBuf::from(r"G:\Fixture\benign")),
        ] {
            assert_eq!(apply_duplicate_retention_local(&mut state, &action), None);
        }
        for (width, height) in [(640.0, 460.0), (820.0, 560.0), (1200.0, 800.0)] {
            state.set_current_scroll(0.0);
            let top = build_scene(&state, width, height, None, None);
            assert_eq!(local_keys(&top), [1, 2, 4, 5]);
            assert!(has_text(&top, SCOPE_AR) && has_text(&top, UNMARKED_AR));
            assert!(!has_text(&top, OTHER_AR));
            let path_text = paths[1].to_string_lossy();
            let path_rect = top
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } if text == path_text.as_ref() => Some(*rect),
                    _ => None,
                })
                .expect("original Unicode path projection");
            let target = top.keyboard_target(&two).unwrap();
            assert!(path_rect.bottom() < target.rect.y);
            let scroll = top.reveal_keyboard_target(&two).unwrap();
            state.set_current_scroll(scroll);
            let visible = build_scene(&state, width, height, None, None);
            let rect = visible.keyboard_target(&two).unwrap().rect;
            assert_eq!(visible.content_viewport.intersect(rect), Some(rect));
            assert_eq!(
                visible.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
                Some(&two)
            );
            assert_eq!(visible.keyboard_activation(&two, true), None);
            assert_eq!(visible.keyboard_activation(&two, false), Some(two.clone()));
        }

        // A legitimate keyboard/pointer local action changes only the intent.
        let updated = apply_duplicate_retention_local(&mut state, &two).unwrap();
        assert_eq!(updated, action_for(&state, 2));
        assert_ne!(updated, two);
        assert_eq!(
            state.duplicate_review.retention_offer(2).unwrap().anchor,
            Some(2)
        );
        assert_eq!(
            state.duplicate_review.retention_offer(1).unwrap().anchor,
            Some(2)
        );
        assert_eq!(action_for(&state, 4), other_group);
        assert_eq!(apply_duplicate_retention_local(&mut state, &old_one), None);
        assert_eq!(apply_duplicate_retention_local(&mut state, &two), None);
        let marked = build_scene(&state, 1200.0, 800.0, None, None);
        assert!(has_text(&marked, SCOPE_AR) && has_text(&marked, OTHER_AR));
        assert!(has_text(&marked, "نية احتفاظك • مجموعة 1"));
        assert!(has_text(&marked, "للمراجعة فقط • مجموعة 1"));
        assert!(!has_text(&marked, UNMARKED_AR));
        assert!(marked.keyboard_target(&two).is_none());
        assert!(marked.keyboard_target(&updated).is_some());
        assert_eq!(marked.keyboard_activation(&two, false), None);
        assert_eq!(marked.keyboard_activation(&updated, true), None);

        // Every offered local key is still report/group scoped. Busy or
        // unrelated page/confirmation never accepts even a once-valid key.
        state.cleaner_busy = true;
        assert_eq!(apply_duplicate_retention_local(&mut state, &updated), None);
        assert!(local_keys(&build_scene(&state, 820.0, 560.0, None, None)).is_empty());
        state.cleaner_busy = false;
        state.pending_clean = Some(crate::state::CleanupSelection {
            scan_id: 42,
            drive: "G".into(),
            paths: vec![PathBuf::from(r"G:\Fixture\unrelated")],
            estimated_bytes: 10,
        });
        assert_eq!(apply_duplicate_retention_local(&mut state, &updated), None);
        assert!(local_keys(&build_scene(&state, 820.0, 560.0, None, None)).is_empty());
        state.pending_clean = None;
        state.cleaner_subtab = CleanerSubTab::Smart;
        assert_eq!(apply_duplicate_retention_local(&mut state, &updated), None);
        state.cleaner_subtab = CleanerSubTab::Duplicates;
        assert_eq!(state.selected_smart_ids, original_smart);
        assert_eq!(state.selected_safe_paths, original_safe);
        assert_eq!(state.duplicate_review.paths(), paths);
        assert_eq!(state.duplicate_review.outcome(), Some(&Ok(report.clone())));

        // Leaving the review retires only keep intent. Historical verification
        // remains readable; a stale key cannot resurrect it on return.
        state.set_navigation_view(ActiveTab::Home, TransferSubTab::BackupRestore);
        state.set_navigation_view(ActiveTab::Cleaner, TransferSubTab::BackupRestore);
        assert_eq!(state.duplicate_review.outcome(), Some(&Ok(report.clone())));
        assert!(state.duplicate_review.retention_offer(1).is_none());
        assert_eq!(apply_duplicate_retention_local(&mut state, &updated), None);
        assert!(local_keys(&build_scene(&state, 820.0, 560.0, None, None)).is_empty());
        // Reverification, not a previous report/intent, creates fresh choices.
        let next = state.duplicate_review.begin().unwrap();
        assert!(state.duplicate_review.finish(next.id, Ok(report)));
        let fresh = action_for(&state, 2);
        assert_ne!(fresh, updated);
        assert_eq!(apply_duplicate_retention_local(&mut state, &updated), None);
        assert!(state
            .duplicate_review
            .retention_offer(2)
            .unwrap()
            .anchor
            .is_none());
        assert!(apply_duplicate_retention_local(&mut state, &fresh).is_some());
        println!("LOCAL_RETENTION_SCENE three_viewports=true exact_ordinal_path_geometry_and_reveal=true repeat_and_stale_keys_refused=true only_local_dispatch=true busy_confirm_other_subtab_refused=true independent_smart_safe_unchanged=true navigation_retires_intent_not_report=true no_worker_picker_or_live_render=true");
    }

    fn cleaner_count_grid_fixture(safe_count: usize, smart_count: usize) -> AppState {
        // Bounded synthetic metadata only; no actual files, folders, scans or workers.
        assert!(safe_count <= 10000 && smart_count <= 10000);
        let mut state = AppState::demo_preview(r"G:\Fixture".into(), false);
        state.tab = ActiveTab::Cleaner;
        let seed = state.analyzed_items[0].clone();
        state.analyzed_items = (0..safe_count)
            .map(|i| fadda_core::AnalyzedItem {
                path: PathBuf::from(format!(r"C:\Fixture\grid-safe-{i}")),
                ..seed.clone()
            })
            .collect();
        state.summary = Some(crate::UiSummary::from_items(
            &state.analyzed_items,
            1,
            false,
            None,
            None,
            None,
        ));
        state.completed_clean_scan = Some(17);
        state.selected_safe_paths.clear();
        state.inventory = Some(fadda_core::DriveInventoryReport {
            drive_letter: state.cleaner_drive.clone(),
            file_candidate_coverage: fadda_core::FileCandidateCoverage::RecordedBounded {
                retained: smart_count,
            },
            smart_findings: (0..smart_count)
                .map(|i| {
                    smart_layout_finding(
                        &format!("grid-smart-{i}"),
                        SmartFileCategory::ObservationOnly,
                        1,
                    )
                })
                .collect(),
            ..Default::default()
        });
        state
    }

    fn cleaner_count_grid_rects(
        scene: &Scene,
        state: &AppState,
        safe_count: usize,
        smart_count: usize,
    ) -> Vec<Rect> {
        let palette = Palette::for_theme(state.theme);
        CleanerSubTab::ALL
            .iter()
            .map(|sub| {
                let label = match sub {
                    CleanerSubTab::Safe => format!("{} ({safe_count})", sub.label_ar()),
                    CleanerSubTab::Smart => format!("{} ({smart_count})", sub.label_ar()),
                    _ => sub.label_ar().to_owned(),
                };
                let active = state.cleaner_subtab == *sub;
                let matches: Vec<_> = scene
                    .cmds
                    .iter()
                    .filter_map(|cmd| match cmd {
                        DrawCmd::Text {
                            text,
                            rect,
                            size,
                            weight: TextWeight::SemiBold,
                            rtl: true,
                            align: TextAlign::Center,
                            valign: VAlign::Center,
                            wrap: false,
                            color,
                        } if *text == label && *size == 13.0 && rect.h == 34.0 => {
                            Some((*rect, *color))
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(matches.len(), 1, "exact current fixed label: {label}");
                let (label_rect, ink) = matches[0];
                assert_eq!(ink, if active { Color::WHITE } else { palette.ink });
                let button = Rect::new(
                    label_rect.x - 8.0,
                    label_rect.y,
                    label_rect.w + 16.0,
                    label_rect.h,
                );
                let fills: Vec<_> = scene
                    .cmds
                    .iter()
                    .filter_map(|cmd| match cmd {
                        DrawCmd::FillRoundedRect {
                            rect,
                            radius,
                            color,
                        } if *rect == button && *radius == 9.0 => Some(*color),
                        _ => None,
                    })
                    .collect();
                assert_eq!(
                    fills,
                    [if active {
                        palette.accent_fill
                    } else {
                        palette.ghost_bg
                    }]
                );
                let key = scene.keyboard_target(&UiAction::SetCleanerSubTab(*sub));
                assert_eq!(key.unwrap().rect, button);
                button
            })
            .collect()
    }

    #[test]
    fn cleaner_count_grid_actual_fixed_label_geometry_rtl_order_and_caps() {
        let mut cases = 0;
        for (safe, smart, compact_columns, normal_columns) in [
            (0, 0, 2, 4),
            (4, 4, 2, 4),
            (9, 9, 2, 4),
            (10, 0, 2, 2),
            (0, 10, 2, 2),
            (9999, 0, 2, 2),
            (0, 9999, 2, 2),
            (10000, 0, 1, 1),
            (0, 10000, 1, 1),
        ] {
            let mut state = cleaner_count_grid_fixture(safe, smart);
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                state.theme = theme;
                for width in [640.0_f32, 819.0, 820.0, 1060.0] {
                    let (columns, min_label_width) = if width < 820.0 {
                        (
                            compact_columns,
                            if compact_columns == 1 { 316.0 } else { 146.0 },
                        )
                    } else {
                        (
                            normal_columns,
                            match normal_columns {
                                4 => 106.0,
                                2 => 146.0,
                                _ => 316.0,
                            },
                        )
                    };
                    let rows = 4 / columns;
                    let vp_w = width - SIDEBAR_WIDTH;
                    let w = (vp_w - CONTENT_PAD_X * 2.0).clamp(320.0, CONTENT_MAX_WIDTH);
                    let x = ((vp_w - w) * 0.5).max(CONTENT_PAD_X);
                    let btn_w = (w - 20.0 - 8.0 * (columns as f32 - 1.0)) / columns as f32;
                    assert!(btn_w - 16.0 >= min_label_width);
                    for sub in CleanerSubTab::ALL {
                        state.cleaner_subtab = sub;
                        state.set_current_scroll(0.0);
                        let top = build_scene(&state, width, 460.0, None, None);
                        let rects = cleaner_count_grid_rects(&top, &state, safe, smart);
                        let panel = Rect::new(x, rects[0].y - 6.0, w, 46.0 * rows as f32);
                        assert!(top.cmds.iter().any(|cmd| matches!(
                            cmd,
                            DrawCmd::FillRoundedRect { rect, radius, .. }
                                if *rect == panel && *radius == 12.0
                        )));
                        for (i, rect) in rects.iter().enumerate() {
                            let col = (i % columns) as f32;
                            let row = (i / columns) as f32;
                            assert_eq!(
                                *rect,
                                Rect::new(
                                    panel.right() - 10.0 - (col + 1.0) * btn_w - col * 8.0,
                                    panel.y + 6.0 + row * 46.0,
                                    btn_w,
                                    34.0,
                                )
                            );
                            assert_eq!(panel.intersect(*rect), Some(*rect));
                            assert!(rects
                                .iter()
                                .take(i)
                                .all(|prior| prior.intersect(*rect).is_none()));
                            if columns == 4 {
                                // Exact existing one-row formula, not a redesigned normal strip.
                                let old_w = (w - 20.0 - 8.0 * 3.0) / 4.0;
                                let old_x = panel.right()
                                    - 10.0
                                    - (i as f32 + 1.0) * old_w
                                    - i as f32 * 8.0;
                                assert_eq!(*rect, Rect::new(old_x, panel.y + 6.0, old_w, 34.0));
                            }
                        }
                        let offset = (panel.bottom() + 8.0 - top.content_viewport.bottom())
                            .clamp(0.0, top.max_scroll);
                        state.set_current_scroll(offset);
                        let shown = build_scene(&state, width, 460.0, None, None);
                        let visible = cleaner_count_grid_rects(&shown, &state, safe, smart);
                        assert_eq!(
                            shown.content_viewport.intersect(Rect::new(
                                panel.x,
                                panel.y - offset,
                                panel.w,
                                panel.h,
                            )),
                            Some(Rect::new(panel.x, panel.y - offset, panel.w, panel.h))
                        );
                        let order: Vec<_> = shown
                            .keyboard_targets
                            .iter()
                            .filter_map(|target| match target.action {
                                UiAction::SetCleanerSubTab(tab) => Some(tab),
                                _ => None,
                            })
                            .collect();
                        assert_eq!(order, CleanerSubTab::ALL);
                        for (i, rect) in visible.iter().enumerate() {
                            let action = UiAction::SetCleanerSubTab(CleanerSubTab::ALL[i]);
                            assert_eq!(shown.content_viewport.intersect(*rect), Some(*rect));
                            let hit = shown.hits.iter().find(|h| h.action == action).unwrap();
                            assert_eq!(hit.rect, *rect);
                            assert_eq!(
                                shown.hit_test(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5),
                                Some(&action)
                            );
                            assert_eq!(
                                shown.keyboard_activation(&action, false),
                                Some(action.clone())
                            );
                            assert_eq!(shown.keyboard_activation(&action, true), None);
                        }
                        if sub == CleanerSubTab::Safe {
                            let count = shown
                                .keyboard_targets
                                .iter()
                                .filter(|h| matches!(h.action, UiAction::ToggleSafeItem(_)))
                                .count();
                            assert_eq!(count, safe.min(40));
                            assert_eq!(
                                shown.keyboard_target(&UiAction::SafePageNext).is_some(),
                                safe > 40
                            );
                            assert!(shown
                                .keyboard_target(&UiAction::RequestConfirmClean)
                                .is_none());
                        }
                        if sub == CleanerSubTab::Smart {
                            let count = shown
                                .cmds
                                .iter()
                                .filter(|c| matches!(c, DrawCmd::Text { text, .. } if text.starts_with("grid-smart-")))
                                .count();
                            assert_eq!(count, smart.min(150));
                            assert!(!shown.hits.iter().any(|h| smart_layout_action(&h.action)));
                            assert!(!shown
                                .keyboard_targets
                                .iter()
                                .any(|h| smart_layout_action(&h.action)));
                        }
                        cases += 1;
                    }
                }
            }
        }
        assert_eq!(cases, 288);
        println!(
            "CLEANER_FIXED_GRID_SCENES cases={cases} actual_fixed_labels_rtl_order_hits_caps=true"
        );
    }

    #[test]
    fn cleaner_count_grid_reflow_shifts_only_downstream_and_clamps_collapsed_scroll() {
        let mut four = cleaner_count_grid_fixture(9, 0);
        let mut two = cleaner_count_grid_fixture(10, 0);
        let mut one = cleaner_count_grid_fixture(10000, 0);
        for state in [&mut four, &mut two, &mut one] {
            state.cleaner_subtab = CleanerSubTab::Duplicates;
        }
        let a = build_scene(&four, 820.0, 3000.0, None, None);
        let b = build_scene(&two, 820.0, 3000.0, None, None);
        let c = build_scene(&one, 820.0, 3000.0, None, None);
        let strip_y = cleaner_count_grid_rects(&a, &four, 9, 0)[0].y - 6.0;
        let above = |scene: &Scene| {
            scene
                .hits
                .iter()
                .filter(|h| h.rect.bottom() <= strip_y)
                .map(|h| (h.action.clone(), h.rect))
                .collect::<Vec<_>>()
        };
        let above_four = above(&a);
        assert!(!above_four.is_empty());
        assert_eq!(above_four, above(&b));
        assert_eq!(above_four, above(&c));
        assert_eq!(b.content_height - a.content_height, 46.0);
        assert_eq!(c.content_height - a.content_height, 138.0);
        let picker = UiAction::PickDuplicateFiles;
        let base = a.keyboard_target(&picker).unwrap().rect;
        for (scene, delta) in [(&b, 46.0), (&c, 138.0)] {
            let moved = scene.keyboard_target(&picker).unwrap().rect;
            assert_eq!(moved, Rect::new(base.x, base.y + delta, base.w, base.h));
            assert_eq!(
                scene.hit_test(moved.x + moved.w * 0.5, moved.y + moved.h * 0.5),
                Some(&picker)
            );
        }

        // A count collapse on the same viewport must use current clamped
        // geometry before pointer/focus review, not the previous tall extent.
        let tall = build_scene(&one, 820.0, 460.0, None, None);
        let stale = tall.max_scroll;
        four.set_current_scroll(stale);
        let raw = build_scene_at_scroll(&four, 820.0, 460.0, None, None, stale);
        assert!(stale > raw.max_scroll);
        let clamped = build_scene(&four, 820.0, 460.0, None, None);
        let canonical = build_scene_at_scroll(&four, 820.0, 460.0, None, None, raw.max_scroll);
        assert_eq!(clamped.scroll_offset, raw.max_scroll);
        assert_eq!(format!("{clamped:?}"), format!("{canonical:?}"));
        // Pure layout does not mutate the host's actual scroll state.
        assert_eq!(four.current_scroll(), stale);
        for valid in [0.0, raw.max_scroll * 0.5, raw.max_scroll] {
            four.set_current_scroll(valid);
            let same = build_scene(&four, 820.0, 460.0, None, None);
            let direct = build_scene_at_scroll(&four, 820.0, 460.0, None, None, valid);
            assert_eq!(format!("{same:?}"), format!("{direct:?}"));
        }
        println!("CLEANER_FIXED_GRID_DOWNSTREAM deltas=46,138 normal_valid_scroll_exact=true stale_clamped_exact=true");
    }

    #[test]
    fn cleaner_read_only_smart_tree_keys_preserve_drill_and_retire_direct_tree_action() {
        for sub in CleanerSubTab::ALL {
            assert!(scoped_keyboard_action(&UiAction::SetCleanerSubTab(sub)));
        }
        for action in [
            UiAction::ToggleSmartFinding("synthetic".into()),
            UiAction::ToggleSmartSelectAll,
            UiAction::QuarantineSelectedSmart,
            UiAction::DrillTreeNode(7, "synthetic".into()),
            UiAction::QuarantineTreePath(PathBuf::from(r"C:\Fixture\cached")),
            UiAction::RunUndo,
        ] {
            assert!(!scoped_keyboard_action(&action));
        }
        // These two existing keys have not been expanded or removed by the
        // new read-only view selectors.
        assert!(scoped_keyboard_action(&UiAction::RunAnalyze));
        assert!(scoped_keyboard_action(&UiAction::TreeGoUp));

        let mut state = cleaner_count_grid_fixture(4, 4);
        state.cleaner_subtab = CleanerSubTab::Smart;
        state.clean_scan_id = 17;
        let finding = &mut state.inventory.as_mut().unwrap().smart_findings[0];
        finding.category = SmartFileCategory::OldInstaller;
        let id = finding.id.clone();
        state.selected_smart_ids.insert(id.clone());
        let smart = build_scene(&state, 820.0, 2000.0, None, None);
        for action in [
            UiAction::ToggleSmartFinding(id),
            UiAction::QuarantineSelectedSmart,
        ] {
            assert!(smart.hits.iter().any(|hit| hit.action == action));
            assert!(smart.keyboard_target(&action).is_none());
            assert_eq!(smart.keyboard_activation(&action, false), None);
        }
        state.cleaner_subtab = CleanerSubTab::Tree;
        state.tree_stack = vec![(5, "cached-parent".into())];
        let path = PathBuf::from(r"C:\Fixture\cached");
        state.tree_nodes = vec![fadda_core::TreeNodeSummary {
            frn: 7,
            parent_frn: 5,
            name: "cached".into(),
            full_path: path.clone(),
            size_bytes: 1,
            pct_of_drive: None,
            file_count: 1,
            is_dir: true,
            mtime_secs: 0,
        }];
        let tree = build_scene(&state, 820.0, 2000.0, None, None);
        let drill = UiAction::DrillTreeNode(7, "cached".into());
        assert!(tree.hits.iter().any(|hit| hit.action == drill));
        assert!(tree.keyboard_target(&drill).is_none());
        assert_eq!(tree.keyboard_activation(&drill, false), None);
        let retired = UiAction::QuarantineTreePath(path);
        assert!(!tree.hits.iter().any(|hit| hit.action == retired));
        assert!(tree.keyboard_target(&retired).is_none());
        assert_eq!(tree.keyboard_activation(&retired, false), None);
        assert!(tree.keyboard_target(&UiAction::TreeGoUp).is_some());

        // Deliberate cleanup preview continues to have its own restricted
        // keyboard list, including no newly navigable tab.
        state.cleaner_subtab = CleanerSubTab::Safe;
        state.toggle_safe_item(0);
        state.begin_safe_preview();
        assert!(state.pending_clean.is_some());
        let preview = build_scene(&state, 640.0, 2000.0, None, None);
        for sub in CleanerSubTab::ALL {
            let action = UiAction::SetCleanerSubTab(sub);
            assert!(preview.keyboard_target(&action).is_none());
            assert_eq!(preview.keyboard_activation(&action, false), None);
        }
        assert!(preview
            .keyboard_target(&UiAction::CancelConfirmClean)
            .is_some());
        assert!(preview.keyboard_target(&UiAction::ConfirmClean).is_some());
        println!("CLEANER_SMART_TREE_KEY_SCOPE only_two_new_read_only_selectors=true modal_and_existing_action_authority=true");
    }

    fn smart_layout_finding(
        id: &str,
        category: SmartFileCategory,
        size_mib: u64,
    ) -> fadda_core::SmartFinding {
        fadda_core::SmartFinding {
            id: id.into(),
            path: PathBuf::from(format!(r"G:\Fixture\{id}")),
            name: id.into(),
            size_bytes: size_mib * 1024 * 1024,
            file_count: 1,
            age_days: 1,
            category,
            reason_ar: "سبب للمراجعة".into(),
            is_dir: false,
            review_origin: fadda_core::SmartReviewOrigin::Unavailable,
            selected: false,
        }
    }

    fn smart_layout_action(action: &UiAction) -> bool {
        matches!(
            action,
            UiAction::ToggleSmartFinding(_)
                | UiAction::ToggleSmartSelectAll
                | UiAction::QuarantineSelectedSmart
        )
    }

    #[test]
    fn smart_recorded_name_escapes_preserve_identity_reasons_and_evidence() {
        use fadda_core::{DriveInventoryReport, FileCandidateCoverage};

        let raw_names = ["a\u{061c}\u{200e}ب", "x\u{200f}\u{202e}ع", "ع\u{0651}"];
        let shown_names = [r"a\u{61c}\u{200e}ب", r"x\u{200f}\u{202e}ع", "ع\u{0651}"];
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Smart;
        state.cleaner_drive = "G".into();
        state.drives.retain(|drive| drive.letter == "G");
        state.clean_scan_id = 7;
        state.completed_clean_scan = Some(7);
        state.cleaner_busy = false;
        let mut raw = vec![
            smart_layout_finding("eligible-raw-id", SmartFileCategory::OldInstaller, 7),
            smart_layout_finding("observation-raw-id", SmartFileCategory::ObservationOnly, 6),
            smart_layout_finding("ordinary-raw-id", SmartFileCategory::TempOrCache, 5),
        ];
        for (finding, name) in raw.iter_mut().zip(raw_names) {
            finding.name = name.into();
            finding.path = PathBuf::from(format!(r"G:\Fixture\{name}"));
        }
        raw[0].reason_ar = "سبب مسجّل: راجع قبل الحجر.".into();
        raw[1].reason_ar = "المراجعة فقط؛ لا يثبت الاحتفاظ.".into();
        raw[2].reason_ar = "راجع الملاحظات.".into();
        state.inventory = Some(DriveInventoryReport {
            drive_letter: "G".into(),
            file_candidate_coverage: FileCandidateCoverage::RecordedBounded { retained: 3 },
            smart_findings: raw.clone(),
            ..Default::default()
        });
        state.selected_smart_ids.insert(raw[0].id.clone());
        // A recorded observation selection still cannot add quarantine authority.
        state.selected_smart_ids.insert(raw[1].id.clone());
        let selected = state.selected_smart_ids.clone();
        let mut presentation_control = state.clone();
        for (finding, shown) in presentation_control
            .inventory
            .as_mut()
            .unwrap()
            .smart_findings
            .iter_mut()
            .zip(shown_names)
        {
            finding.name = shown.into();
        }

        for width in [352.0, 499.0, 500.0, 532.0] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                let palette = Palette::for_theme(theme);
                let mut b = Builder::new(palette, None, None);
                let mut control = Builder::new(palette, None, None);
                build_cleaner_smart_panel(&mut b, &state, 30.0, 20.0, width);
                build_cleaner_smart_panel(&mut control, &presentation_control, 30.0, 20.0, width);
                // Equal projection against the synthetic already-escaped names,
                // with original IDs, paths, reasons and selection on both sides.
                assert_eq!(b.cmds, control.cmds);
                let hits = |builder: &Builder<'_>| {
                    builder
                        .hits
                        .iter()
                        .map(|hit| (hit.action.clone(), hit.rect))
                        .collect::<Vec<_>>()
                };
                assert_eq!(hits(&b), hits(&control));
                assert!(b.keyboard_targets.is_empty());
                assert!(control.keyboard_targets.is_empty());
                let evidence = |builder: &Builder<'_>| {
                    builder
                        .smart_evidence_rows
                        .iter()
                        .map(|row| (row.key.clone(), row.rect))
                        .collect::<Vec<_>>()
                };
                assert_eq!(evidence(&b), evidence(&control));
                assert_eq!(b.smart_evidence_rows.len(), 3);
                for (ordinal, row) in b.smart_evidence_rows.iter().enumerate() {
                    assert_eq!(row.key.id, raw[ordinal].id);
                    assert_eq!(row.key.ordinal, ordinal);
                    assert_eq!(row.key.scan_id, 7);
                    assert_eq!(row.key.drive, "G");
                }
                let drawn_names: Vec<_> = b
                    .cmds
                    .iter()
                    .filter_map(|cmd| match cmd {
                        DrawCmd::Text {
                            text, rtl: false, ..
                        } if shown_names.contains(&text.as_str()) => Some(text.as_str()),
                        _ => None,
                    })
                    .collect();
                assert_eq!(drawn_names.as_slice(), &shown_names);
                for finding in &raw {
                    assert!(b.cmds.iter().any(|cmd| matches!(
                        cmd, DrawCmd::Text { text, .. } if text == &finding.reason_ar
                    )));
                    let action = UiAction::ToggleSmartFinding(finding.id.clone());
                    assert_eq!(
                        b.hits.iter().any(|hit| hit.action == action),
                        finding.offers_manual_quarantine()
                    );
                }
                assert!(!b.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text, .. }
                        if text == raw_names[0] || text == raw_names[1]
                )));
                assert_eq!(state.inventory.as_ref().unwrap().smart_findings, raw);
                assert_eq!(state.selected_smart_ids, selected);
            }
        }
    }

    #[test]
    fn smart_review_display_preserves_source_order_actions_and_distinct_uncertain_sizes() {
        use crate::smart_review_display::SMART_REVIEW_ORDER_AR;
        use SmartFileCategory::*;
        // Source order intentionally stands in for the existing descending
        // logical-size projection. This is a scene fixture, not a classifier run.
        let mut max = smart_layout_finding("max-recorded", ObservationOnly, 0);
        max.size_bytes = u64::MAX;
        let duplicate = smart_layout_finding("unverified-match", DuplicateCopy, 9);
        let leftover = smart_layout_finding("possible-leftover", DeadLeftover, 8);
        let mut installer = smart_layout_finding("installer-age-unknown", OldInstaller, 7);
        installer.age_days = 0;
        let mut system = smart_layout_finding("system-consequence", SystemReview, 6);
        system.reason_ar = "حذفها يلغي خيار الرجوع.".into();
        let cache = smart_layout_finding("possible-cache", TempOrCache, 5);
        let zero = smart_layout_finding("zero-recorded", ObservationOnly, 0);
        let expected = vec![max, duplicate, leftover, installer, system, cache, zero];
        let mut state = crate::state::smart_selection_fixture(expected.clone());
        state.selected_smart_ids.extend([
            expected[0].id.clone(),
            expected[1].id.clone(),
            expected[3].id.clone(),
            expected[6].id.clone(),
        ]);
        let before_selection = state.selected_smart_ids.clone();
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let mut b = Builder::new(Palette::for_theme(theme), None, None);
            build_cleaner_smart_panel(&mut b, &state, 30.0, 20.0, 532.0);
            let texts: Vec<&str> = b
                .cmds
                .iter()
                .filter_map(|cmd| match cmd {
                    DrawCmd::Text { text, .. } => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            let displayed_rows: Vec<&str> = texts
                .iter()
                .copied()
                .filter(|text| expected.iter().any(|row| row.name == *text))
                .collect();
            assert_eq!(
                displayed_rows,
                expected
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<Vec<_>>()
            );
            assert!(texts.contains(&SMART_REVIEW_ORDER_AR));
            for text in [
                "تطابق غير مؤكد",
                "بقايا محتملة",
                "تثبيت محتمل",
                "فئة نظام محتملة",
                "كاش / مؤقت محتمل",
                "حذفها يلغي خيار الرجوع.",
                "صفر مسجّل",
                "عند الحد",
                "فحص التكرار منفصل ولا يُشغَّل مع التحليل الأولي",
                "أعد الاختيار",
                "الاختيار اتغيّر؛ أعد تحديد العناصر.",
            ] {
                assert!(texts.contains(&text), "missing {text}");
            }
            assert_eq!(
                texts.iter().filter(|&&text| text == "منطقي مسجّل").count(),
                5
            );
            assert_eq!(texts.iter().filter(|&&text| text == "غير مؤكد").count(), 2);
            for unsupported in ["نسخة مكررة", "بقايا برنامج ممسوح", "ملف تثبيت قديم"]
            {
                assert!(!texts.contains(&unsupported));
            }
            let row_actions: Vec<_> = b
                .hits
                .iter()
                .filter_map(|hit| match &hit.action {
                    UiAction::ToggleSmartFinding(id) => Some(id.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                row_actions,
                expected
                    .iter()
                    .filter(|row| row.offers_manual_quarantine())
                    .map(|row| row.id.as_str())
                    .collect::<Vec<_>>()
            );
            assert!(b
                .hits
                .iter()
                .any(|hit| hit.action == UiAction::ToggleSmartSelectAll));
            // A formerly trimmed mixed selection now refuses the entire request.
            assert!(!b
                .hits
                .iter()
                .any(|hit| hit.action == UiAction::QuarantineSelectedSmart));
            assert_eq!(state.selected_smart_ids, before_selection);
            state.selected_smart_ids.clear();
            state.selected_smart_ids.insert(expected[3].id.clone());
            let mut valid = Builder::new(Palette::for_theme(theme), None, None);
            build_cleaner_smart_panel(&mut valid, &state, 30.0, 20.0, 532.0);
            assert!(valid
                .hits
                .iter()
                .any(|hit| hit.action == UiAction::QuarantineSelectedSmart));
            for text in ["حجر المختار", "المختار: 1 • الحجم المنطقي: 7.0 MB"]
            {
                assert!(valid.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text: actual, .. } if actual == text
                )));
            }
            state.selected_smart_ids = before_selection.clone();
            assert_eq!(state.inventory.as_ref().unwrap().smart_findings, expected);
        }
        println!("SMART_REVIEW_SCENE seven_rows_source_order=true two_themes=true bounded_hints_no_old_or_verified_match_claim=true recorded_logical_and_unknown_zero_max=true original_reason_preserved=true duplicate_route_separate=true invalid_mixed_selection_refused=true valid_current_selection_preserved=true no_live_render=true");
    }

    #[test]
    fn smart_observation_only_result_explains_why_there_is_no_quarantine_action() {
        let mut state = AppState::demo_preview(r"G:\Fixture".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Smart;
        let observation =
            smart_layout_finding("kept-for-review", SmartFileCategory::ObservationOnly, 9);
        let row = UiAction::ToggleSmartFinding(observation.id.clone());
        state.selected_smart_ids.insert(observation.id.clone());
        state.inventory = Some(fadda_core::DriveInventoryReport {
            file_candidate_coverage: fadda_core::FileCandidateCoverage::RecordedBounded {
                retained: 1,
            },
            smart_findings: vec![observation],
            ..Default::default()
        });

        let scene = build_scene(&state, 820.0, 460.0, None, None);
        for label in [
            "1 ملاحظة للعرض فقط",
            "مفيش عناصر متاحة للحجر في الفحص ده.",
            "ملاحظة فقط",
        ] {
            assert!(
                scene.cmds.iter().any(
                    |cmd| matches!(cmd, DrawCmd::Text { text, rtl: true, .. } if text == label)
                ),
                "{label}"
            );
        }
        assert!(!scene.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text == "حدد عناصر للحجر" || text == "الكل"
        )));
        assert!(!scene
            .hits
            .iter()
            .any(|hit| smart_layout_action(&hit.action)));
        for action in [
            row,
            UiAction::ToggleSmartSelectAll,
            UiAction::QuarantineSelectedSmart,
        ] {
            assert_eq!(scene.keyboard_activation(&action, false), None);
        }
    }

    #[test]
    fn smart_mixed_result_limits_quarantine_to_eligible_rows_and_disables_busy_controls() {
        let eligible = smart_layout_finding("eligible", SmartFileCategory::OldInstaller, 2);
        let observation =
            smart_layout_finding("observation", SmartFileCategory::ObservationOnly, 9);
        let eligible_action = UiAction::ToggleSmartFinding(eligible.id.clone());
        let observation_action = UiAction::ToggleSmartFinding(observation.id.clone());
        let mut state =
            crate::state::smart_selection_fixture(vec![eligible.clone(), observation.clone()]);
        state
            .selected_smart_ids
            .extend([eligible.id.clone(), observation.id.clone()]);
        let invalid = build_scene(&state, 820.0, 720.0, None, None);
        assert!(!invalid
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::QuarantineSelectedSmart));
        assert!(invalid.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text == "الاختيار اتغيّر؛ أعد تحديد العناصر."
        )));
        state.selected_smart_ids.remove(&observation.id);

        let ready = build_scene(&state, 820.0, 720.0, None, None);
        let has_target = |action: &UiAction| ready.hits.iter().any(|hit| &hit.action == action);
        assert!(has_target(&eligible_action));
        assert!(has_target(&UiAction::QuarantineSelectedSmart));
        assert!(has_target(&UiAction::ToggleSmartSelectAll));
        assert!(!has_target(&observation_action));
        assert!(ready.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text == "حجر المختار"
        )));
        assert!(ready.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text == "المختار: 1 • الحجم المنطقي: 2.0 MB"
        )));
        assert!(!ready.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text.starts_with("حجر آمن")
        )));

        state.cleaner_busy = true;
        let busy = build_scene(&state, 820.0, 720.0, None, None);
        assert!(!busy.hits.iter().any(|hit| smart_layout_action(&hit.action)));
    }

    #[test]
    fn smart_zero_move_error_replaces_old_named_results_with_rescan_guidance() {
        use crate::state::{ActionResult, WorkerEvent};

        const OLD_NAME: &str = "old-smart-fixture.txt";
        let finding = smart_layout_finding(OLD_NAME, SmartFileCategory::OldInstaller, 1);
        let mut state = crate::state::smart_selection_fixture(vec![finding.clone()]);
        state.selected_smart_ids.insert(finding.id.clone());

        let draws = |scene: &Scene, phrase: &str| {
            scene.cmds.iter().any(|cmd| {
                matches!(
                    cmd, DrawCmd::Text { text, .. } if text.contains(phrase)
                )
            })
        };
        let before = build_scene(&state, 820.0, 720.0, None, None);
        assert!(draws(&before, OLD_NAME));
        assert!(before
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::QuarantineSelectedSmart));

        state.cleaner_busy = true;
        state.apply_event(WorkerEvent::QuarantinedSmart {
            result: ActionResult::Err("لم يتم نقل أي عنصر للحجر (0 من 1).".into()),
            drives: state.drives.clone(),
            has_quarantine: false,
        });
        let after = build_scene(&state, 820.0, 720.0, None, None);
        assert!(draws(&after, "لم يتم نقل أي عنصر للحجر (0 من 1)"));
        assert!(draws(&after, "أعد الفحص لتحديث القائمة"));
        assert!(!draws(&after, OLD_NAME));
        assert!(!after
            .hits
            .iter()
            .any(|hit| smart_layout_action(&hit.action)));
    }

    #[test]
    fn smart_badge_distinguishes_no_inventory_from_verified_zero() {
        let mut state = AppState::demo_preview(r"G:\Fixture".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Smart;
        state.inventory = None;
        let label = CleanerSubTab::Smart.label_ar();
        let zero = format!("{label} (0)");
        let has_text = |scene: &Scene, expected: &str| {
            scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == expected))
        };
        let unavailable = build_scene(&state, 820.0, 460.0, None, None);
        assert!(has_text(&unavailable, label));
        assert!(!has_text(&unavailable, &zero));
        assert!(!unavailable
            .hits
            .iter()
            .any(|hit| smart_layout_action(&hit.action)));

        state.inventory = Some(fadda_core::DriveInventoryReport {
            file_candidate_coverage: fadda_core::FileCandidateCoverage::RecordedBounded {
                retained: 0,
            },
            ..Default::default()
        });
        let empty = build_scene(&state, 820.0, 460.0, None, None);
        assert!(has_text(&empty, &zero));
        assert!(has_text(&empty, "مفيش عناصر متاحة للحجر في الفحص ده."));
        assert!(!empty
            .hits
            .iter()
            .any(|hit| smart_layout_action(&hit.action)));
    }

    #[test]
    fn cleaner_keyboard_finds_offscreen_rows_and_never_activates_hidden_or_held_keys() {
        let mut st = AppState::demo_preview(r"G:\FaddaData".into(), true);
        let template = st.analyzed_items[0].clone();
        st.analyzed_items = (0..81)
            .map(|i| fadda_core::AnalyzedItem {
                path: PathBuf::from(format!(r"C:\cache-{i}")),
                tier: fadda_core::VerdictTier::Safe,
                ..template.clone()
            })
            .collect();
        st.completed_clean_scan = Some(17);
        let item = UiAction::ToggleSafeItem(39);
        let scene = build_scene(&st, 820.0, 460.0, None, None);
        assert!(!scene.hits.iter().any(|h| h.action == item));
        assert_eq!(
            scene
                .next_keyboard_target(Some(&UiAction::ToggleExpandItem(39)), false)
                .map(|h| &h.action),
            Some(&item)
        );
        assert_eq!(scene.keyboard_activation(&item, false), None);
        assert!(scene.keyboard_target(&UiAction::SafePageNext).is_some());
        assert!(scene.keyboard_target(&UiAction::SafePagePrevious).is_none());
        assert!(scene
            .keyboard_target(&UiAction::RequestConfirmClean)
            .is_none());

        let item_y = scene.keyboard_target(&item).unwrap().rect.y;
        st.set_current_scroll((item_y - 100.0).min(scene.max_scroll));
        let scene = build_scene(&st, 820.0, 460.0, None, None);
        assert_eq!(scene.keyboard_activation(&item, false), Some(item.clone()));
        assert_eq!(scene.keyboard_activation(&item, true), None);
        st.toggle_safe_item(39);
        st.begin_safe_preview();
        assert_eq!(st.pending_clean.as_ref().unwrap().paths.len(), 1);

        st.set_current_scroll(0.0);
        let preview = build_scene(&st, 820.0, 460.0, None, None);
        assert!(preview.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, wrap: true, .. }
                if text.contains("للحجر فقط") && text.contains("الحجم المنطقي")
        )));
        assert!(preview.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, wrap: true, .. } if text.contains("مش مساحة مضمونة")
        )));
        assert_eq!(
            preview.next_keyboard_target(None, false).map(|h| &h.action),
            Some(&UiAction::CancelConfirmClean)
        );
        assert_eq!(
            preview.next_keyboard_target(None, true).map(|h| &h.action),
            Some(&UiAction::CancelConfirmClean)
        );
        assert!(preview.keyboard_target(&item).is_none());
        assert_eq!(
            preview
                .next_keyboard_target(Some(&UiAction::ConfirmClean), false)
                .map(|h| &h.action),
            Some(&UiAction::CancelConfirmClean)
        );
        assert_eq!(
            preview.keyboard_activation(&UiAction::ConfirmClean, true),
            None
        );
    }

    #[test]
    fn cleaner_surfaces_summary_notices_and_undo_only_when_quarantine_exists() {
        let mut st = AppState::demo_preview(r"G:\FaddaData".into(), true);
        st.can_undo = false;
        let scene_no_undo = build_scene(&st, 1060.0, 720.0, None, None);
        assert!(
            !scene_no_undo
                .hits
                .iter()
                .any(|h| h.action == UiAction::RunUndo),
            "Undo button must not show when can_undo is false"
        );
        assert!(
            scene_no_undo.cmds.iter().any(|c| matches!(
                c,
                DrawCmd::Text { text, .. } if text.contains("MFT/USN")
            )),
            "Completeness notice from UiSummary must be rendered"
        );

        st.can_undo = true;
        let scene_with_undo = build_scene(&st, 1060.0, 720.0, None, None);
        assert!(
            scene_with_undo
                .hits
                .iter()
                .any(|h| h.action == UiAction::RunUndo),
            "Undo button must show when can_undo is true"
        );
    }

    #[test]
    fn compact_recovery_focus_distinguishes_selected_pill_in_both_themes() {
        let mut state = AppState::demo_preview(r"G:\Fixture".into(), false);
        state.tab = ActiveTab::Undelete;
        state.drives.truncate(2);
        state.drives[1].letter = "D".into();
        state.undelete_source_drive = "c".into();
        let selected = UiAction::SelectUndeleteSource("C".into());
        let next = UiAction::SelectUndeleteSource("D".into());
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            let scene = build_scene(&state, 640.0, 460.0, None, None);
            let first = scene.next_keyboard_target(None, false).unwrap();
            assert_eq!(first.action, selected);
            let second = scene
                .next_keyboard_target(Some(&first.action), false)
                .unwrap();
            assert_eq!(second.action, next);
            for (target, active) in [(first, true), (second, false)] {
                let pill = target.rect;
                assert_eq!((pill.w, pill.h), (44.0, 32.0));
                assert_eq!(scene.content_viewport.intersect(pill), Some(pill));
                assert_eq!(
                    scene.hit_test(pill.x + pill.w / 2.0, pill.y + pill.h / 2.0),
                    Some(&target.action)
                );
                let fill = scene
                    .cmds
                    .iter()
                    .find_map(|command| match command {
                        DrawCmd::FillRoundedRect { rect, color, .. } if *rect == pill => {
                            Some(*color)
                        }
                        _ => None,
                    })
                    .expect("source pill fill");
                let palette = Palette::for_theme(theme);
                let expected_fill = if active {
                    palette.accent
                } else {
                    palette.ghost_bg
                };
                assert_eq!(fill, expected_fill);
                let Some(DrawCmd::StrokeRoundedRect {
                    rect, color, width, ..
                }) = scene.keyboard_focus_overlay(&target.action, theme)
                else {
                    panic!("the focused source pill gets a visible indicator");
                };
                let ratio = text_contrast(color, fill);
                assert!(
                    ratio >= 3.0,
                    "{theme:?}, active={active}: focus ratio {ratio:.2}"
                );
                if active {
                    assert_eq!(rect, Rect::new(pill.x + 2.0, pill.y + 2.0, 40.0, 28.0));
                    assert_eq!((width, color), (3.0, Color::WHITE));
                } else {
                    assert_eq!((rect, width), (pill, 2.5));
                }
                assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
            }
        }
        // Moving focus to D does not select D or create a new operation.
        assert_eq!(state.undelete_source_drive, "c");
        assert!(state.undelete_activity.is_none());
        state.undelete_activity = Some(UndeleteActivity::Scan {
            source_drive: "C".into(),
        });
        let busy = build_scene(&state, 640.0, 460.0, None, None);
        assert!(busy
            .keyboard_focus_overlay(&selected, state.theme)
            .is_none());
    }

    #[test]
    fn recovery_filter_scope_discloses_displayed_selection_without_new_actions() {
        use crate::state::WorkerEvent;

        const LABEL: &str = "المحدد من المعروض فقط";
        const WARNING: &str = "تغيير التصنيف يلغي التحديد والمعاينة.";
        let rect_for = |scene: &Scene, expected: &str, expected_rtl: bool| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl,
                    wrap: false,
                    ..
                } if text == expected && *rtl == expected_rtl => Some(*rect),
                _ => None,
            })
        };
        let check = |state: &AppState, ratio: Option<&str>, category_bar: bool| {
            let scene = build_scene(state, 640.0, 2400.0, None, None);
            let filters: Vec<_> = scene
                .hits
                .iter()
                .filter_map(|hit| match &hit.action {
                    UiAction::SetUndeleteFilter(filter) => Some((*filter, hit.rect)),
                    _ => None,
                })
                .collect();
            if !category_bar {
                assert!(filters.is_empty());
                assert!(rect_for(&scene, LABEL, true).is_none());
                assert!(rect_for(&scene, WARNING, true).is_none());
                return;
            }
            assert_eq!(
                filters
                    .iter()
                    .map(|(filter, _)| *filter)
                    .collect::<Vec<_>>(),
                UndeleteCategoryFilter::ALL
            );
            let warning = rect_for(&scene, WARNING, true).unwrap();
            let mut evidence = vec![warning];
            if let Some(ratio) = ratio {
                let label = rect_for(&scene, LABEL, true).unwrap();
                let value = rect_for(&scene, ratio, false).unwrap();
                assert_eq!(label.y, value.y);
                assert!(value.right() < label.x);
                assert!(label.bottom() < warning.y);
                evidence.extend([label, value]);
            } else {
                assert!(rect_for(&scene, LABEL, true).is_none());
            }
            for (filter, button) in filters {
                assert_eq!(button.h, 30.0);
                assert!(warning.bottom() < button.y);
                assert!(scene
                    .keyboard_target(&UiAction::SetUndeleteFilter(filter))
                    .is_none());
            }
            for rect in evidence {
                assert!(scene
                    .hits
                    .iter()
                    .all(|hit| hit.rect.intersect(rect).is_none()));
                assert!(scene
                    .hit_test(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5)
                    .is_none());
            }
        };

        let mut state = AppState::demo_preview("synthetic".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_source_drive = "C".into();
        state.undelete_filter = UndeleteCategoryFilter::All;
        let report = state.undelete_report.as_mut().unwrap();
        report.drive_letter = "C".into();
        let seed = report.files[0].clone();
        let row = |i: usize| {
            let mut entry = seed.clone();
            entry.id = format!("selection-scope-{i:03}");
            entry.source_drive = "C".into();
            entry.category = if i.is_multiple_of(2) {
                "Images"
            } else {
                "Documents"
            }
            .into();
            entry.recoverability = Recoverability::Recoverable;
            entry
        };
        let mut foreign = row(UNDELETE_VISIBLE_CAP + 1);
        foreign.source_drive = "Z".into();
        let mut hidden = row(UNDELETE_VISIBLE_CAP + 2);
        hidden.recoverability = Recoverability::Unrecoverable;
        report.files = vec![foreign, hidden, row(0), row(0)];
        report.files.extend((1..=UNDELETE_VISIBLE_CAP).map(row));
        report.recoverable_count = 251;
        report.partial_count = 0;
        report.unrecoverable_count = 1;
        state.selected_undelete_ids.clear();
        state.toggle_visible_undelete_entries();
        // An out-of-projection checked identifier is not part of the ratio.
        state
            .selected_undelete_ids
            .insert("synthetic-hidden-check".into());
        let selected = state.selected_undelete_ids.clone();
        assert_eq!(
            state.undelete_entries_to_recover().len(),
            UNDELETE_VISIBLE_CAP
        );
        let id = "selection-scope-000";
        assert!(state.toggle_undelete_preview(id.into()));
        check(&state, Some("250/250"), true);
        assert_eq!(state.selected_undelete_ids, selected);
        assert_eq!(state.undelete_preview_id.as_deref(), Some(id));

        state.set_undelete_filter(UndeleteCategoryFilter::All);
        assert_eq!(state.selected_undelete_ids, selected);
        assert_eq!(state.undelete_preview_id.as_deref(), Some(id));
        check(&state, Some("250/250"), true);

        // A different category clears the checked IDs and preview, but can
        // reveal a different capped projection of the already-current report.
        state.set_undelete_filter(UndeleteCategoryFilter::Images);
        assert!(state.selected_undelete_ids.is_empty());
        assert!(state.undelete_preview_id.is_none());
        assert!(state.undelete_preview_return.is_none());
        assert_eq!(state.visible_undelete_entries().count(), 126);
        check(&state, Some("0/126"), true);
        state.toggle_undelete_entry(id.into());
        assert!(state.toggle_undelete_preview(id.into()));
        check(&state, Some("1/126"), true);

        state.set_navigation_view(ActiveTab::Settings, state.transfer_subtab);
        check(&state, None, false);
        assert!(state.undelete_preview_id.is_none());
        assert!(state.selected_undelete_ids.contains(id));
        state.set_navigation_view(ActiveTab::Undelete, state.transfer_subtab);
        check(&state, Some("1/126"), true);

        // Inert activities and typed receipt only; no worker, scan or save.
        state.note_undelete_enqueue(
            UndeleteActivity::Save {
                destination: PathBuf::from(r"G:\Synthetic"),
                selected_source_letter: None,
            },
            true,
        );
        check(&state, None, true);
        state.apply_event(WorkerEvent::UndeleteRecovered {
            ok_cnt: 0,
            uncertain_cnt: 0,
            fail_cnt: 1,
            first_error: Some("synthetic save failure".into()),
            single_saved_name: None,
        });
        assert!(state.visible_recovery_save_details().is_some());
        assert!(state.selected_undelete_ids.contains(id));
        check(&state, Some("1/126"), true);

        state.note_undelete_enqueue(
            UndeleteActivity::Scan {
                source_drive: "C".into(),
            },
            false,
        );
        assert!(state.visible_recovery_save_details().is_none());
        check(&state, None, true);
        state.note_undelete_enqueue(
            UndeleteActivity::Scan {
                source_drive: "C".into(),
            },
            true,
        );
        check(&state, None, true);
        state.undelete_activity = None;
        state.undelete_report.as_mut().unwrap().drive_letter = "Z".into();
        check(&state, None, false);
        state.undelete_report.as_mut().unwrap().drive_letter = "C".into();
        state.set_undelete_source_drive("Z".into());
        assert!(state.undelete_report.is_none());
        assert!(state.selected_undelete_ids.is_empty());
        check(&state, None, false);
    }

    #[test]
    fn recovery_keyboard_uses_one_folder_picker_and_never_exposes_save_or_elevation() {
        let mut st = AppState::demo_preview(r"G:\FaddaData".into(), false);
        st.tab = ActiveTab::Undelete;
        st.undelete_source_drive = "C".into();
        st.undelete_dest_dir = r"G:\Recovered".into();
        let first = st.undelete_report.as_ref().unwrap().files[0].id.clone();
        st.selected_undelete_ids.clear();
        st.toggle_undelete_entry(first);
        let first_scene = build_scene(&st, 1060.0, 920.0, None, None);
        let source = UiAction::SelectUndeleteSource(st.drives[0].letter.clone());
        let quick = UiAction::RunUndeleteQuick;
        let deep = UiAction::RunUndeleteDeep;
        let picker = UiAction::PickUndeleteFolder;
        assert_eq!(
            first_scene
                .next_keyboard_target(None, false)
                .unwrap()
                .action,
            source
        );
        assert_eq!(
            first_scene.next_keyboard_target(None, true).unwrap().action,
            picker
        );
        assert_eq!(
            first_scene
                .next_keyboard_target(Some(&deep), false)
                .unwrap()
                .action,
            picker
        );
        assert_eq!(
            first_scene
                .next_keyboard_target(Some(&picker), true)
                .unwrap()
                .action,
            deep
        );
        assert_eq!(
            first_scene
                .next_keyboard_target(Some(&picker), false)
                .unwrap()
                .action,
            source
        );
        let pointer_rects: Vec<_> = first_scene
            .hits
            .iter()
            .filter(|hit| hit.action == picker)
            .map(|hit| hit.rect)
            .collect();
        assert_eq!(pointer_rects.len(), 2);
        assert_eq!(
            first_scene.keyboard_target(&picker).unwrap().rect,
            pointer_rects[0]
        );
        for rect in &pointer_rects {
            assert_eq!(
                first_scene.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
                Some(&picker)
            );
        }
        for action in [source.clone(), quick.clone(), deep.clone(), picker.clone()] {
            assert_eq!(
                first_scene.keyboard_activation(&action, false),
                Some(action.clone())
            );
            assert_eq!(first_scene.keyboard_activation(&action, true), None);
        }
        for action in [UiAction::RunUndeleteRecover, UiAction::ElevateAdmin] {
            assert!(
                first_scene.hits.iter().any(|hit| hit.action == action),
                "missing pointer target: {action:?}"
            );
            assert!(first_scene.keyboard_target(&action).is_none());
            assert_eq!(first_scene.keyboard_activation(&action, false), None);
        }

        // More fabricated results guarantee a scroll position below the scan controls.
        let report = st.undelete_report.as_mut().unwrap();
        let template = report.files[0].clone();
        for n in 0..15 {
            let mut entry = template.clone();
            entry.id = format!("keyboard-fixture-{n}");
            report.files.push(entry);
        }
        let small = build_scene(&st, 640.0, 460.0, None, None);
        assert_eq!(small.keyboard_activation(&picker, false), None);
        st.set_current_scroll(small.reveal_keyboard_target(&picker).unwrap());
        let picker_visible = build_scene(&st, 640.0, 460.0, None, None);
        assert_eq!(
            picker_visible.keyboard_activation(&picker, false),
            Some(picker.clone())
        );
        st.set_current_scroll(small.max_scroll);
        let below = build_scene(&st, 640.0, 460.0, None, None);
        assert_eq!(below.keyboard_activation(&quick, false), None);
        st.set_current_scroll(below.reveal_keyboard_target(&quick).unwrap());
        let revealed = build_scene(&st, 640.0, 460.0, None, None);
        assert_eq!(
            revealed.keyboard_activation(&quick, false),
            Some(quick.clone())
        );

        st.undelete_activity = Some(UndeleteActivity::Scan {
            source_drive: "C".into(),
        });
        let busy = build_scene(&st, 1060.0, 920.0, None, None);
        assert_eq!(busy.keyboard_activation(&quick, false), None);
        assert!(busy.keyboard_target(&source).is_none());
        assert!(busy.keyboard_target(&picker).is_none());
        st.undelete_activity = None;
        let saved_report = st.undelete_report.take();
        assert!(build_scene(&st, 640.0, 460.0, None, None)
            .keyboard_target(&picker)
            .is_none());
        st.undelete_report = saved_report;
        st.undelete_subtab = UndeleteSubTab::Protection;
        st.set_current_scroll(0.0);
        let elsewhere = build_scene(&st, 1060.0, 920.0, None, None);
        let back = UiAction::SetUndeleteSubTab(UndeleteSubTab::Recovery);
        assert_eq!(elsewhere.keyboard_activation(&back, false), Some(back));
        assert_eq!(elsewhere.keyboard_activation(&deep, false), None);
        assert!(elsewhere.keyboard_target(&picker).is_none());
        assert!(elsewhere
            .keyboard_target(&UiAction::RunVaultSnapshot)
            .is_none());
        assert!(elsewhere
            .keyboard_target(&UiAction::RunByteBackup)
            .is_none());
    }

    #[test]
    fn compact_transfer_marks_open_archive_without_marking_focused_receive_active() {
        let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
        state.tab = ActiveTab::Transfer;
        state.transfer_subtab = TransferSubTab::BackupRestore;
        let archive = UiAction::SetTransferSubTab(TransferSubTab::BackupRestore);
        let receive = UiAction::SetTransferSubTab(TransferSubTab::LanTransfer);
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            let scene = build_scene(&state, 640.0, 460.0, Some(&receive), None);
            let opened = scene
                .hits
                .iter()
                .find(|hit| hit.action == archive)
                .unwrap()
                .rect;
            let focused = scene.keyboard_target(&receive).unwrap().rect;
            let expected_mark = Rect::new(
                opened.x + (opened.w - 18.0) * 0.5,
                opened.bottom() + 2.0,
                18.0,
                2.0,
            );
            let ink = Palette::for_theme(theme).accent_ink;
            let marks: Vec<_> = scene
                .cmds
                .iter()
                .filter_map(|cmd| match cmd {
                    DrawCmd::FillRoundedRect {
                        rect,
                        radius: 1.0,
                        color,
                    } if rect.y == expected_mark.y
                        && (rect.w, rect.h) == (18.0, 2.0)
                        && *color == ink =>
                    {
                        Some(*rect)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(
                marks,
                [expected_mark],
                "only the open Archive tab has a marker"
            );
            assert_eq!(
                scene.content_viewport.intersect(expected_mark),
                Some(expected_mark)
            );
            assert_eq!(
                (opened.bottom(), expected_mark.y, expected_mark.bottom()),
                (130.0, 132.0, 134.0)
            );
            assert!(matches!(
                scene.keyboard_focus_overlay(&receive, theme),
                Some(DrawCmd::StrokeRoundedRect { rect, .. })
                    if rect == focused && rect.intersect(expected_mark).is_none()
            ));
            assert!(!scene
                .hits
                .iter()
                .any(|hit| hit.rect.intersect(expected_mark).is_some()));
        }
        assert_eq!(state.transfer_subtab, TransferSubTab::BackupRestore);
    }

    #[test]
    fn transfer_first_page_focus_refreshes_but_cannot_write_or_listen() {
        let mut st = AppState::new(r"G:\FaddaData".into(), false, false, false);
        st.tab = ActiveTab::Transfer;
        st.transfer_loaded = true;
        st.apply_drives(
            vec![
                crate::state::archive_test_drive("C"),
                crate::state::archive_test_drive("G"),
            ],
            false,
        );
        st.confirm_archive_destination("G");
        let path = PathBuf::from(r"G:\FaddaData\backups\test.faddabak");
        st.backups.push(fadda_mover::BackupArchiveSummary {
            archive_path: path.clone(),
            label: "اختبار".into(),
            created_unix: 1,
            entry_count: 1,
            archive_bytes: 128,
        });
        let refresh = UiAction::RefreshTransferHub;
        let archive = UiAction::SetTransferSubTab(TransferSubTab::BackupRestore);
        let scene = build_scene(&st, 820.0, 600.0, None, None);
        assert_eq!(
            scene.next_keyboard_target(None, false).unwrap().action,
            refresh
        );
        assert_eq!(scene.keyboard_activation(&refresh, true), None);
        assert_eq!(
            scene.keyboard_activation(&refresh, false),
            Some(refresh.clone())
        );
        for action in [
            UiAction::CreatePersonalBackup("G".into()),
            UiAction::RestoreBackup(path, "G".into()),
        ] {
            assert!(scene.hits.iter().any(|hit| hit.action == action));
            assert!(scene.keyboard_target(&action).is_none());
            assert_eq!(scene.keyboard_activation(&action, false), None);
        }

        st.transfer_busy = true;
        let busy = build_scene(&st, 820.0, 600.0, None, None);
        assert_eq!(busy.keyboard_activation(&refresh, false), None);
        st.transfer_busy = false;
        st.transfer_subtab = TransferSubTab::LanTransfer;
        let lan = build_scene(&st, 820.0, 600.0, None, None);
        assert_eq!(
            lan.next_keyboard_target(None, false).unwrap().action,
            archive
        );
        assert_eq!(lan.keyboard_activation(&archive, false), Some(archive));
        assert!(!lan
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::StartLanReceive));
        assert!(lan
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == LAN_RECEIVE_PAUSED_AR)));
        assert!(!lan.cmds.iter().any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if
            text.contains("PIN") || text.contains("FaddaReceived") || text.contains("عنوان هذا الجهاز")
        )));
        assert!(lan.keyboard_target(&UiAction::StartLanReceive).is_none());
        assert!(!first_screen_read_only_key(
            &st,
            &UiAction::ExportProductKeys
        ));
        assert!(!first_screen_read_only_key(
            &st,
            &UiAction::RescueOfflineProfile(0)
        ));
    }

    #[test]
    fn recovery_unselected_guide_distinguishes_preview_from_saved_copy() {
        const GUIDE: &str = "٤. المعاينة مش حفظ. حدّد المتاح.";
        const SELECTED: &str = "٤. الحفظ بيقرأ من المصدر بس.\nلو وقف، ممكن تفضل نسخ ناقصة.";
        let label_rect = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: true,
                    ..
                } if text == expected => Some(*rect),
                _ => None,
            })
        };
        let has_save = |scene: &Scene| {
            scene
                .hits
                .iter()
                .any(|hit| hit.action == UiAction::RunUndeleteRecover)
        };
        for (width, height) in [(640.0, 460.0), (1060.0, 920.0)] {
            let build = |state: &AppState| build_scene(state, width, height, None, None);
            let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
            state.tab = ActiveTab::Undelete;
            state.undelete_source_drive = "C".into();
            state.undelete_dest_dir = r"G:\Recovered".into();
            state.undelete_status = None;
            state.selected_undelete_ids.clear();
            state.undelete_preview_id = None;
            let report = state.undelete_report.as_ref().unwrap().clone();
            let id = report.files[0].id.clone();
            for preview in [false, true] {
                state.set_current_scroll(0.0);
                state.undelete_preview_id = preview.then(|| id.clone());
                let review = build(&state);
                assert!(!has_save(&review));
                assert!(label_rect(&review, SELECTED).is_none());
                assert_eq!(label_rect(&review, "معاينة دليل الفحص").is_some(), preview);
                let guide = label_rect(&review, GUIDE).expect("unselected result guide");
                assert_eq!(guide.h, 34.0);
                state.set_current_scroll(
                    (guide.bottom() + 8.0 - review.height).clamp(0.0, review.max_scroll),
                );
                let shown = build(&state);
                let guide = label_rect(&shown, GUIDE).unwrap();
                assert_eq!(shown.content_viewport.intersect(guide), Some(guide));
                assert!(!has_save(&shown));
            }

            state.set_current_scroll(0.0);
            state.undelete_preview_id = None;
            state.selected_undelete_ids.insert(id);
            let selected = build(&state);
            assert!(label_rect(&selected, GUIDE).is_none());
            let notice = label_rect(&selected, SELECTED).expect("existing selected warning");
            state.set_current_scroll(
                (notice.bottom() + 8.0 - selected.height).clamp(0.0, selected.max_scroll),
            );
            assert!(has_save(&build(&state)));
            state.set_current_scroll(0.0);
            state.undelete_activity = Some(UndeleteActivity::Save {
                destination: r"G:\Recovered".into(),
                selected_source_letter: None,
            });
            let pending = build(&state);
            assert!(label_rect(&pending, "طلب حفظ الملفات المختارة قيد المعالجة").is_some());
            assert!(!has_save(&pending));

            state.undelete_activity = None;
            state.selected_undelete_ids.clear();
            state.undelete_report = Some(fadda_undelete::UndeleteScanReport {
                files: Vec::new(),
                recoverable_count: 0,
                partial_count: 0,
                unrecoverable_count: 1,
                ..report
            });
            let metadata = build(&state);
            assert!(label_rect(&metadata, GUIDE).is_some());
            assert!(label_rect(&metadata, "حسب التقرير: 1 نتيجة غير متاحة للحفظ").is_some());
            assert!(!has_save(&metadata));

            state.undelete_report = None;
            state.undelete_activity = Some(UndeleteActivity::Scan {
                source_drive: "C".into(),
            });
            let scanning = build(&state);
            assert!(label_rect(&scanning, GUIDE).is_none());
            assert!(label_rect(&scanning, "طلب فحص القرص للقراءة فقط قيد المعالجة").is_some());
            assert!(!has_save(&scanning));

            state.undelete_activity = None;
            state.undelete_status = Some(StatusBanner {
                tone: StatusTone::Error,
                text: "الفحص وقف قبل ما يخلّص.".into(),
            });
            let failed = build(&state);
            assert!(label_rect(&failed, GUIDE).is_none());
            assert!(label_rect(&failed, "نتائج الفحص مش متاحة للعرض.").is_some());
            assert!(!has_save(&failed));
        }
    }

    #[test]
    fn recovery_idle_help_suggests_recycle_bin_or_prior_copy_without_action() {
        const HELP: &str = "هل الملف لسه في سلة المحذوفات أو نسخة سابقة؟ راجعهم الأول.";
        const PROMPT: &str = "اختار قرص واضغط «فحص سريع» لعرض النتائج.";
        const WARNING: &str = "بلاش تكتب على قرص المصدر. احفظ نسخة على قرص تاني.";
        let label_rect = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: true,
                    ..
                } if text == expected => Some(*rect),
                _ => None,
            })
        };
        for (width, height) in [(640.0, 460.0), (1060.0, 920.0)] {
            let build = |state: &AppState| build_scene(state, width, height, None, None);
            let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
            state.tab = ActiveTab::Undelete;
            state.selected_undelete_ids.clear();
            let fixture = state.undelete_report.take().expect("synthetic report");
            state.undelete_status = None;
            state.undelete_activity = None;
            let top = build(&state);
            assert!(label_rect(&top, WARNING).is_some());
            let help = label_rect(&top, HELP).expect("local first-review guidance");
            let prompt = label_rect(&top, PROMPT).expect("unchanged scan prompt");
            assert_eq!(help.h, 35.0);
            assert_eq!(help.x, prompt.x);
            assert_eq!(help.w, prompt.w);
            assert!(help.bottom() < prompt.y);

            state.set_current_scroll(
                (prompt.bottom() + 8.0 - top.height).clamp(0.0, top.max_scroll),
            );
            let shown = build(&state);
            let help = label_rect(&shown, HELP).unwrap();
            assert_eq!(shown.content_viewport.intersect(help), Some(help));
            assert!(!shown
                .hits
                .iter()
                .any(|hit| hit.rect.intersect(help).is_some()));
            assert!(!shown
                .hits
                .iter()
                .any(|hit| hit.action == UiAction::RunUndeleteRecover));

            state.set_current_scroll(0.0);
            state.undelete_activity = Some(UndeleteActivity::Scan {
                source_drive: state.undelete_source_drive.clone(),
            });
            let scanning = build(&state);
            assert!(label_rect(&scanning, HELP).is_none());
            assert!(label_rect(&scanning, "طلب فحص القرص للقراءة فقط قيد المعالجة").is_some());
            state.undelete_activity = Some(UndeleteActivity::Save {
                destination: r"G:\Recovered".into(),
                selected_source_letter: None,
            });
            let saving = build(&state);
            assert!(label_rect(&saving, HELP).is_none());
            assert!(label_rect(&saving, "طلب حفظ الملفات المختارة قيد المعالجة").is_some());

            state.undelete_activity = None;
            state.undelete_report = Some(fadda_undelete::UndeleteScanReport {
                files: Vec::new(),
                recoverable_count: 0,
                partial_count: 0,
                unrecoverable_count: 0,
                ..fixture
            });
            let empty = build(&state);
            assert!(label_rect(&empty, HELP).is_none());
            assert!(label_rect(&empty, "الفحص ده ما لقاش نتائج للعرض.").is_some());
            state.undelete_report.as_mut().unwrap().unrecoverable_count = 1;
            let rejected = build(&state);
            assert!(label_rect(&rejected, HELP).is_none());
            assert!(
                label_rect(&rejected, "الفحص لقى نتائج، بس مفيش عناصر متاحة للمراجعة.").is_some()
            );

            state.undelete_report = None;
            state.undelete_status = Some(StatusBanner {
                tone: StatusTone::Error,
                text: "الفحص وقف قبل ما يخلّص.".into(),
            });
            let failed = build(&state);
            assert!(label_rect(&failed, HELP).is_none());
            assert!(label_rect(&failed, "نتائج الفحص مش متاحة للعرض.").is_some());
        }
    }

    #[test]
    fn recovery_header_warns_before_review_and_while_pending() {
        const WARNING: &str = "بلاش تكتب على قرص المصدر. احفظ نسخة على قرص تاني.";
        const OLD_WARNING: &str = "افحص القرص، اختار من النتائج، واحفظ نسخة على قرص تاني.";
        let warn_rect = |scene: &Scene| {
            assert!(!scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == OLD_WARNING)));
            scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: true,
                        wrap: false,
                        ..
                    } if text == WARNING => Some(*rect),
                    _ => None,
                })
                .expect("source-preserving warning in the page header")
        };
        let mut entry = AppState::new(r"G:\FaddaData".into(), false, false, true);
        assert!(entry.open_home_goal(HomeGoal::RecoverDeleted));
        assert!(entry.undelete_activity.is_none());
        assert!(entry.scoped_undelete_report().is_none());
        let first = build_scene(&entry, 640.0, 460.0, None, None);
        let warning = warn_rect(&first);
        assert_eq!(warning.h, 20.0);
        assert_eq!(first.content_viewport.intersect(warning), Some(warning));

        let mut reviewed = AppState::demo_preview(r"G:\FaddaData".into(), true);
        reviewed.tab = ActiveTab::Undelete;
        reviewed.undelete_source_drive = "C".into();
        assert!(reviewed.scoped_undelete_report().is_some());
        let current = build_scene(&reviewed, 640.0, 460.0, None, None);
        assert_eq!(warn_rect(&current), warning);
        reviewed.undelete_activity = Some(UndeleteActivity::Scan {
            source_drive: "C".into(),
        });
        let pending = build_scene(&reviewed, 640.0, 460.0, None, None);
        assert_eq!(warn_rect(&pending), warning);
    }

    #[test]
    fn recovery_admin_warning_does_not_assume_ntfs() {
        const WARNING: &str = "فحص الملفات المحذوفة يحتاج صلاحية المسؤول.";
        for elevated in [false, true] {
            let mut st = AppState::new(r"G:\FaddaData".into(), false, false, elevated);
            st.drives = [
                ("C", "NTFS"),
                ("D", "FAT32"),
                ("E", "exFAT"),
                ("F", "Unknown"),
            ]
            .into_iter()
            .map(|(letter, filesystem)| fadda_core::drives::NativeDriveInfo {
                letter: letter.into(),
                label: "Fixture".into(),
                filesystem: filesystem.into(),
                drive_type: "Fixed".into(),
                total_bytes: 0,
                used_bytes: 0,
                free_bytes: 0,
                is_system_drive: letter == "C",
            })
            .collect();
            assert!(st.open_home_goal(HomeGoal::RecoverDeleted));
            for letter in ["C", "D", "E", "F"] {
                st.undelete_source_drive = letter.into();
                assert!(st.undelete_activity.is_none());
                let scene = build_scene(&st, 1060.0, 920.0, None, None);
                let has_text = |label: &str| {
                    scene
                        .cmds
                        .iter()
                        .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == label))
                };
                assert_eq!(has_text(WARNING), !elevated);
                assert!(!scene.cmds.iter().any(|cmd| matches!(
                    cmd,
                    DrawCmd::Text { text, .. } if text.contains("لقراءة سجل NTFS مباشرة")
                )));
                assert!(has_text("١. افحص القرص للقراءة فقط"));
                assert_eq!(
                    scene
                        .hits
                        .iter()
                        .any(|hit| hit.action == UiAction::ElevateAdmin),
                    !elevated
                );
                assert!(!scene
                    .hits
                    .iter()
                    .any(|hit| hit.action == UiAction::RunUndeleteRecover));
            }
        }
    }

    #[test]
    fn compact_recovery_discloses_after_format_limit_before_scan() {
        const HELP: &str = "فحص أعمق: استرجاع ملفات بعد الفورمات مش مدعوم.";
        let build = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let help_rect = |scene: &Scene| {
            scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        rtl: true,
                        wrap: true,
                        ..
                    } if text == HELP => Some(*rect),
                    _ => None,
                })
                .expect("explicit Deep limitation in the Recovery controls")
        };
        for elevated in [false, true] {
            let mut st = AppState::new(r"G:\FaddaData".into(), false, false, elevated);
            st.drives = ('C'..='I')
                .map(|letter| fadda_core::drives::NativeDriveInfo {
                    letter: letter.to_string(),
                    label: "Fixture".into(),
                    filesystem: "NTFS".into(),
                    drive_type: "Fixed".into(),
                    total_bytes: 0,
                    used_bytes: 0,
                    free_bytes: 0,
                    is_system_drive: letter == 'C',
                })
                .collect();
            assert!(st.open_home_goal(HomeGoal::RecoverDeleted));
            assert!(st.undelete_activity.is_none());
            let scene = build(&st);
            let help = help_rect(&scene);
            assert_eq!(help.w, 320.0);
            assert_eq!(scene.content_viewport.intersect(help), Some(help));
            for action in [
                UiAction::SelectUndeleteSource("C".into()),
                UiAction::SelectUndeleteSource("I".into()),
                UiAction::RunUndeleteQuick,
                UiAction::RunUndeleteDeep,
            ] {
                let hit = scene.hits.iter().find(|hit| hit.action == action).unwrap();
                assert!(help.bottom() < hit.rect.y);
                assert_eq!(scene.content_viewport.intersect(hit.rect), Some(hit.rect));
                assert_eq!(
                    scene.hit_test(hit.rect.x + hit.rect.w / 2.0, hit.rect.y + hit.rect.h / 2.0),
                    Some(&action)
                );
            }
            assert!(!scene
                .hits
                .iter()
                .any(|h| h.action == UiAction::RunUndeleteRecover));
            st.undelete_activity = Some(UndeleteActivity::Scan {
                source_drive: "C".into(),
            });
            let busy = build(&st);
            assert_eq!(help_rect(&busy), help);
            for action in [UiAction::RunUndeleteQuick, UiAction::RunUndeleteDeep] {
                assert!(!busy.hits.iter().any(|h| h.action == action));
            }
        }
    }

    #[test]
    fn compact_recovery_preview_labels_scan_evidence_without_expanding_the_sample() {
        use fadda_undelete::PayloadLocation;

        const TITLE: &str = "معاينة دليل الفحص";
        const NAME: &str = "تقرير-١٢.pdf";
        const SAMPLE: &str = "عيّنة حتى 160 بايت؛ من غير مقارنة بالأصل.";
        const EMPTY: &str = "مفيش عيّنة بايتات للعرض.";
        const DEEP: &str = "حجم الملف الأصلي مش معروف، والمقطع ما اتقارنش بالأصل.";
        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::Home;
        assert!(state.open_home_goal(HomeGoal::RecoverDeleted));
        state.selected_undelete_ids.clear();
        let build = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let run = |scene: &Scene, expected: &str, direction: bool, wrapping: bool| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl,
                    wrap,
                    ..
                } if text.contains(expected) && *rtl == direction && *wrap == wrapping => {
                    Some(*rect)
                }
                _ => None,
            })
        };
        let mut bytes = vec![b'A'; 160];
        bytes.extend_from_slice(b"DONT_SHOW");
        assert_eq!(RECOVERY_PREVIEW_SAMPLE_BYTES, 160);
        let cases = [
            (PayloadLocation::Resident(bytes), "0090:", false),
            (PayloadLocation::Resident(vec![b'B'; 24]), "0000:", false),
            (PayloadLocation::Resident(vec![]), EMPTY, true),
            (
                PayloadLocation::DataRuns(vec![(17, 2)]),
                "موقع بيانات المحتوى الأساسي",
                false,
            ),
            (
                PayloadLocation::CarvedSpan {
                    cluster_offset: 21,
                    byte_length: 4096,
                },
                DEEP,
                false,
            ),
            (
                PayloadLocation::Missing,
                "لا تتوفر بيانات قابلة للمعاينة",
                false,
            ),
        ];
        for (payload, expected, body_rtl) in cases {
            let expected_sample = match &payload {
                PayloadLocation::Resident(bytes) if !bytes.is_empty() => {
                    Some(fadda_undelete::format_hex_preview(bytes, 160))
                }
                _ => None,
            };
            let report = state.undelete_report.as_mut().unwrap();
            report.files.truncate(1);
            let entry = &mut report.files[0];
            entry.name = NAME.into();
            entry.mft_record = None; // A memory sample need not originate in MFT.
            entry.scan_source = if matches!(payload, PayloadLocation::CarvedSpan { .. }) {
                ScanSource::DeepCarve
            } else {
                ScanSource::QuickMft
            };
            entry.payload = payload;
            let preview_id = entry.id.clone();
            state.undelete_preview_id = Some(preview_id.clone());
            state.set_current_scroll(0.0);

            let initial = build(&state);
            let heading = run(&initial, TITLE, true, false).expect("scan-evidence title");
            state.set_current_scroll(heading.y - initial.content_viewport.y - 12.0);
            let shown = build(&state);
            let title = run(&shown, TITLE, true, false).unwrap();
            let recorded_name = run(&shown, NAME, false, false).unwrap();
            let body = run(&shown, expected, body_rtl, true).unwrap();
            assert!(title.bottom() <= recorded_name.y && recorded_name.bottom() <= body.y);
            for rect in [title, recorded_name, body] {
                assert_eq!(shown.content_viewport.intersect(rect), Some(rect));
            }

            if let Some(expected_sample) = expected_sample {
                let sample = run(&shown, SAMPLE, true, true).expect("sample ceiling caption");
                assert!(recorded_name.bottom() <= sample.y && sample.bottom() <= body.y);
                assert!(shown.cmds.iter().any(|cmd| matches!(cmd,
                    DrawCmd::Text { text, rect, rtl: false, wrap: true, .. }
                        if text == &expected_sample && *rect == body
                )));
                assert!(run(&shown, "0000:", false, true).is_some());
                assert!(run(&shown, "00A0:", false, true).is_none());
                assert!(run(&shown, "DONT_SHOW", false, true).is_none());
                assert_eq!(
                    run(&shown, "0090:", false, true).is_some(),
                    expected == "0090:"
                );
                assert!(body.h <= 92.0);
            } else {
                assert!(run(&shown, SAMPLE, true, true).is_none());
                assert!(run(&shown, "0000:", false, true).is_none());
            }
            assert!(run(&shown, "معاينة الملف:", true, false).is_none());
            assert!(run(&shown, "داخل MFT", false, true).is_none());
            let close = shown
                .hits
                .iter()
                .find(|hit| hit.action == UiAction::ToggleUndeletePreview(preview_id.clone()))
                .expect("same preview-close action")
                .rect;
            assert_eq!(
                shown.hit_test(close.x + close.w / 2.0, close.y + close.h / 2.0),
                Some(&UiAction::ToggleUndeletePreview(preview_id))
            );
            assert!(state.undelete_entries_to_recover().is_empty());
        }
    }

    #[test]
    fn recovery_candidate_badge_does_not_call_unknown_allocation_partial() {
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
        state.tab = ActiveTab::Undelete;
        let row = state
            .undelete_report
            .as_mut()
            .unwrap()
            .files
            .iter_mut()
            .find(|row| row.recoverability == Recoverability::PartiallyOverwritten)
            .expect("synthetic uncertain result");
        row.overwritten_clusters = 0;
        row.note_ar = "خريطة التخصيص غير متاحة في العينة التجريبية".into();

        let badge = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: true,
                    wrap: false,
                    ..
                } if text == expected => Some(*rect),
                _ => None,
            })
        };
        for width in [640.0, 820.0] {
            let scene = build_scene(&state, width, 720.0, None, None);
            let uncertain = badge(&scene, "غير مؤكد").expect("uncertain scan badge");
            let possible = badge(&scene, "استرجاع محتمل").expect("candidate badge");
            assert_eq!((uncertain.w, uncertain.h), (possible.w, possible.h));
            assert!(uncertain.right() <= scene.content_viewport.right());
            assert!(badge(&scene, "جزئي").is_none());
            assert!(badge(&scene, "سليم").is_none());
        }
    }

    #[test]
    fn recovery_carved_selection_has_its_own_before_save_caveat_without_preview() {
        use fadda_undelete::PayloadLocation;

        const CAVEAT: &str = "الحجم تقديري. النسخة ممكن تكون ناقصة حتى لو الحفظ كمل.";
        const DEST: &str = r"G:\Recovered";
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_source_drive = "C".into();
        state.undelete_dest_dir = DEST.into();
        state.undelete_preview_id = None;
        let fixture = state.undelete_report.take().expect("inert fixture");
        let seed = fixture.files[0].clone();
        let text_run = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl,
                    wrap,
                    ..
                } if text == expected => Some((*rect, *rtl, *wrap)),
                _ => None,
            })
        };

        for (source, name, payload, estimated) in [
            (
                ScanSource::DeepCarve,
                "carved_cluster_00000021.jpg",
                PayloadLocation::CarvedSpan {
                    cluster_offset: 21,
                    byte_length: 4096,
                },
                true,
            ),
            (
                ScanSource::QuickMft,
                "synthetic-document.txt",
                PayloadLocation::Resident(vec![0]),
                false,
            ),
        ] {
            let entry = fadda_undelete::DeletedFileEntry {
                id: name.into(),
                name: name.into(),
                mft_record: (!estimated).then_some(42),
                original_path: (!estimated).then(|| r"C:\synthetic-document.txt".into()),
                extension: if estimated { "jpg" } else { "txt" }.into(),
                category: if estimated { "image" } else { "document" }.into(),
                size_bytes: if estimated { 4096 } else { 1 },
                scan_source: source,
                recoverability: Recoverability::Recoverable,
                payload,
                ..seed.clone()
            };
            state.undelete_report = Some(fadda_undelete::UndeleteScanReport {
                scan_source: source,
                files: vec![entry],
                recoverable_count: 1,
                partial_count: 0,
                unrecoverable_count: 0,
                ..fixture.clone()
            });
            state.selected_undelete_ids.clear();
            state.selected_undelete_ids.insert(name.into());

            for (width, height, caveat_width) in [(640.0, 460.0, 304.0), (820.0, 560.0, 484.0)] {
                state.set_current_scroll(0.0);
                let top = build_scene(&state, width, height, None, None);
                let save_caption = text_run(&top, "حفظ (1)").expect("existing Save caption").0;
                state.set_current_scroll(
                    (save_caption.bottom() + 8.0 - height).clamp(0.0, top.max_scroll),
                );
                let shown = build_scene(&state, width, height, None, None);
                let save = shown
                    .hits
                    .iter()
                    .find(|hit| hit.action == UiAction::RunUndeleteRecover)
                    .expect("same Save remains available")
                    .rect;
                assert_eq!((save.w, save.h), (146.0, 34.0));
                assert_eq!(shown.content_viewport.intersect(save), Some(save));
                assert!(text_run(
                    &shown,
                    "٤. الحفظ بيقرأ من المصدر بس.
لو وقف، ممكن تفضل نسخ ناقصة."
                )
                .is_some());
                match (estimated, text_run(&shown, CAVEAT)) {
                    (true, Some((warning, true, true))) => {
                        let (destination, false, _) = text_run(&shown, DEST).unwrap() else {
                            panic!("destination must stay LTR");
                        };
                        assert_eq!(shown.content_viewport.intersect(warning), Some(warning));
                        assert_eq!(warning.w, caveat_width);
                        assert!(destination.bottom() <= warning.y && warning.bottom() <= save.y);
                        assert!(warning.intersect(save).is_none());
                    }
                    (false, None) => (),
                    _ => panic!("wrong before-Save caveat for {source:?} at {width}×{height}"),
                }
            }

            let selected = state.undelete_entries_to_recover();
            assert_eq!(selected.len(), 1);
            assert_eq!(selected[0].id, name);
            assert!(state.undelete_preview_id.is_none());
            assert!(state.undelete_activity.is_none());
            if estimated {
                state.set_current_scroll(0.0);
                // A stale ID hidden by the category must not drive the caveat.
                state.undelete_filter = UndeleteCategoryFilter::Documents;
                let hidden = build_scene(&state, 640.0, 460.0, None, None);
                assert!(text_run(&hidden, CAVEAT).is_none());
                state.undelete_filter = UndeleteCategoryFilter::All;

                state.selected_undelete_ids.clear();
                let unselected = build_scene(&state, 640.0, 460.0, None, None);
                assert!(text_run(&unselected, CAVEAT).is_none());
                state.selected_undelete_ids.insert(name.into());

                state.undelete_activity = Some(UndeleteActivity::Save {
                    destination: PathBuf::from(DEST),
                    selected_source_letter: None,
                });
                let pending = build_scene(&state, 640.0, 460.0, None, None);
                assert!(text_run(&pending, CAVEAT).is_none());
                assert!(text_run(&pending, "طلب حفظ الملفات المختارة قيد المعالجة").is_some());
                assert!(!pending
                    .hits
                    .iter()
                    .any(|hit| hit.action == UiAction::RunUndeleteRecover));
                state.undelete_activity = None;
            }
        }
    }

    #[test]
    fn compact_recovery_destination_shortcut_has_its_own_ltr_drive_and_no_save_hit() {
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_source_drive = "C".into();
        state.undelete_dest_dir = r"G:\Recovered".into();
        let prototype = state.drives[0].clone();
        state.drives = ["C", "G"]
            .into_iter()
            .map(|letter| {
                let mut drive = prototype.clone();
                drive.letter = letter.into();
                drive
            })
            .collect();

        let choose = UiAction::QuickSetUndeleteDestDrive("G".into());
        for can_save in [true, false] {
            if !can_save {
                let report = state.undelete_report.as_mut().unwrap();
                report.files.clear();
                report.recoverable_count = 0;
                report.partial_count = 0;
                report.unrecoverable_count = 1;
            }
            state.set_current_scroll(0.0);
            let top = build_scene(&state, 640.0, 460.0, None, None);
            let folder = top
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } if text == "اختيار مجلد…" => {
                        Some(*rect)
                    }
                    _ => None,
                })
                .expect("destination folder picker caption");
            state.set_current_scroll(
                (folder.bottom() + 54.0 - top.height).clamp(0.0, top.max_scroll),
            );
            let scene = build_scene(&state, 640.0, 460.0, None, None);
            let shortcut = scene
                .hits
                .iter()
                .find(|hit| hit.action == choose)
                .expect("destination-only shortcut")
                .rect;
            assert_eq!((shortcut.w, shortcut.h), (64.0, 22.0));
            let run = |label: &str, expected_rtl: bool| {
                scene
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::Text {
                            text, rect, rtl, ..
                        } if text == label
                            && *rtl == expected_rtl
                            && shortcut.intersect(*rect) == Some(*rect) =>
                        {
                            Some(*rect)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing shortcut run: {label}"))
            };
            let drive = run("G:", false);
            let caption = run("وجهة", true);
            assert!(drive.right() < caption.x);
            for rect in [drive, caption] {
                assert_eq!(
                    scene.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
                    Some(&choose)
                );
            }
            assert!(!scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == "حفظ G:")));
            assert!(scene
                .hits
                .iter()
                .any(|hit| hit.action == UiAction::PickUndeleteFolder));
            let save = scene
                .hits
                .iter()
                .find(|hit| hit.action == UiAction::RunUndeleteRecover);
            assert_eq!(save.is_some(), can_save);
            if let Some(save) = save {
                assert!(save.rect.intersect(shortcut).is_none());
            }
        }
    }

    #[test]
    fn recovery_preview_shows_only_the_current_recorded_location_or_unknown() {
        const A: &str = "location-fixture-a";
        const B: &str = "location-fixture-b";
        const NAME: &str = "تقرير.pdf";
        const PATH_A: &str = r"C:\First\تقرير.pdf";
        const PATH_B: &str = r"C:\Second\تقرير.pdf";
        const RECORDED: &str = "المسار المسجّل";
        const UNKNOWN: &str = "المسار الأصلي غير معروف";
        let in_card = |scene: &Scene, card: Rect, expected: &str, direction: bool| {
            scene.cmds.iter().find_map(|cmd| {
                let DrawCmd::Text {
                    text, rect, rtl, ..
                } = cmd
                else {
                    return None;
                };
                let inside = card.intersect(*rect) == Some(*rect);
                (text == expected && *rtl == direction && inside).then_some(*rect)
            })
        };
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_source_drive = "C".into();
        state.undelete_filter = UndeleteCategoryFilter::All;
        let report = state.undelete_report.as_mut().unwrap();
        report.files.truncate(1);
        report.files[0].id = A.into();
        report.files[0].name = NAME.into();
        report.files[0].original_path = Some(PATH_A.into());
        report.files[0].size_bytes = 1024;
        let mut duplicate = report.files[0].clone();
        duplicate.id = B.into();
        duplicate.original_path = Some(PATH_B.into());
        duplicate.size_bytes = 1025;
        assert_eq!(format_bytes_human(1024), format_bytes_human(1025));
        report.files.push(duplicate);
        report.recoverable_count = 2;
        state.selected_undelete_ids.clear();
        state.selected_undelete_ids.insert(A.into());

        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            for (width, height) in [(640.0, 460.0), (820.0, 560.0), (1060.0, 720.0)] {
                let build = |state: &AppState| build_scene(state, width, height, None, None);
                let reveal = |state: &mut AppState| {
                    let scene = build(state);
                    state.set_current_scroll(scene.reveal_recovery_preview_card().unwrap());
                    let shown = build(state);
                    let card = shown.recovery_preview_card.unwrap();
                    assert_eq!(card.h, 254.0);
                    assert_eq!(shown.content_viewport.intersect(card), Some(card));
                    shown
                };
                state.undelete_preview_id = None;
                state.set_current_scroll(0.0);
                let initial = build(&state);
                state.set_current_scroll(
                    initial
                        .restore_recovery_preview_row(B, initial.content_viewport.y + 8.0)
                        .unwrap(),
                );
                let positioned = build(&state);
                let origin = positioned.recovery_preview_origin_y(B).unwrap();
                let opener = positioned.recovery_preview_opener(B).unwrap();
                assert_eq!(
                    positioned.hit_test(opener.x + opener.w / 2.0, opener.y + opener.h / 2.0),
                    Some(&UiAction::ToggleUndeletePreview(B.into()))
                );

                for (id, path, other) in [(A, PATH_A, PATH_B), (B, PATH_B, PATH_A)] {
                    state.undelete_preview_id = Some(id.into());
                    let scene = reveal(&mut state);
                    let card = scene.recovery_preview_card.unwrap();
                    let name = in_card(&scene, card, NAME, false).unwrap();
                    let label = in_card(&scene, card, RECORDED, true).unwrap();
                    let value = in_card(&scene, card, path, false).unwrap();
                    assert_eq!(
                        label,
                        Rect::new(card.x + 14.0, card.y + 55.0, card.w - 28.0, 16.0)
                    );
                    assert_eq!(
                        value,
                        Rect::new(card.x + 14.0, card.y + 72.0, card.w - 28.0, 18.0)
                    );
                    assert!(name.bottom() <= label.y && label.bottom() <= value.y);
                    assert!(value.bottom() <= card.y + 92.0);
                    let (ordinal, bytes, selection, other_bytes, other_selection) = if id == A {
                        (
                            "1/2",
                            "1024",
                            "ضمن الاختيار الحالي",
                            "1025",
                            "مش ضمن الاختيار الحالي",
                        )
                    } else {
                        (
                            "2/2",
                            "1025",
                            "مش ضمن الاختيار الحالي",
                            "1024",
                            "ضمن الاختيار الحالي",
                        )
                    };
                    let ordinal_label = in_card(&scene, card, "الموضع ضمن المعروض", true).unwrap();
                    let ordinal_value = in_card(&scene, card, ordinal, false).unwrap();
                    let size_label = in_card(&scene, card, "الحجم المسجّل (بايت)", true).unwrap();
                    let size_value = in_card(&scene, card, bytes, false).unwrap();
                    let selected = in_card(&scene, card, selection, true).unwrap();
                    assert!(value.bottom() <= ordinal_label.y);
                    assert!(ordinal_value.right() < ordinal_label.x);
                    assert!(size_value.right() < size_label.x);
                    assert_eq!(ordinal_label.y, ordinal_value.y);
                    assert_eq!(size_label.y, size_value.y);
                    assert!(ordinal_label.bottom() <= size_label.y);
                    assert!(size_label.bottom() <= selected.y);
                    assert!(selected.bottom() <= card.y + 154.0);
                    for rect in [
                        ordinal_label,
                        ordinal_value,
                        size_label,
                        size_value,
                        selected,
                    ] {
                        assert_eq!(scene.content_viewport.intersect(rect), Some(rect));
                        assert_eq!(
                            scene.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
                            None
                        );
                    }
                    assert!(in_card(&scene, card, other_bytes, false).is_none());
                    assert!(in_card(&scene, card, other_selection, true).is_none());
                    assert!(in_card(&scene, card, other, false).is_none());
                    assert!(in_card(&scene, card, UNKNOWN, true).is_none());
                    assert!(scene.cmds.iter().any(|cmd| matches!(
                        cmd,
                        DrawCmd::Text { rect, .. }
                            if card.intersect(*rect) == Some(*rect)
                                && rect.y >= card.y + 154.0
                                && rect.bottom() == card.y + 246.0
                    )));
                    let close = Rect::new(card.x + 12.0, card.y + 6.0, 74.0, 26.0);
                    assert_eq!(
                        scene.hit_test(close.x + close.w / 2.0, close.y + close.h / 2.0),
                        Some(&UiAction::ToggleUndeletePreview(id.into()))
                    );
                }

                for missing in [None, Some("   ".into())] {
                    let blank = missing.is_some();
                    state.undelete_report.as_mut().unwrap().files[1].original_path = missing;
                    state.undelete_preview_id = Some(B.into());
                    let scene = reveal(&mut state);
                    let card = scene.recovery_preview_card.unwrap();
                    assert!(in_card(&scene, card, UNKNOWN, true).is_some());
                    assert!(in_card(&scene, card, RECORDED, true).is_none());
                    let value = Rect::new(card.x + 14.0, card.y + 72.0, card.w - 28.0, 18.0);
                    if blank {
                        assert_eq!(
                            in_card(&scene, card, "النص المسجّل فارغ.", true),
                            Some(value)
                        );
                    } else {
                        assert!(!scene.cmds.iter().any(
                            |cmd| matches!(cmd, DrawCmd::Text { rect, .. } if *rect == value)
                        ));
                    }
                    assert!(in_card(&scene, card, PATH_A, false).is_none());
                    assert!(in_card(&scene, card, PATH_B, false).is_none());
                }
                let report = state.undelete_report.as_mut().unwrap();
                report.files[1].original_path = Some(PATH_B.into());
                state.undelete_preview_id = None;
                let closed = build(&state);
                let return_scroll = closed.restore_recovery_preview_row(B, origin).unwrap();
                state.set_current_scroll(return_scroll);
                let returned = build(&state);
                assert!(returned.recovery_preview_card.is_none());
                assert_eq!(returned.recovery_preview_origin_y(B), Some(origin));
                let opener = returned.recovery_preview_opener(B).unwrap();
                assert_eq!(
                    returned.hit_test(opener.x + opener.w / 2.0, opener.y + opener.h / 2.0),
                    Some(&UiAction::ToggleUndeletePreview(B.into()))
                );
                assert_eq!(state.selected_undelete_ids.len(), 1);
                assert!(state.selected_undelete_ids.contains(A));

                state.undelete_preview_id = Some("stale-location-fixture".into());
                let stale = build(&state);
                assert!(stale.recovery_preview_card.is_none());
                state.undelete_preview_id = Some(B.into());
                state.undelete_activity = Some(UndeleteActivity::Scan {
                    source_drive: "C".into(),
                });
                let pending = build(&state);
                assert!(pending.recovery_preview_card.is_none());
                state.undelete_activity = None;
            }
        }
    }

    #[test]
    fn recorded_preview_states_why_full_text_is_unavailable_without_rebinding() {
        use RecoveryTextCommand::*;
        let mut st = AppState::demo_preview("synthetic".into(), true);
        st.tab = ActiveTab::Undelete;
        st.undelete_subtab = UndeleteSubTab::Recovery;
        let entry = &mut st.undelete_report.as_mut().unwrap().files[0];
        let id = entry.id.clone();
        entry.original_path = Some(format!("relative\\{}tail", "x".repeat(180)));
        let selected = st.selected_undelete_ids.clone();
        assert!(st.toggle_undelete_preview(id.clone()));
        let open = st.recovery_text_action(Open).unwrap();
        assert!(st.apply_recovery_text_action(&open));
        let stale = st.recovery_text_action(Next).unwrap();

        for (raw, label, note) in [
            (
                Some("x".repeat(RECORDED_TEXT_BYTE_BUDGET + 1)),
                "المسار المسجّل",
                Some("النص أطول من حد العرض الكامل."),
            ),
            (
                Some("   ".into()),
                "المسار الأصلي غير معروف",
                Some("النص المسجّل فارغ."),
            ),
            (None, "المسار الأصلي غير معروف", None),
        ] {
            st.undelete_report.as_mut().unwrap().files[0].original_path = raw;
            assert!(!st.apply_recovery_text_action(&stale));
            assert!(st.recovery_text_action(Open).is_none());
            let initial = build_scene(&st, 640.0, 460.0, None, None);
            st.set_current_scroll(initial.reveal_recovery_preview_card().unwrap());
            let scene = build_scene(&st, 640.0, 460.0, None, None);
            let card = scene.recovery_preview_card.unwrap();
            assert_eq!(card.h, 254.0);
            assert_eq!(scene.content_viewport.intersect(card), Some(card));
            let label_rect = Rect::new(card.x + 14.0, card.y + 55.0, card.w - 28.0, 16.0);
            assert!(scene.cmds.iter().any(|cmd| matches!(cmd,
                DrawCmd::Text { text, rect, rtl: true, .. }
                    if text == label && *rect == label_rect
            )));
            let value = Rect::new(card.x + 14.0, card.y + 72.0, card.w - 28.0, 18.0);
            let actual = scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text, rect, rtl, ..
                } if *rect == value => Some((text.as_str(), *rtl)),
                _ => None,
            });
            assert_eq!(actual, note.map(|reason| (reason, true)));
            assert!(!scene
                .hits
                .iter()
                .any(|hit| matches!(&hit.action, UiAction::RecoveryRecordedText(_))));
            assert_eq!(st.selected_undelete_ids, selected);
            assert_eq!(st.undelete_preview_id.as_deref(), Some(id.as_str()));
        }
    }

    #[test]
    fn recorded_reader_keeps_compact_preview_geometry_and_distinguishes_opaque_tails() {
        use RecoveryTextCommand::*;
        let mut st = AppState::demo_preview("synthetic".into(), true);
        st.tab = ActiveTab::Undelete;
        st.undelete_subtab = UndeleteSubTab::Recovery;
        let report = st.undelete_report.as_mut().unwrap();
        report.files.truncate(1);
        report.files[0].id = "reader-a".into();
        report.files[0].name = "same-name.txt".into();
        report.files[0].original_path = Some(format!("relative\\{}TAIL-A", "x".repeat(260)));
        let mut b = report.files[0].clone();
        b.id = "reader-b".into();
        b.original_path = Some(format!("relative\\{}TAIL-B", "x".repeat(260)));
        report.files.push(b);
        st.selected_undelete_ids.clear();
        st.selected_undelete_ids.insert("reader-a".into());
        let selected = st.selected_undelete_ids.clone();

        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            st.theme = theme;
            for (w, h) in [(640.0, 460.0), (820.0, 560.0)] {
                let build = |state: &AppState| build_scene(state, w, h, None, None);
                for (id, tail, other) in [
                    ("reader-a", "TAIL-A", "TAIL-B"),
                    ("reader-b", "TAIL-B", "TAIL-A"),
                ] {
                    st.clear_undelete_preview();
                    st.set_current_scroll(0.0);
                    assert!(st.toggle_undelete_preview(id.into()));
                    let before = build(&st);
                    st.set_current_scroll(before.reveal_recovery_preview_card().unwrap());
                    let normal = build(&st);
                    let card = normal.recovery_preview_card.unwrap();
                    assert_eq!(card.h, 254.0);
                    assert_eq!(normal.content_viewport.intersect(card), Some(card));
                    let open = st.recovery_text_action(Open).unwrap();
                    let target = normal
                        .keyboard_target(&UiAction::RecoveryRecordedText(open.clone()))
                        .unwrap()
                        .rect;
                    assert_eq!(card.intersect(target), Some(target));
                    assert!(st.apply_recovery_text_action(&open));
                    let last = st.recovery_text_action(Last).unwrap();
                    assert!(st.apply_recovery_text_action(&last));
                    assert!(!st.apply_recovery_text_action(&last));
                    let reader = build(&st);
                    assert_eq!(reader.recovery_preview_card, Some(card));
                    let body = Rect::new(card.x + 14.0, card.y + 113.0, card.w - 28.0, 97.0);
                    assert_eq!(reader.content_viewport.intersect(body), Some(body));
                    assert!(reader.cmds.iter().any(|cmd| matches!(cmd,
                        DrawCmd::Text { text, rect, rtl: false, wrap: true, .. }
                            if *rect == body && text.ends_with(tail) && !text.contains(other)
                    )));
                    assert!(reader.hit_test(body.x + 1.0, body.y + 1.0).is_none());
                    let back = st.recovery_text_action(Back).unwrap();
                    let back_key = UiAction::RecoveryRecordedText(back.clone());
                    assert!(reader.keyboard_target(&back_key).is_some());
                    assert_eq!(
                        reader
                            .keyboard_target(&UiAction::ToggleUndeletePreview(id.into()))
                            .unwrap()
                            .rect,
                        Rect::new(card.x + 12.0, card.y + 6.0, 74.0, 26.0)
                    );
                    assert!(reader
                        .keyboard_target(&UiAction::RunUndeleteRecover)
                        .is_none());
                    assert!(st.apply_recovery_text_action(&back));
                    assert_eq!(build(&st).recovery_preview_card, Some(card));
                    assert_eq!(st.selected_undelete_ids, selected);
                }
            }
        }
    }

    #[test]
    fn recovery_preview_identity_uses_current_capped_projection_not_report_totals() {
        let mut state = AppState::demo_preview("synthetic".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_source_drive = "C".into();
        state.undelete_filter = UndeleteCategoryFilter::All;
        state.selected_undelete_ids.clear();
        let report = state.undelete_report.as_mut().unwrap();
        let seed = report.files[0].clone();
        let row = |i: usize| {
            let mut entry = seed.clone();
            entry.id = format!("candidate-{i}");
            let is_image = i.is_multiple_of(2);
            entry.category = if is_image { "image" } else { "document" }.into();
            entry.size_bytes = 10_000 + i as u64;
            entry
        };
        report.files = (0..=UNDELETE_VISIBLE_CAP).map(&row).collect();
        let mut foreign = row(900);
        foreign.source_drive = "X".into();
        let mut unavailable = row(901);
        unavailable.recoverability = Recoverability::Unrecoverable;
        report.files.insert(0, foreign);
        report.files.insert(0, unavailable);
        report.files.insert(3, row(0)); // Duplicate ID must not shift visible ordinal.
        report.recoverable_count = 9999;

        let build = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let check = |state: &AppState, ordinal: &str, bytes: &str| {
            let scene = build(state);
            let card = scene.recovery_preview_card.unwrap();
            for value in [ordinal, bytes] {
                assert!(scene.cmds.iter().any(|cmd| matches!(cmd,
                    DrawCmd::Text { text, rect, rtl: false, .. }
                        if text == value && card.intersect(*rect) == Some(*rect)
                )));
            }
        };
        let set_preview = |state: &mut AppState, i: usize| {
            state.undelete_preview_id = Some(format!("candidate-{i}"));
        };
        set_preview(&mut state, UNDELETE_VISIBLE_CAP - 1);
        check(&state, "250/250", "10249");
        set_preview(&mut state, UNDELETE_VISIBLE_CAP);
        assert!(build(&state).recovery_preview_card.is_none());
        set_preview(&mut state, 900);
        assert!(build(&state).recovery_preview_card.is_none());
        set_preview(&mut state, 901);
        assert!(build(&state).recovery_preview_card.is_none());

        state.undelete_filter = UndeleteCategoryFilter::Documents;
        set_preview(&mut state, 249);
        check(&state, "125/125", "10249");
        // Same report, ID, and row count; no cached bytes may leak into a new scene.
        state
            .undelete_report
            .as_mut()
            .unwrap()
            .files
            .iter_mut()
            .find(|file| file.id == "candidate-249")
            .unwrap()
            .size_bytes = 77777;
        check(&state, "125/125", "77777");
        assert!(state.selected_undelete_ids.is_empty());
    }

    #[test]
    fn recovery_preview_page_step_uses_actual_row_height_and_capped_ordinals() {
        let mut state = AppState::demo_preview("synthetic".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_source_drive = "C".into();
        state.undelete_filter = UndeleteCategoryFilter::All;
        let report = state.undelete_report.as_mut().unwrap();
        let seed = report.files[0].clone();
        let row = |i: usize| {
            let mut entry = seed.clone();
            entry.id = format!("page-preview-{i:03}");
            entry.source_drive = "C".into();
            entry.recoverability = Recoverability::Recoverable;
            entry
        };
        let mut hidden = row(UNDELETE_VISIBLE_CAP + 1);
        hidden.source_drive = "Z".into();
        report.files = vec![hidden, row(0), row(0)];
        report.files.extend((1..=UNDELETE_VISIBLE_CAP).map(row));
        state.selected_undelete_ids.clear();
        state
            .selected_undelete_ids
            .insert("page-preview-000".into());
        let selected = state.selected_undelete_ids.clone();
        let action = |i: usize| UiAction::ToggleUndeletePreview(format!("page-preview-{i:03}"));
        let first = action(0);
        let last = action(UNDELETE_VISIBLE_CAP - 1);

        for (width, height, row_h, step) in
            [(640.0, 460.0, 78.0, 5usize), (820.0, 560.0, 58.0, 9usize)]
        {
            state.clear_undelete_preview();
            let scene = build_scene(&state, width, height, None, None);
            assert_eq!(scene.recovery_preview_targets.len(), UNDELETE_VISIBLE_CAP);
            assert_eq!(
                scene
                    .recovery_preview_keyboard_target(&first)
                    .unwrap()
                    .evidence
                    .h,
                row_h
            );
            assert_eq!(
                scene
                    .page_recovery_preview_target(&first, false)
                    .unwrap()
                    .action,
                action(step)
            );
            assert_eq!(
                scene
                    .page_recovery_preview_target(&first, true)
                    .unwrap()
                    .action,
                first
            );
            assert_eq!(
                scene
                    .page_recovery_preview_target(&last, false)
                    .unwrap()
                    .action,
                last
            );
            assert_eq!(
                scene
                    .page_recovery_preview_target(&last, true)
                    .unwrap()
                    .action,
                action(UNDELETE_VISIBLE_CAP - 1 - step)
            );
            assert!(scene
                .page_recovery_preview_target(&action(UNDELETE_VISIBLE_CAP), false)
                .is_none());
            assert!(scene
                .page_recovery_preview_target(&action(UNDELETE_VISIBLE_CAP + 1), false)
                .is_none());

            // Card Close is the same ordinal, but its taller geometry must not
            // shrink the page step or create an extra stop.
            assert!(state.toggle_undelete_preview("page-preview-120".into()));
            let opened = build_scene(&state, width, height, None, None);
            let close = opened
                .recovery_preview_keyboard_target(&action(120))
                .unwrap();
            assert!(close.close);
            assert_eq!(close.evidence.h, 254.0);
            assert_eq!(
                opened
                    .page_recovery_preview_target(&action(120), false)
                    .unwrap()
                    .action,
                action(120 + step)
            );
            assert_eq!(
                opened
                    .page_recovery_preview_target(&action(120), true)
                    .unwrap()
                    .action,
                action(120 - step)
            );
            assert_eq!(
                state.undelete_preview_id.as_deref(),
                Some("page-preview-120")
            );
            assert_eq!(state.selected_undelete_ids, selected);
        }

        state.clear_undelete_preview();
        state.undelete_report.as_mut().unwrap().files = vec![{
            let mut entry = seed;
            entry.id = "page-preview-000".into();
            entry
        }];
        assert!(state.toggle_undelete_preview("page-preview-000".into()));
        let single = build_scene(&state, 640.0, 460.0, None, None);
        assert_eq!(single.recovery_preview_targets.len(), 1);
        for backward in [false, true] {
            assert_eq!(
                single
                    .page_recovery_preview_target(&first, backward)
                    .unwrap()
                    .action,
                first
            );
        }
        state.undelete_subtab = UndeleteSubTab::Protection;
        assert!(build_scene(&state, 640.0, 460.0, None, None)
            .page_recovery_preview_target(&first, false)
            .is_none());
        assert_eq!(state.selected_undelete_ids, selected);
    }

    #[test]
    fn recovery_preview_opener_marks_the_open_id_independently_of_selection() {
        const A: &str = "same-name-a";
        const B: &str = "same-name-b";
        let check_opener = |scene: &Scene, id: &str, open: bool, palette: Palette| {
            let opener = scene
                .recovery_preview_opener(id)
                .expect("existing preview opener");
            assert_eq!((opener.w, opener.h), (58.0, 28.0));
            let label = if open { "إغلاق" } else { "معاينة" };
            let fill = if open {
                palette.accent
            } else {
                palette.ghost_bg
            };
            let fg = if open { Color::WHITE } else { palette.accent };
            let text_box = Rect::new(opener.x + 8.0, opener.y, 42.0, 28.0);
            assert!(scene.cmds.iter().any(|cmd| matches!(
                cmd,
                DrawCmd::Text { text, rect, color, rtl: true, .. }
                    if text == label && *rect == text_box && *color == fg
            )));
            assert!(scene.cmds.iter().any(|cmd| matches!(
                cmd,
                DrawCmd::FillRoundedRect { rect, color, .. }
                    if *rect == opener && *color == fill
            )));
            let action = UiAction::ToggleUndeletePreview(id.into());
            let expected = if open {
                let card = scene.recovery_preview_card.unwrap();
                Rect::new(card.x + 12.0, card.y + 6.0, 74.0, 26.0)
            } else {
                opener
            };
            assert_eq!(scene.keyboard_target(&action).unwrap().rect, expected);
            assert_eq!(
                scene
                    .recovery_preview_targets
                    .iter()
                    .filter(|target| target.hit.action == action)
                    .count(),
                1
            );
            assert!(scene
                .keyboard_targets
                .iter()
                .all(|target| target.action != action));
            opener
        };
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_source_drive = "C".into();
        state.undelete_dest_dir = r"G:\Recovered".into();
        state.undelete_filter = UndeleteCategoryFilter::All;
        let report = state.undelete_report.as_mut().unwrap();
        report.files.truncate(1);
        report.files[0].id = A.into();
        report.files[0].name = "تقرير.pdf".into();
        report.files[0].original_path = Some(r"C:\First\report.pdf".into());
        let mut duplicate = report.files[0].clone();
        duplicate.id = B.into();
        duplicate.original_path = Some(r"C:\Second\report.pdf".into());
        report.files.push(duplicate);
        report.recoverable_count = 2;
        state.selected_undelete_ids.clear();
        state.selected_undelete_ids.insert(A.into());

        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            state.theme = theme;
            let palette = Palette::for_theme(theme);
            for (width, height) in [(640.0, 460.0), (820.0, 560.0), (1060.0, 720.0)] {
                let build = |state: &AppState| build_scene(state, width, height, None, None);
                state.set_current_scroll(0.0);
                state.undelete_preview_id = Some(B.into());
                let open_b = build(&state);
                assert!(open_b.recovery_preview_card.is_some());
                check_opener(&open_b, A, false, palette);
                check_opener(&open_b, B, true, palette);

                state.undelete_preview_id = Some(A.into());
                let open_a = build(&state);
                assert!(open_a.recovery_preview_card.is_some());
                check_opener(&open_a, A, true, palette);
                check_opener(&open_a, B, false, palette);
                assert_eq!(
                    open_a.recovery_preview_openers,
                    open_b.recovery_preview_openers
                );

                state.undelete_preview_id = Some(B.into());
                for id in [A, B] {
                    state.set_current_scroll(0.0);
                    let top = build(&state);
                    let offset = top
                        .restore_recovery_preview_row(id, top.content_viewport.y + 8.0)
                        .unwrap();
                    state.set_current_scroll(offset);
                    let shown = build(&state);
                    let opener = check_opener(&shown, id, id == B, palette);
                    assert_eq!(shown.content_viewport.intersect(opener), Some(opener));
                    assert_eq!(
                        shown.hit_test(opener.x + opener.w / 2.0, opener.y + opener.h / 2.0),
                        Some(&UiAction::ToggleUndeletePreview(id.into()))
                    );
                    let row = shown
                        .hits
                        .iter()
                        .find(|hit| hit.action == UiAction::ToggleUndeleteSelect(id.into()))
                        .expect("existing selectable row");
                    let check_rect = Rect::new(row.rect.right() - 33.0, opener.y + 7.0, 14.0, 14.0);
                    let checked = shown.cmds.iter().any(|cmd| {
                        matches!(
                            cmd,
                            DrawCmd::Icon { kind: IconKind::Check, rect, .. } if *rect == check_rect
                        )
                    });
                    assert_eq!(checked, id == A);
                }
                assert_eq!(state.selected_undelete_ids.len(), 1);
                assert!(state.selected_undelete_ids.contains(A));

                state.set_current_scroll(0.0);
                state.undelete_preview_id = None;
                let closed = build(&state);
                assert!(closed.recovery_preview_card.is_none());
                check_opener(&closed, A, false, palette);
                check_opener(&closed, B, false, palette);
                state.undelete_preview_id = Some("stale-preview-id".into());
                let stale = build(&state);
                assert!(stale.recovery_preview_card.is_none());
                check_opener(&stale, A, false, palette);
                check_opener(&stale, B, false, palette);

                state.undelete_preview_id = Some(B.into());
                state.undelete_activity = Some(UndeleteActivity::Scan {
                    source_drive: "C".into(),
                });
                let pending = build(&state);
                assert!(pending.recovery_preview_card.is_none());
                assert!(pending.recovery_preview_openers.is_empty());
                assert!(!pending
                    .hits
                    .iter()
                    .any(|hit| matches!(&hit.action, UiAction::ToggleUndeletePreview(_))));
                state.undelete_activity = None;
            }
        }
    }

    #[test]
    fn recovery_badge_distinguishes_deep_fragment_from_quick_candidate() {
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
        state.tab = ActiveTab::Undelete;
        state.selected_undelete_ids.clear();
        let report = state.undelete_report.as_mut().unwrap();
        report.files.truncate(1);
        let id = report.files[0].id.clone();
        assert_eq!(report.files[0].recoverability, Recoverability::Recoverable);

        for (source, expected, not_expected) in [
            (ScanSource::QuickMft, "استرجاع محتمل", "مقطع غير مؤكّد"),
            (ScanSource::DeepCarve, "مقطع غير مؤكّد", "استرجاع محتمل"),
        ] {
            let report = state.undelete_report.as_mut().unwrap();
            report.scan_source = source;
            let row = &mut report.files[0];
            row.scan_source = source;
            if source == ScanSource::DeepCarve {
                row.original_path = None;
                row.mft_record = None;
            }

            for width in [640.0, 820.0] {
                let scene = build_scene(&state, width, 720.0, None, None);
                let has_text = |expected: &str| {
                    scene.cmds.iter().any(|cmd| {
                        matches!(
                            cmd, DrawCmd::Text { text, rtl: true, .. } if text == expected
                        )
                    })
                };
                assert!(has_text(expected));
                assert!(!has_text(not_expected));
                assert!(!has_text("سليم"));
                assert!(scene.hits.iter().any(|hit| matches!(
                    &hit.action, UiAction::ToggleUndeleteSelect(row_id) if row_id == &id
                )));
                assert!(!scene
                    .hits
                    .iter()
                    .any(|hit| hit.action == UiAction::RunUndeleteRecover));
            }
        }
    }

    #[test]
    fn recovery_nonselectable_report_count_preserves_action_projection() {
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_filter = UndeleteCategoryFilter::All;
        state.selected_undelete_ids.clear();
        let report = state.undelete_report.as_mut().unwrap();
        report.files.truncate(1);
        let positive = report.files[0].clone();
        let mut unavailable = positive.clone();
        unavailable.id = "synthetic-unavailable".into();
        unavailable.name = "synthetic-metadata-only-name".into();
        unavailable.original_path = Some(r"C:\Synthetic\NeverDrawThis".into());
        unavailable.recoverability = Recoverability::Unrecoverable;
        unavailable.payload = fadda_undelete::PayloadLocation::Resident(vec![1, 2, 3]);
        report.files.push(unavailable.clone());
        report.recoverable_count = 1;
        report.partial_count = 0;
        report.unrecoverable_count = 0;

        // An injected hidden row still cannot be selected or previewed.
        state.toggle_undelete_entry(unavailable.id.clone());
        assert!(!state.toggle_undelete_preview(unavailable.id.clone()));
        assert!(state.undelete_entries_to_recover().is_empty());
        state.toggle_visible_undelete_entries();
        assert_eq!(state.undelete_entries_to_recover()[0].id, positive.id);
        let snapshot = |targets: &[HitRegion]| {
            targets
                .iter()
                .map(|hit| (hit.action.clone(), hit.rect))
                .collect::<Vec<_>>()
        };
        let count_label = "حسب التقرير: 7 نتيجة غير متاحة للحفظ";
        let caption = "العدد لكل التصنيفات. النتائج دي من غير معاينة أو اختيار.";
        for width in [640.0, 820.0, 1060.0] {
            state.set_current_scroll(0.0);
            state.undelete_report.as_mut().unwrap().unrecoverable_count = 0;
            let without = build_scene(&state, width, 720.0, None, None);
            state.undelete_report.as_mut().unwrap().unrecoverable_count = 7;
            let with = build_scene(&state, width, 720.0, None, None);
            assert_eq!(snapshot(&with.hits), snapshot(&without.hits));
            assert_eq!(
                snapshot(&with.keyboard_targets),
                snapshot(&without.keyboard_targets)
            );
            assert_eq!(
                with.recovery_preview_openers,
                without.recovery_preview_openers
            );
            assert!(!with.cmds.iter().any(|cmd| matches!(
                cmd, DrawCmd::Text { text, .. } if text == &unavailable.name
                    || text.contains("NeverDrawThis")
            )));
            let top = build_scene(&state, width, 460.0, None, None);
            state.set_current_scroll(top.max_scroll);
            let shown = build_scene(&state, width, 460.0, None, None);
            for label in [count_label, caption] {
                let rect = shown
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::Text {
                            text,
                            rect,
                            rtl: true,
                            wrap: true,
                            ..
                        } if text == label => Some(*rect),
                        _ => None,
                    })
                    .expect("informational count reachable");
                assert_eq!(shown.content_viewport.intersect(rect), Some(rect));
                assert!(shown
                    .hits
                    .iter()
                    .all(|hit| hit.rect.intersect(rect).is_none()));
                assert!(shown
                    .keyboard_targets
                    .iter()
                    .all(|hit| hit.rect.intersect(rect).is_none()));
                assert!(shown
                    .hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
                    .is_none());
            }
            assert_eq!(state.undelete_entries_to_recover().len(), 1);
            assert_eq!(state.undelete_entries_to_recover()[0].id, positive.id);
        }
    }

    #[test]
    fn recovery_nonselectable_count_requires_current_idle_report() {
        use crate::state::WorkerEvent;

        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.selected_undelete_ids.clear();
        let mut report = state.undelete_report.take().unwrap();
        // Exactly the worker's real output shape: rows were dropped, count retained.
        report.files.clear();
        report.recoverable_count = 0;
        report.partial_count = 0;
        report.unrecoverable_count = 9;
        let visible = |state: &AppState| {
            let scene = build_scene(state, 820.0, 720.0, None, None);
            let has_count = scene.cmds.iter().any(|cmd| matches!(
                cmd, DrawCmd::Text { text, .. } if text == "حسب التقرير: 9 نتيجة غير متاحة للحفظ"
            ));
            assert!(!scene.hits.iter().any(|hit| matches!(
                hit.action,
                UiAction::ToggleUndeleteSelect(_)
                    | UiAction::ToggleUndeleteSelectAll
                    | UiAction::ToggleUndeletePreview(_)
                    | UiAction::RunUndeleteRecover
            )));
            has_count
        };
        assert!(!visible(&state));
        state.undelete_report = Some(report.clone());
        for filter in UndeleteCategoryFilter::ALL {
            state.set_undelete_filter(filter);
            assert!(visible(&state), "report count is across categories");
        }
        // Both pending scan/save (and other busy activity) suppress the count.
        for activity in [
            UndeleteActivity::Scan {
                source_drive: "C".into(),
            },
            UndeleteActivity::Save {
                destination: PathBuf::from(r"G:\Synthetic"),
                selected_source_letter: None,
            },
            UndeleteActivity::DiskHealth,
        ] {
            state.undelete_activity = Some(activity);
            assert!(!visible(&state));
        }
        state.undelete_activity = None;
        state.note_undelete_enqueue(
            UndeleteActivity::Scan {
                source_drive: "C".into(),
            },
            false,
        );
        assert!(!visible(&state), "failed new request must not look fresh");
        state.note_undelete_enqueue(
            UndeleteActivity::Scan {
                source_drive: "C".into(),
            },
            true,
        );
        state.apply_event(WorkerEvent::UndeleteScanned(Ok(report.clone())));
        assert!(visible(&state));

        state.undelete_report.as_mut().unwrap().drive_letter = "X".into();
        assert!(!visible(&state));
        state.undelete_report = Some(report.clone());
        state.undelete_activity = Some(UndeleteActivity::Scan {
            source_drive: "C".into(),
        });
        state.set_undelete_source_drive("X".into());
        assert!(!visible(&state));
        state.apply_event(WorkerEvent::UndeleteScanned(Ok(report.clone())));
        assert!(!visible(&state));
        state.undelete_activity = Some(UndeleteActivity::Scan {
            source_drive: "X".into(),
        });
        state.apply_event(WorkerEvent::UndeleteScanned(Ok(report)));
        assert!(!visible(&state), "mismatched reply");
        assert!(state.undelete_report.is_none());
    }

    mod fat_name_consumer_fixture {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../fadda-undelete/tests/fixtures/name_consumer_fixture.rs"
        ));
    }

    #[test]
    fn fat_exfat_residual_names_are_notes_not_original_paths_or_metadata_actions() {
        use crate::state::WorkerEvent;
        for report in fat_name_consumer_fixture::residual_name_reports() {
            assert_eq!(
                (report.recoverable_count, report.unrecoverable_count),
                (1, 1)
            );
            let positive = &report.files[0];
            let metadata = &report.files[1];
            assert!(positive.original_path.is_none());
            assert!(metadata.original_path.is_none());
            assert_eq!(metadata.recoverability, Recoverability::Unrecoverable);
            assert_eq!(metadata.payload, fadda_undelete::PayloadLocation::Missing);

            let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
            state.tab = ActiveTab::Undelete;
            state.undelete_subtab = UndeleteSubTab::Recovery;
            let mut source = state.drives[0].clone();
            source.letter = report.drive_letter.clone();
            source.filesystem = (if report.drive_letter == "E" {
                "FAT32"
            } else {
                "exFAT"
            })
            .into();
            source.is_system_drive = false;
            state.drives[0] = source;
            state.set_undelete_source_drive(report.drive_letter.clone());
            state.undelete_dest_dir = r"G:\Synthetic".into();
            // Even an unfiltered report injected into state cannot make an
            // unavailable row actionable; the real worker filters it first.
            state.undelete_report = Some(report.clone());
            assert_eq!(state.visible_undelete_entries().count(), 1);
            state.toggle_undelete_entry(metadata.id.clone());
            assert!(!state.toggle_undelete_preview(metadata.id.clone()));
            assert!(state.undelete_entries_to_recover().is_empty());
            state.toggle_visible_undelete_entries();
            let selected = state.undelete_entries_to_recover();
            assert_eq!(selected.len(), 1);
            assert_eq!(selected[0].id, positive.id);

            let fake_original = format!(r"{}:\{}", report.drive_letter, positive.name);
            for width in [640.0, 820.0, 1060.0] {
                let scene = build_scene(&state, width, 1400.0, None, None);
                assert!(scene.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text, .. } if text == &positive.name
                )));
                assert!(scene.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text, rtl: true, .. } if text == &positive.note_ar
                )));
                assert!(!scene.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text, .. } if text == &metadata.name
                        || text == &metadata.note_ar || text == &fake_original
                )));
                assert!(scene.hits.iter().any(|hit| matches!(
                    &hit.action, UiAction::ToggleUndeleteSelect(id) if id == &positive.id
                )));
                assert!(scene.hits.iter().any(|hit| matches!(
                    &hit.action, UiAction::ToggleUndeletePreview(id) if id == &positive.id
                )));
                assert!(!scene.hits.iter().any(|hit| matches!(
                    &hit.action, UiAction::ToggleUndeleteSelect(id)
                    | UiAction::ToggleUndeletePreview(id) if id == &metadata.id
                )));
                assert!(scene
                    .recovery_preview_openers
                    .iter()
                    .all(|(id, _)| id != &metadata.id));
            }
            // Exercise the actual accepted worker-event shape without starting a worker.
            let mut filtered = report.clone();
            filtered
                .files
                .retain(|entry| entry.recoverability != Recoverability::Unrecoverable);
            state.undelete_activity = Some(UndeleteActivity::Scan {
                source_drive: report.drive_letter.clone(),
            });
            state.apply_event(WorkerEvent::UndeleteScanned(Ok(filtered)));
            let accepted = state.scoped_undelete_report().unwrap();
            assert_eq!(accepted.files.len(), 1);
            assert_eq!(accepted.unrecoverable_count, 1);
            assert_eq!(
                state.visible_undelete_entries().next().unwrap().id,
                positive.id
            );
            assert!(state.undelete_entries_to_recover().is_empty());
            state.set_undelete_source_drive("G".into());
            assert!(state.scoped_undelete_report().is_none());
            assert!(state.undelete_entries_to_recover().is_empty());
        }
    }

    #[test]
    fn recovery_current_idle_fat_scope_is_visible_even_when_empty() {
        use crate::state::WorkerEvent;
        for report in fat_name_consumer_fixture::residual_name_reports() {
            assert!(report.scope_note_ar.contains("أول كلاستر"));
            assert!(report.scope_note_ar.contains("اكتمال الفحص مش مؤكد"));
            for shape in 0..3 {
                let mut fixture = report.clone();
                fixture
                    .files
                    .retain(|entry| entry.recoverability != Recoverability::Unrecoverable);
                if shape != 0 {
                    fixture.files.clear();
                    fixture.recoverable_count = 0;
                    if shape == 2 {
                        fixture.unrecoverable_count = 0;
                    }
                }
                let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
                state.tab = ActiveTab::Undelete;
                state.undelete_subtab = UndeleteSubTab::Recovery;
                state.set_undelete_source_drive(fixture.drive_letter.clone());
                state.undelete_activity = Some(UndeleteActivity::Scan {
                    source_drive: fixture.drive_letter.clone(),
                });
                state.apply_event(WorkerEvent::UndeleteScanned(Ok(fixture)));
                assert!(state.scoped_undelete_report().is_some());
                for width in [640.0, 820.0, 1060.0] {
                    state.set_current_scroll(0.0);
                    let top = build_scene(&state, width, 460.0, None, None);
                    let scope_rect = |scene: &Scene| {
                        scene.cmds.iter().find_map(|cmd| match cmd {
                            DrawCmd::Text {
                                text,
                                rect,
                                rtl: true,
                                wrap: true,
                                ..
                            } if text == &report.scope_note_ar => Some(*rect),
                            _ => None,
                        })
                    };
                    let rect = scope_rect(&top).expect("bounded current report scope missing");
                    state.set_current_scroll(
                        (rect.bottom() + 8.0 - top.height).clamp(0.0, top.max_scroll),
                    );
                    let shown = build_scene(&state, width, 460.0, None, None);
                    let caption = scope_rect(&shown).unwrap();
                    assert_eq!(shown.content_viewport.intersect(caption), Some(caption));
                    if shape != 0 {
                        assert!(!shown.hits.iter().any(|hit| matches!(
                            hit.action,
                            UiAction::ToggleUndeleteSelect(_)
                                | UiAction::ToggleUndeleteSelectAll
                                | UiAction::RunUndeleteRecover
                        )));
                    }
                }
            }
        }
    }

    #[test]
    fn recovery_bound_save_failure_retains_current_report_disclosures() {
        use crate::state::WorkerEvent;

        const SCOPE: &str = "نطاق مسجّل محدود؛ اكتمال الفحص مش مؤكّد.";
        const UNAVAILABLE: &str = "حسب التقرير: 9 نتيجة غير متاحة للحفظ";
        const SAVE_ERROR: &str = "synthetic save failure";
        let text_rect = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: true,
                    wrap: true,
                    ..
                } if text == expected => Some(*rect),
                _ => None,
            })
        };
        let hidden = |scene: &Scene| {
            assert!(text_rect(scene, SCOPE).is_none());
            assert!(text_rect(scene, UNAVAILABLE).is_none());
        };
        let actions = |scene: &Scene| {
            scene
                .hits
                .iter()
                .map(|hit| hit.action.clone())
                .collect::<Vec<_>>()
        };
        let keys = |scene: &Scene| {
            scene
                .keyboard_targets
                .iter()
                .map(|hit| hit.action.clone())
                .collect::<Vec<_>>()
        };

        for source in [ScanSource::QuickMft, ScanSource::DeepCarve] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                for width in [640.0, 820.0] {
                    let mut state = AppState::demo_preview("synthetic".into(), true);
                    state.tab = ActiveTab::Undelete;
                    state.undelete_subtab = UndeleteSubTab::Recovery;
                    state.undelete_filter = UndeleteCategoryFilter::All;
                    state.theme = theme;
                    let mut report = state.undelete_report.take().unwrap();
                    report.files.truncate(1);
                    report.files[0].scan_source = source;
                    report.scan_source = source;
                    report.scope_note_ar = SCOPE.into();
                    report.recoverable_count = 1;
                    report.partial_count = 0;
                    report.unrecoverable_count = 9;
                    let id = report.files[0].id.clone();
                    let drive = report.drive_letter.clone();
                    state.set_undelete_source_drive(drive.clone());
                    state.note_undelete_enqueue(
                        UndeleteActivity::Scan {
                            source_drive: drive.clone(),
                        },
                        true,
                    );
                    state.apply_event(WorkerEvent::UndeleteScanned(Ok(report.clone())));
                    state.toggle_undelete_entry(id.clone());
                    let selected = state.selected_undelete_ids.clone();
                    assert_eq!(selected.len(), 1);

                    let before = build_scene(&state, width, 2400.0, None, None);
                    assert!(text_rect(&before, SCOPE).is_some());
                    assert!(text_rect(&before, UNAVAILABLE).is_some());
                    assert!(before
                        .hits
                        .iter()
                        .any(|hit| hit.action == UiAction::ToggleUndeletePreview(id.clone())));

                    // Only an in-memory accepted activity and typed outcome.
                    // No save/scan command, source file or destination is opened.
                    state.note_undelete_enqueue(
                        UndeleteActivity::Save {
                            destination: PathBuf::from(r"G:\Synthetic"),
                            selected_source_letter: None,
                        },
                        true,
                    );
                    hidden(&build_scene(&state, width, 2400.0, None, None));
                    state.apply_event(WorkerEvent::UndeleteRecovered {
                        ok_cnt: 0,
                        uncertain_cnt: 0,
                        fail_cnt: 1,
                        first_error: Some(SAVE_ERROR.into()),
                        single_saved_name: None,
                    });
                    assert!(state
                        .undelete_status
                        .as_ref()
                        .is_some_and(|status| status.tone == StatusTone::Error));
                    assert!(state.visible_recovery_save_details().is_some());
                    assert_eq!(state.selected_undelete_ids, selected);
                    assert_eq!(state.undelete_entries_to_recover()[0].id, id);
                    let current = state.scoped_undelete_report().unwrap();
                    assert_eq!(current.scope_note_ar, SCOPE);
                    assert_eq!(current.unrecoverable_count, 9);
                    assert_eq!(current.scan_source, source);

                    let after = build_scene(&state, width, 2400.0, None, None);
                    assert!(text_rect(&after, SCOPE).is_some());
                    assert!(text_rect(&after, UNAVAILABLE).is_some());
                    assert!(text_rect(&after, SAVE_ERROR).is_some());
                    assert_eq!(actions(&after), actions(&before));
                    assert_eq!(keys(&after), keys(&before));

                    // The same existing disclosures are reachable inside the
                    // actual compact content viewport, not actionable rows.
                    for expected in [SCOPE, UNAVAILABLE] {
                        state.set_current_scroll(0.0);
                        let top = build_scene(&state, width, 460.0, None, None);
                        let rect = text_rect(&top, expected).unwrap();
                        state.set_current_scroll(
                            (rect.bottom() + 8.0 - top.content_viewport.bottom())
                                .clamp(0.0, top.max_scroll),
                        );
                        let shown = build_scene(&state, width, 460.0, None, None);
                        let rect = text_rect(&shown, expected).unwrap();
                        let vp = shown.content_viewport;
                        assert!(
                            rect.x >= vp.x
                                && rect.y >= vp.y
                                && rect.right() <= vp.right()
                                && rect.bottom() <= vp.bottom()
                        );
                        assert!(shown
                            .hit_test(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5)
                            .is_none());
                    }
                    state.set_current_scroll(0.0);

                    // A still-visible failed-save receipt cannot invent a
                    // missing, mismatched, blank or zero-count report disclosure.
                    state.undelete_report.as_mut().unwrap().drive_letter = "Z".into();
                    hidden(&build_scene(&state, width, 2400.0, None, None));
                    state.undelete_report.as_mut().unwrap().drive_letter = drive.clone();
                    let report = state.undelete_report.take().unwrap();
                    hidden(&build_scene(&state, width, 2400.0, None, None));
                    state.undelete_report = Some(report);
                    state
                        .undelete_report
                        .as_mut()
                        .unwrap()
                        .scope_note_ar
                        .clear();
                    let count_only = build_scene(&state, width, 2400.0, None, None);
                    assert!(text_rect(&count_only, SCOPE).is_none());
                    assert!(text_rect(&count_only, UNAVAILABLE).is_some());
                    state.undelete_report.as_mut().unwrap().scope_note_ar = SCOPE.into();
                    state.undelete_report.as_mut().unwrap().unrecoverable_count = 0;
                    let scope_only = build_scene(&state, width, 2400.0, None, None);
                    assert!(text_rect(&scope_only, SCOPE).is_some());
                    assert!(text_rect(&scope_only, UNAVAILABLE).is_none());
                    state.undelete_report.as_mut().unwrap().unrecoverable_count = 9;
                    state.undelete_subtab = UndeleteSubTab::Protection;
                    hidden(&build_scene(&state, width, 2400.0, None, None));
                    state.undelete_subtab = UndeleteSubTab::Recovery;

                    state.note_undelete_enqueue(
                        UndeleteActivity::Scan {
                            source_drive: drive.clone(),
                        },
                        false,
                    );
                    assert!(state.visible_recovery_save_details().is_none());
                    hidden(&build_scene(&state, width, 2400.0, None, None));
                    state.note_undelete_enqueue(
                        UndeleteActivity::Scan {
                            source_drive: drive,
                        },
                        true,
                    );
                    hidden(&build_scene(&state, width, 2400.0, None, None));
                    state.apply_event(WorkerEvent::UndeleteScanned(Err(
                        "synthetic new scan error".into(),
                    )));
                    assert!(state.scoped_undelete_report().is_none());
                    hidden(&build_scene(&state, width, 2400.0, None, None));
                }
            }
        }
    }

    #[test]
    fn recovery_scope_stays_hidden_for_pending_stale_or_error_reports() {
        for report in fat_name_consumer_fixture::residual_name_reports() {
            let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
            state.tab = ActiveTab::Undelete;
            state.undelete_subtab = UndeleteSubTab::Recovery;
            state.set_undelete_source_drive(report.drive_letter.clone());
            state.undelete_report = Some(report.clone());
            let hidden = |state: &AppState| {
                let scene = build_scene(state, 640.0, 1200.0, None, None);
                assert!(!scene.cmds.iter().any(|cmd| matches!(
                    cmd, DrawCmd::Text { text, .. } if text == &report.scope_note_ar
                )));
            };
            state.undelete_activity = Some(UndeleteActivity::Scan {
                source_drive: report.drive_letter.clone(),
            });
            hidden(&state);
            state.undelete_activity = Some(UndeleteActivity::Save {
                destination: PathBuf::from(r"G:\Synthetic"),
                selected_source_letter: None,
            });
            hidden(&state);
            state.undelete_activity = None;
            state.undelete_source_drive = "Z".into();
            hidden(&state);
            state.undelete_source_drive = report.drive_letter.clone();
            state.undelete_status = Some(StatusBanner {
                tone: StatusTone::Error,
                text: "synthetic unavailable".into(),
            });
            hidden(&state);
        }
    }

    #[test]
    fn recovery_scan_error_shows_wrapped_full_detail_without_any_review() {
        use crate::state::WorkerEvent;
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        let report = fat_name_consumer_fixture::residual_name_reports()[0].clone();
        state.set_undelete_source_drive(report.drive_letter.clone());
        state.undelete_report = Some(report.clone());
        state.toggle_visible_undelete_entries();
        let detail =
            "الكلاستر الأول من الدليل الجذري غير موجود بالكامل في الجزء المقروء؛ لم يُفحص الدليل. "
                .repeat(3)
                .trim()
                .to_owned();
        state.undelete_activity = Some(UndeleteActivity::Scan {
            source_drive: report.drive_letter.clone(),
        });
        state.apply_event(WorkerEvent::UndeleteScanned(Err(detail.clone())));
        assert!(state.scoped_undelete_report().is_none());
        assert!(state.undelete_entries_to_recover().is_empty());
        let scene = build_scene(&state, 640.0, 1400.0, None, None);
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text == "نتائج الفحص مش متاحة."
        )));
        assert!(scene.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, rect, rtl: true, wrap: true, .. }
                if text == &path_display(&detail) && rect.h > 34.0
        )));
        assert!(!scene.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text == &report.scope_note_ar
        )));
        assert!(!scene.hits.iter().any(|hit| matches!(
            hit.action,
            UiAction::ToggleUndeleteSelect(_)
                | UiAction::ToggleUndeletePreview(_)
                | UiAction::ToggleUndeleteSelectAll
                | UiAction::RunUndeleteRecover
        )));
    }

    #[test]
    fn compact_recovery_empty_results_explain_why_without_offering_save() {
        use crate::state::WorkerEvent;

        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
        state.tab = ActiveTab::Undelete;
        state.selected_undelete_ids.clear();
        let fixture = state.undelete_report.take().expect("synthetic report");
        let image = fixture
            .files
            .iter()
            .find(|entry| entry.category == "Images")
            .unwrap()
            .clone();
        let empty = fadda_undelete::UndeleteScanReport {
            files: Vec::new(),
            recoverable_count: 0,
            partial_count: 0,
            unrecoverable_count: 0,
            ..fixture
        };
        let label_rect = |scene: &Scene, expected: &str| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: true,
                    ..
                } if text == expected => Some(*rect),
                _ => None,
            })
        };
        let check = |state: &mut AppState, message: &str| {
            state.set_current_scroll(0.0);
            let top = build_scene(state, 640.0, 460.0, None, None);
            let rect = label_rect(&top, message).unwrap_or_else(|| panic!("missing {message}"));
            state.set_current_scroll((rect.bottom() + 8.0 - top.height).clamp(0.0, top.max_scroll));
            let shown = build_scene(state, 640.0, 460.0, None, None);
            let caption = label_rect(&shown, message).unwrap();
            assert_eq!(shown.content_viewport.intersect(caption), Some(caption));
            assert!(!shown.hits.iter().any(|hit| matches!(
                hit.action,
                UiAction::ToggleUndeleteSelect(_)
                    | UiAction::ToggleUndeleteSelectAll
                    | UiAction::RunUndeleteRecover
            )));
        };

        check(&mut state, "اختار قرص واضغط «فحص سريع» لعرض النتائج.");

        state.undelete_report = Some(empty.clone());
        check(&mut state, "الفحص ده ما لقاش نتائج للعرض.");

        // The worker dropped the rejected row, so the report has only its count.
        state.undelete_report.as_mut().unwrap().unrecoverable_count = 1;
        check(&mut state, "الفحص لقى نتائج، بس مفيش عناصر متاحة للمراجعة.");
        state.undelete_filter = UndeleteCategoryFilter::Documents;
        check(&mut state, "الفحص لقى نتائج، بس مفيش عناصر متاحة للمراجعة.");

        state.undelete_report = Some(fadda_undelete::UndeleteScanReport {
            files: vec![image],
            recoverable_count: 1,
            ..empty.clone()
        });
        check(&mut state, "مفيش نتائج للتصنيف ده. جرّب «الكل».");

        state.undelete_filter = UndeleteCategoryFilter::All;
        state.undelete_report = Some(fadda_undelete::UndeleteScanReport {
            scan_source: ScanSource::DeepCarve,
            ..empty
        });
        check(&mut state, "مفيش نتائج معروضة. اكتمال الفحص مش مؤكّد.");

        let incomplete = "الفحص وقف قبل ما يخلّص.";
        state.undelete_activity = Some(UndeleteActivity::Scan {
            source_drive: state.undelete_source_drive.clone(),
        });
        state.apply_event(WorkerEvent::UndeleteScanned(Err(incomplete.into())));
        assert!(state.undelete_report.is_none());
        check(&mut state, "نتائج الفحص مش متاحة للعرض.");
        let scene = build_scene(&state, 640.0, 460.0, None, None);
        assert!(label_rect(&scene, incomplete).is_some());
    }

    #[test]
    fn undelete_recovery_steps_keep_review_and_save_distinct_on_compact_scenes() {
        fn text(scene: &Scene, value: &str, direction: bool) -> Option<Rect> {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text, rect, rtl, ..
                } if text == value && *rtl == direction => Some(*rect),
                _ => None,
            })
        }
        fn target(scene: &Scene, action: &UiAction) -> Rect {
            let rect = scene
                .hits
                .iter()
                .find(|hit| &hit.action == action)
                .unwrap_or_else(|| panic!("missing pointer target: {action:?}"))
                .rect;
            assert!(rect.x >= scene.content_viewport.x);
            assert!(rect.right() <= scene.content_viewport.right());
            rect
        }

        let warning = "٤. الحفظ بيقرأ من المصدر بس.\nلو وقف، ممكن تفضل نسخ ناقصة.";
        let mut state = AppState::demo_preview(r"G:\FaddaData".into(), true);
        state.tab = ActiveTab::Undelete;
        let report = state.undelete_report.take().unwrap();
        let chosen = UiAction::ToggleUndeleteSelect(report.files[0].id.clone());
        let pick = UiAction::PickUndeleteFolder;
        let save = UiAction::RunUndeleteRecover;
        for width in [640.0, 820.0] {
            state.set_current_scroll(0.0);
            state.undelete_report = None;
            state.selected_undelete_ids.clear();
            state.undelete_dest_dir = r"G:\Recovered".into();

            let home = build_scene(&state, width, 460.0, None, None);
            assert!(text(&home, "١. افحص القرص للقراءة فقط", true).is_some());
            assert!(!home.hits.iter().any(|hit| hit.action == pick));
            assert!(!home.hits.iter().any(|hit| hit.action == save));
            let quick = target(&home, &UiAction::RunUndeleteQuick);
            let deep = target(&home, &UiAction::RunUndeleteDeep);
            assert!(quick.intersect(deep).is_none());

            state.undelete_report = Some(report.clone());
            let review = build_scene(&state, width, 720.0, None, None);
            let choose = text(&review, "٢. اختار من نتائج الفحص", true).unwrap();
            let dest = text(&review, "٣. اختار مجلد على قرص تاني", true).unwrap();
            let path = text(&review, r"G:\Recovered", false).unwrap();
            let picker = target(&review, &pick);
            assert!(choose.bottom() < dest.y && dest.bottom() < picker.y);
            assert!(picker.right() < path.x && path.right() <= review.content_viewport.right());
            assert!(!review.hits.iter().any(|hit| hit.action == save));
            assert!(text(&review, warning, true).is_none());
            assert!(text(&review, "استرجاع محتمل", true).is_some());

            let row = target(&review, &chosen);
            let name = text(&review, &report.files[0].name, false).unwrap();
            let preview = target(
                &review,
                &UiAction::ToggleUndeletePreview(report.files[0].id.clone()),
            );
            assert_eq!(row.intersect(name), Some(name));
            assert!(name.x > preview.right());
            assert!(name.right() <= row.right() - 36.0);

            state.toggle_undelete_entry(report.files[0].id.clone());
            let actionable = build_scene(&state, width, 720.0, None, None);
            let save_rect = target(&actionable, &save);
            let notice = text(&actionable, warning, true).expect("visible pre-save warning");
            assert!(save_rect.right() < notice.x);
            assert_eq!(save_rect.y, notice.y);
            assert!(notice.right() <= actionable.content_viewport.right());
            assert!(actionable.cmds.iter().any(|cmd| matches!(
                cmd, DrawCmd::Text { text, wrap: true, .. } if text == warning
            )));
            assert!(text(&actionable, "حفظ (1)", true).is_some());
            assert!(save_rect.y > picker.bottom());
            let compact = build_scene(&state, width, 460.0, None, None);
            let scroll = (save_rect.bottom() - compact.content_viewport.bottom() + 8.0)
                .clamp(0.0, compact.max_scroll);
            state.set_current_scroll(scroll);
            let revealed = build_scene(&state, width, 460.0, None, None);
            let save_rect = target(&revealed, &save);
            assert_eq!(
                revealed.hit_test(
                    save_rect.x + save_rect.w / 2.0,
                    save_rect.y + save_rect.h / 2.0
                ),
                Some(&save)
            );

            state.undelete_dest_dir = r"C:\BadSameDrive".into();
            let blocked = build_scene(&state, width, 460.0, None, None);
            assert!(blocked.hits.iter().any(|hit| hit.action == pick));
            assert!(!blocked.hits.iter().any(|hit| hit.action == save));
            assert_eq!(state.undelete_entries_to_recover().len(), 1);
        }
    }

    #[test]
    fn compact_completed_recovery_keeps_warning_separate_from_details() {
        use crate::state::WorkerEvent;

        let mut state = AppState::new(r"G:\FaddaData".into(), false, false, true);
        state.tab = ActiveTab::Undelete;
        state.undelete_dest_dir = r"D:\Edited".into();
        let summary = "تعذّر حفظ 1 ملف.\nاتحفظت 2 نسخة مستخرجة.\nمنها 1 جزئية أو غير مؤكدة.\nما اتقارنتش بالأصل.";
        let receive = |state: &mut AppState, destination: &str, error: &str| {
            state.undelete_activity = Some(UndeleteActivity::Save {
                destination: destination.into(),
                selected_source_letter: None,
            });
            state.apply_event(WorkerEvent::UndeleteRecovered {
                ok_cnt: 2,
                uncertain_cnt: 1,
                fail_cnt: 1,
                first_error: Some(error.into()),
                single_saved_name: None,
            });
            build_scene(state, 640.0, 460.0, None, None)
        };
        let run = |scene: &Scene, expected: &str, rtl: bool| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: actual,
                    wrap: true,
                    ..
                } if text == expected && *actual == rtl => Some(*rect),
                _ => None,
            })
        };
        let short = receive(&mut state, r"G:\Saved", "خطأ في الحفظ");
        let long_path = format!(r"G:\{}\آخر مجلد", "Quarterly reports\\".repeat(16));
        let long_error = "تعذّر حفظ إحدى النسخ في المجلد المحدد. ".repeat(12);
        let long = receive(&mut state, &long_path, &long_error);

        let summary_rect = run(&long, summary, true).expect("bounded warning");
        assert_eq!(Some(summary_rect), run(&short, summary, true));
        let error_rect = run(&long, &long_error, true).expect("persistent error detail");
        let path_rect = run(&long, &long_path, false).expect("frozen LTR destination");
        assert!(summary_rect.bottom() < error_rect.y);
        assert!(error_rect.bottom() < path_rect.y);
        assert!(run(&long, r"D:\Edited", false).is_none());

        state.undelete_status = Some(StatusBanner {
            tone: StatusTone::Info,
            text: "رسالة أحدث".into(),
        });
        let newer = build_scene(&state, 640.0, 460.0, None, None);
        assert!(run(&newer, &long_path, false).is_none());
        assert!(run(&newer, &long_error, true).is_none());
    }

    #[test]
    fn compact_pending_recovery_wraps_status_and_frozen_destination_separately() {
        const SUBMITTED: &str =
            r"G:\Recovered Documents\Quarterly Archives\ملفات المشروع\Archive exports\Final copies";
        let mut st = AppState::new(r"G:\FaddaData".into(), false, false, true);
        st.tab = ActiveTab::Undelete;
        st.undelete_dest_dir = r"D:\Edited".into();
        st.undelete_activity = Some(UndeleteActivity::Save {
            destination: SUBMITTED.into(),
            selected_source_letter: None,
        });

        let scene = build_scene(&st, 640.0, 460.0, None, None);
        let run = |scene: &Scene, expected: &str, rtl: bool| {
            scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text {
                        text,
                        rect,
                        wrap: true,
                        rtl: actual,
                        ..
                    } if text == expected && *actual == rtl => Some(*rect),
                    _ => None,
                })
                .unwrap()
        };
        let path = run(&scene, SUBMITTED, false);
        st.set_current_scroll((path.bottom() + 8.0 - scene.height).clamp(0.0, scene.max_scroll));
        let shown = build_scene(&st, 640.0, 460.0, None, None);
        let label = run(&shown, "طلب حفظ الملفات المختارة قيد المعالجة", true);
        let path = run(&shown, SUBMITTED, false);
        assert!(label.bottom() < path.y && path.h >= 42.0);
        assert!(shown.content_viewport.contains(label.x, label.y));
        assert!(shown.content_viewport.contains(path.right(), path.bottom()));
        assert!(!shown
            .hits
            .iter()
            .any(|h| h.action == UiAction::RunUndeleteRecover));
        assert!(!shown.cmds.iter().any(|c| matches!(
            c, DrawCmd::Text { text, .. } if text == r"D:\Edited"
        )));
    }

    #[test]
    fn undelete_scene_names_the_pending_operation_and_freezes_its_scope() {
        let mut st = AppState::demo_preview(r"G:\FaddaData".into(), true);
        st.tab = ActiveTab::Undelete;
        st.undelete_source_drive = "C".into();
        st.undelete_dest_dir = r"D:\Changed".into();
        let draws = |scene: &Scene, needle: &str| {
            scene
                .cmds
                .iter()
                .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text.contains(needle)))
        };

        // Retain an old nonempty report in this fixture; the pending body
        // replaces its rows, so its count and selection toolbar must not render.
        assert!(st.visible_undelete_entries().next().is_some());
        st.undelete_activity = Some(UndeleteActivity::Scan {
            source_drive: "X".into(),
        });
        let scan = build_scene(&st, 1060.0, 720.0, None, None);
        assert!(draws(&scan, "طلب فحص القرص للقراءة فقط"));
        assert!(scan
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::Text { text, rtl: false, .. } if text == "X:"),));
        assert!(!draws(&scan, "طلب حفظ الملفات"));

        st.undelete_activity = Some(UndeleteActivity::Save {
            destination: PathBuf::from(r"G:\Submitted"),
            selected_source_letter: None,
        });
        let save = build_scene(&st, 1060.0, 720.0, None, None);
        assert!(draws(&save, "طلب حفظ الملفات المختارة"));
        assert!(!draws(&save, "طلب الحفظ قيد المعالجة"));
        assert!([&scan, &save].into_iter().all(|scene| {
            !draws(scene, "٣. اختار مجلد على قرص تاني")
                && !draws(scene, "اختيار مجلد…")
                && !draws(scene, r"D:\Changed")
                && !draws(scene, "٤. المعاينة مش حفظ. حدّد المتاح.")
                && !draws(scene, "٤. الحفظ بيقرأ من المصدر بس.")
        }));
        assert!(save.cmds.iter().any(
            |cmd| matches!(cmd, DrawCmd::Text { text, rtl: false, .. } if text == r"G:\Submitted"),
        ));
        assert!(!draws(&save, "طلب فحص القرص للقراءة فقط"));
        assert!(!save
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::RunUndeleteRecover));
        assert!([&scan, &save].into_iter().all(|scene| {
            !draws(scene, "للمراجعة:")
                && !draws(scene, "المعروض:")
                && !draws(scene, "حدد المعروض")
                && !draws(scene, "إلغاء التحديد")
                && !scene
                    .hits
                    .iter()
                    .any(|hit| hit.action == UiAction::ToggleUndeleteSelectAll)
        }));

        st.undelete_subtab = UndeleteSubTab::Protection;
        let protection = build_scene(&st, 1060.0, 720.0, None, None);
        assert!(!draws(&protection, "جارٍ التأمين"));
        assert!(!draws(&protection, "جارٍ النسخ"));
    }

    fn recovery_projection_probe(
        state: &AppState,
        width: f32,
        height: f32,
        legacy: bool,
    ) -> (Scene, (usize, usize), std::time::Duration) {
        use std::hint::black_box;
        use std::time::Instant;

        RECOVERY_PROJECTION_PROBE.with(|probe| {
            assert!(probe.replace(Some((legacy, 0, 0))).is_none());
        });
        let start = Instant::now();
        let scene = black_box(build_scene(black_box(state), width, height, None, None));
        let elapsed = start.elapsed();
        let (_, calls, rows) = RECOVERY_PROJECTION_PROBE
            .with(|probe| probe.replace(None))
            .unwrap();
        (scene, (calls, rows), elapsed)
    }

    fn assert_recovery_projection_scene_parity(before: &Scene, after: &Scene) {
        assert_eq!(before.cmds, after.cmds);
        assert_eq!(before.hits.len(), after.hits.len());
        for (old, new) in before.hits.iter().zip(&after.hits) {
            assert_eq!(old.rect, new.rect);
            assert_eq!(old.action, new.action);
        }
        assert_eq!(before.keyboard_targets.len(), after.keyboard_targets.len());
        for (old, new) in before.keyboard_targets.iter().zip(&after.keyboard_targets) {
            assert_eq!(old.rect, new.rect);
            assert_eq!(old.action, new.action);
        }
        // Includes geometry, content extent, scroll, all local evidence/preview
        // targets and all currently represented private Scene fields.
        assert_eq!(format!("{before:?}"), format!("{after:?}"));
    }

    #[test]
    fn recovery_pending_skips_projection_without_changing_any_scene_or_control() {
        let mut state = AppState::demo_preview("synthetic".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_source_drive = "C".into();
        state.undelete_filter = UndeleteCategoryFilter::All;
        let report = state.undelete_report.as_ref().unwrap().clone();
        let expected_rows = report.files.len();
        let selected = state.selected_undelete_ids.clone();
        let active_id = report.files[0].id.clone();
        for width in [640.0, 820.0] {
            for theme in [ThemeMode::Light, ThemeMode::Dark] {
                state.theme = theme;
                for scroll in [0.0, 420.0] {
                    state.set_current_scroll(scroll);
                    for scope in ["current", "mismatch", "absent"] {
                        state.undelete_report = if scope == "absent" {
                            None
                        } else {
                            let mut held = report.clone();
                            if scope == "mismatch" {
                                held.drive_letter = "Z".into();
                            }
                            Some(held)
                        };
                        let rows = if scope == "current" { expected_rows } else { 0 };
                        for activity in [
                            None,
                            Some(UndeleteActivity::Scan {
                                source_drive: "C".into(),
                            }),
                            Some(UndeleteActivity::Save {
                                destination: PathBuf::from(r"G:\Synthetic"),
                                selected_source_letter: None,
                            }),
                            Some(UndeleteActivity::DiskHealth),
                            Some(UndeleteActivity::VaultSnapshot),
                            Some(UndeleteActivity::ByteBackup {
                                source_drive: "C".into(),
                            }),
                        ] {
                            state.undelete_activity = activity;
                            // A stale card cannot make a pending report visible.
                            // Idle/current is a positive active-preview control.
                            state.undelete_preview_id = Some(active_id.clone());
                            let pending = matches!(
                                &state.undelete_activity,
                                Some(UndeleteActivity::Scan { .. })
                                    | Some(UndeleteActivity::Save { .. })
                            );
                            let (before, old_count, _) =
                                recovery_projection_probe(&state, width, 560.0, true);
                            let (after, new_count, _) =
                                recovery_projection_probe(&state, width, 560.0, false);
                            assert_eq!(old_count, (1, rows));
                            assert_eq!(new_count, if pending { (0, 0) } else { old_count });
                            assert_recovery_projection_scene_parity(&before, &after);
                            if pending {
                                assert!(after.recovery_preview_targets.is_empty());
                                assert!(after.recovery_preview_openers.is_empty());
                                assert!(after.recovery_preview_card.is_none());
                            }
                            assert_eq!(state.selected_undelete_ids, selected);
                            assert_eq!(
                                state.undelete_preview_id.as_deref(),
                                Some(active_id.as_str())
                            );
                        }
                    }
                }
            }
        }

        // Early non-Recovery branches and the route outside Undelete must not
        // invoke either old or optimized recovery projection.
        for route in [UndeleteSubTab::DiskHealth, UndeleteSubTab::Protection] {
            state.undelete_subtab = route;
            let (before, old_count, _) = recovery_projection_probe(&state, 640.0, 460.0, true);
            let (after, new_count, _) = recovery_projection_probe(&state, 640.0, 460.0, false);
            assert_eq!(old_count, (0, 0));
            assert_eq!(new_count, (0, 0));
            assert_recovery_projection_scene_parity(&before, &after);
        }
        state.tab = ActiveTab::Home;
        let (before, old_count, _) = recovery_projection_probe(&state, 640.0, 460.0, true);
        let (after, new_count, _) = recovery_projection_probe(&state, 640.0, 460.0, false);
        assert_eq!(old_count, (0, 0));
        assert_eq!(new_count, (0, 0));
        assert_recovery_projection_scene_parity(&before, &after);
    }

    #[test]
    fn recovery_pending_projection_paired_scene_build_samples() {
        const REPORT_ROWS: usize = 100_000;
        const WARMUP_PAIRS: usize = 5;
        const SAMPLES: usize = 41;

        let mut state = AppState::demo_preview("synthetic".into(), true);
        state.tab = ActiveTab::Undelete;
        state.undelete_subtab = UndeleteSubTab::Recovery;
        state.undelete_source_drive = "C".into();
        state.undelete_filter = UndeleteCategoryFilter::Images;
        state.set_current_scroll(250.0);
        let seed = state.undelete_report.as_ref().unwrap().files[0].clone();
        for (shape, expected_rows) in [("dense", UNDELETE_VISIBLE_CAP), ("sparse", 3), ("none", 0)]
        {
            let report = state.undelete_report.as_mut().unwrap();
            report.files = (0..REPORT_ROWS)
                .map(|i| {
                    let mut entry = seed.clone();
                    entry.id = format!("synthetic-{i:06}");
                    entry.category =
                        if shape == "dense" || (shape == "sparse" && i >= REPORT_ROWS - 3) {
                            "Images".into()
                        } else {
                            "Documents".into()
                        };
                    entry
                })
                .collect();
            for (operation, activity) in [
                (
                    "Scan",
                    UndeleteActivity::Scan {
                        source_drive: "C".into(),
                    },
                ),
                (
                    "Save",
                    UndeleteActivity::Save {
                        destination: PathBuf::from(r"G:\Synthetic"),
                        selected_source_letter: None,
                    },
                ),
            ] {
                state.undelete_activity = None;
                state.note_undelete_enqueue(activity, true);
                let (before, old_count, _) = recovery_projection_probe(&state, 640.0, 460.0, true);
                let (after, new_count, _) = recovery_projection_probe(&state, 640.0, 460.0, false);
                assert_eq!(old_count, (1, expected_rows));
                assert_eq!(new_count, (0, 0));
                assert_recovery_projection_scene_parity(&before, &after);

                let measure = |legacy| {
                    let (scene, count, elapsed) =
                        recovery_projection_probe(&state, 640.0, 460.0, legacy);
                    assert_eq!(count, if legacy { old_count } else { new_count });
                    std::hint::black_box(scene);
                    elapsed.as_nanos()
                };
                let mut baseline = Vec::with_capacity(SAMPLES);
                let mut optimized = Vec::with_capacity(SAMPLES);
                let mut paired_wins = 0;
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
                        paired_wins += usize::from(new < old);
                    }
                }
                baseline.sort_unstable();
                optimized.sort_unstable();
                // No timing threshold: preserve actual measured medians/wins
                // for review instead of making hosted-runner timing a flaky test.
                println!(
                    "PENDING_PROJECTION_METRIC operation={operation} shape={shape} report_rows={REPORT_ROWS} warmups={WARMUP_PAIRS} pairs={SAMPLES} legacy_calls={} legacy_rows={} optimized_calls={} optimized_rows={} legacy_median_ns={} optimized_median_ns={} paired_wins={paired_wins}",
                    old_count.0,
                    old_count.1,
                    new_count.0,
                    new_count.1,
                    baseline[SAMPLES / 2],
                    optimized[SAMPLES / 2],
                );
            }
        }
    }

    #[test]
    fn recovery_pending_report_exposes_only_frozen_operation_not_disabled_save_panel() {
        use crate::state::WorkerEvent;

        const EDITED: &str = r"D:\Edited";
        const SUBMITTED: &str = r"G:\Submitted";
        const PANEL: &str = "٣. اختار مجلد على قرص تاني";
        const GUIDE: &str = "٤. المعاينة مش حفظ. حدّد المتاح.";
        const SCAN: &str = "طلب فحص القرص للقراءة فقط قيد المعالجة";
        const SAVE: &str = "طلب حفظ الملفات المختارة قيد المعالجة";
        let draws = |scene: &Scene, expected: &str| {
            scene.cmds.iter().any(|cmd| {
                matches!(
                    cmd, DrawCmd::Text { text, .. } if text == expected
                )
            })
        };
        let no_save_hits = |scene: &Scene| {
            assert!(!scene.hits.iter().any(|hit| matches!(
                hit.action,
                UiAction::PickUndeleteFolder
                    | UiAction::QuickSetUndeleteDestDrive(_)
                    | UiAction::RunUndeleteRecover
            )));
            assert!(scene
                .keyboard_target(&UiAction::PickUndeleteFolder)
                .is_none());
            assert!(scene
                .keyboard_target(&UiAction::RunUndeleteRecover)
                .is_none());
        };
        let pending = |scene: &Scene, label: &str, has_report: bool| {
            assert!(draws(scene, label));
            for stale in [
                PANEL,
                "اختيار مجلد…",
                EDITED,
                GUIDE,
                "٤. الحفظ بيقرأ من المصدر بس.\nلو وقف، ممكن تفضل نسخ ناقصة.",
                "طلب الحفظ قيد المعالجة",
            ] {
                assert!(!draws(scene, stale));
            }
            no_save_hits(scene);
            assert_eq!(
                scene
                    .hits
                    .iter()
                    .filter(|hit| matches!(hit.action, UiAction::SetUndeleteFilter(_)))
                    .count(),
                if has_report {
                    UndeleteCategoryFilter::ALL.len()
                } else {
                    0
                }
            );
        };

        for width in [640.0, 820.0] {
            let scene = |state: &AppState| build_scene(state, width, 2400.0, None, None);
            let mut st = AppState::demo_preview("synthetic".into(), true);
            st.tab = ActiveTab::Undelete;
            st.undelete_subtab = UndeleteSubTab::Recovery;
            st.undelete_filter = UndeleteCategoryFilter::All;
            st.undelete_dest_dir = EDITED.into();
            let report = st.undelete_report.as_ref().unwrap().clone();
            let selected = st.selected_undelete_ids.clone();
            assert!(!selected.is_empty());
            let idle = scene(&st);
            assert!(draws(&idle, PANEL));
            assert!(draws(&idle, EDITED));
            assert!(idle
                .hits
                .iter()
                .any(|hit| hit.action == UiAction::PickUndeleteFolder));
            assert!(idle
                .hits
                .iter()
                .any(|hit| hit.action == UiAction::RunUndeleteRecover));

            // Prior scoped report stays held during the accepted typed scan.
            st.note_undelete_enqueue(
                UndeleteActivity::Scan {
                    source_drive: "C".into(),
                },
                true,
            );
            assert!(st.scoped_undelete_report().is_some());
            assert_eq!(st.selected_undelete_ids, selected);
            let scanning = scene(&st);
            pending(&scanning, SCAN, true);
            assert!(scanning.cmds.iter().any(|cmd| matches!(
                cmd, DrawCmd::Text { text, rtl: false, .. } if text == "C:"
            )));
            assert!(!draws(&scanning, SAVE));
            st.apply_event(WorkerEvent::UndeleteScanned(Ok(report)));
            let scanned = scene(&st);
            assert!(draws(&scanned, PANEL));
            assert!(draws(&scanned, EDITED));
            assert!(draws(&scanned, GUIDE));
            assert!(!draws(&scanned, SCAN));

            let id = st.visible_undelete_entries().next().unwrap().id.clone();
            st.toggle_undelete_entry(id);
            let selected = st.selected_undelete_ids.clone();
            st.note_undelete_enqueue(
                UndeleteActivity::Save {
                    destination: SUBMITTED.into(),
                    selected_source_letter: None,
                },
                true,
            );
            assert!(st.scoped_undelete_report().is_some());
            assert_eq!(st.selected_undelete_ids, selected);
            let saving = scene(&st);
            pending(&saving, SAVE, true);
            assert!(draws(&saving, SUBMITTED));
            assert!(!draws(&saving, SCAN));

            // Existing category changes can retire checked IDs, but do not
            // turn the pending typed request into an editable selection panel.
            st.set_undelete_filter(UndeleteCategoryFilter::Images);
            assert!(st.selected_undelete_ids.is_empty());
            assert!(matches!(
                st.undelete_activity.as_ref(),
                Some(UndeleteActivity::Save { destination, .. })
                    if destination.as_path() == Path::new(SUBMITTED)
            ));
            let changed = scene(&st);
            pending(&changed, SAVE, true);
            assert!(draws(&changed, SUBMITTED));
            assert_eq!(st.undelete_dest_dir, EDITED);

            st.apply_event(WorkerEvent::UndeleteRecovered {
                ok_cnt: 0,
                uncertain_cnt: 0,
                fail_cnt: 1,
                first_error: Some("synthetic save failure".into()),
                single_saved_name: None,
            });
            let failed = scene(&st);
            assert!(draws(&failed, PANEL));
            assert!(draws(&failed, EDITED));
            assert!(draws(&failed, GUIDE));
            assert!(!draws(&failed, SAVE));
            assert!(st.visible_recovery_save_details().is_some());

            // Other busy views retain their pre-existing disabled panel.
            st.undelete_activity = Some(UndeleteActivity::DiskHealth);
            let other = scene(&st);
            assert!(draws(&other, PANEL));
            assert!(draws(&other, EDITED));
            assert!(!draws(&other, SCAN) && !draws(&other, SAVE));
            no_save_hits(&other);

            st.undelete_activity = None;
            st.undelete_report = None;
            st.note_undelete_enqueue(
                UndeleteActivity::Scan {
                    source_drive: "C".into(),
                },
                true,
            );
            pending(&scene(&st), SCAN, false);
            st.undelete_activity = None;
            st.note_undelete_enqueue(
                UndeleteActivity::Save {
                    destination: SUBMITTED.into(),
                    selected_source_letter: None,
                },
                true,
            );
            let no_report = scene(&st);
            pending(&no_report, SAVE, false);
            assert!(draws(&no_report, SUBMITTED));
        }
    }

    #[test]
    fn recovery_picker_cancel_failure_and_accept_keep_save_validation_independent() {
        let mut st = AppState::demo_preview(r"G:\FaddaData".into(), true);
        st.tab = ActiveTab::Undelete;
        st.undelete_source_drive = "C".into();
        st.undelete_dest_dir = r"G:\Previous".into();
        let first = st.undelete_report.as_ref().unwrap().files[0].id.clone();
        st.selected_undelete_ids.clear();
        st.toggle_undelete_entry(first);
        let selected = st.selected_undelete_ids.clone();
        let ready = |st: &AppState| build_scene(st, 820.0, 960.0, None, None);
        let save = |scene: &Scene| {
            scene
                .hits
                .iter()
                .any(|h| h.action == UiAction::RunUndeleteRecover)
        };
        let text = |scene: &Scene, needle: &str, rtl: bool| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: reading,
                    ..
                } if text.contains(needle) && *reading == rtl => Some(*rect),
                _ => None,
            })
        };

        st.apply_undelete_picker_result(Ok(None));
        assert_eq!(st.undelete_dest_dir, r"G:\Previous");
        assert!(st.undelete_picker_notice.is_none());
        assert!(save(&ready(&st)));

        st.apply_undelete_picker_result(Err(std::io::ErrorKind::PermissionDenied));
        let denied = ready(&st);
        assert_eq!(st.undelete_dest_dir, r"G:\Previous");
        let note = text(&denied, "ويندوز منع الوصول. مجلد الحفظ ما اتغيّرش.", true).unwrap();
        let path = text(&denied, r"G:\Previous", false).unwrap();
        assert!(path.bottom() < note.y);
        assert!(
            save(&denied),
            "the previous valid path is still authorized for the same action"
        );
        assert_eq!(st.selected_undelete_ids, selected);

        st.undelete_dest_dir = r"C:\SameDrive".into();
        st.apply_undelete_picker_result(Err(std::io::ErrorKind::Other));
        let blocked = ready(&st);
        assert_eq!(st.undelete_dest_dir, r"C:\SameDrive");
        let failed = text(&blocked, "تعذّر اختيار المجلد. مجلد الحفظ ما اتغيّرش.", true).unwrap();
        let invalid = text(&blocked, "على نفس القرص", true).unwrap();
        assert!(failed.bottom() <= invalid.y);
        assert!(!save(&blocked));

        st.apply_undelete_picker_result(Ok(Some(PathBuf::from(r"H:\استرجاع"))));
        let accepted = ready(&st);
        assert_eq!(st.undelete_dest_dir, r"H:\استرجاع");
        assert!(st.undelete_picker_notice.is_none());
        assert!(text(&accepted, r"H:\استرجاع", false).is_some());
        assert!(text(&accepted, "ما اتغيّرش", true).is_none());
        assert!(save(&accepted));
        assert_eq!(st.selected_undelete_ids, selected);
        assert!(!st.undelete_busy(), "selection did not submit a save");
    }

    #[test]
    fn undelete_tab_exposes_native_folder_picker_and_disables_same_drive_recovery() {
        let mut st = AppState::demo_preview(r"G:\FaddaData".into(), true);
        st.tab = ActiveTab::Undelete;
        st.undelete_source_drive = "C".into();
        st.undelete_dest_dir = r"C:\BadSameDrive".into();
        let scene = build_scene(&st, 1060.0, 720.0, None, None);
        assert!(
            scene
                .hits
                .iter()
                .any(|h| h.action == UiAction::PickUndeleteFolder),
            "Native folder picker trigger must exist"
        );
        assert!(
            !scene
                .hits
                .iter()
                .any(|h| h.action == UiAction::RunUndeleteRecover),
            "Recovery button must be disabled when dest is on the same drive"
        );
    }

    fn epic_guidance_fixture_row(name: &str, path: &str, frn: u64) -> fadda_core::TreeNodeSummary {
        fadda_core::TreeNodeSummary {
            frn,
            parent_frn: 7,
            name: name.into(),
            full_path: PathBuf::from(path),
            size_bytes: 321,
            pct_of_drive: Some(0.25),
            file_count: 2,
            is_dir: true,
            mtime_secs: 0,
        }
    }

    fn epic_guidance_fixture_state(rows: Vec<fadda_core::TreeNodeSummary>) -> AppState {
        use crate::state::{archive_test_drive, WorkerEvent};
        use fadda_core::{DriveInventoryReport, FileCandidateCoverage};

        let mut state = AppState::demo_preview("synthetic".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Tree;
        state.apply_drives(vec![archive_test_drive("G")], false);
        state.cleaner_drive = "G".into();
        let inventory = DriveInventoryReport {
            drive_letter: "G".into(),
            file_candidate_coverage: FileCandidateCoverage::RecordedBounded {
                retained: rows.len(),
            },
            total_dirs: rows.len() as u64,
            total_files: 32,
            total_bytes: 1024,
            ..Default::default()
        };
        let items = vec![];
        let summary = crate::UiSummary::from_items(&items, 1, false, None, None, None);
        let scan_id = state.begin_clean_scan();
        state.apply_event(WorkerEvent::Analyzed {
            drive: "G".into(),
            scan_id,
            summary,
            items,
            inventory: Some(inventory),
            has_quarantine: false,
        });
        state.tree_stack = vec![
            (2, "Users".into()),
            (3, "qa-card".into()),
            (4, "AppData".into()),
            (5, "Local".into()),
            (6, "EpicGamesLauncher".into()),
            (7, "Saved".into()),
        ];
        state.tree_tracked_count = Some(rows.len());
        state.tree_nodes = rows;
        state
            .selected_smart_ids
            .insert("synthetic-observation".into());
        state
            .selected_safe_paths
            .insert(PathBuf::from(r"G:\qa-only-selection"));
        assert!(state.summary.is_some());
        state
    }

    #[test]
    fn epic_guidance_fresh_lexical_metadata_holdout() {
        let parent = (7, "sAvEd".into());
        // Six exact metadata twins, each with distinct hypothetical owner
        // context. Context is not observed or an input to the lexical card.
        let twins = [
            ("g", "qa-card-أ", "webcache", 1),
            ("H", "qa guide b", "WebCache", 1),
            ("J", "qa-card-三", "webcache_4147", 2),
            ("k", "qa-guide-04", "WEBCACHE_4147", 2),
            ("M", "qa-guide-٥", "webcache_4430", 4),
            ("n", "qa-card-six", "WebCache_4430", 4),
        ];
        let mut admitted = 0;
        for (i, (drive, profile, leaf, bit)) in twins.into_iter().enumerate() {
            let path =
                format!(r"{drive}:\uSeRs\{profile}\AppData\Local\EpicGamesLauncher\Saved\{leaf}");
            let row = epic_guidance_fixture_row(leaf, &path, i as u64 + 11);
            for hypothetical in ["legacy closed hypothetical", "Preview/retention unknown"] {
                assert!(!hypothetical.is_empty());
                assert_eq!(
                    epic_documented_tree_name_bit(&row, drive, Some(&parent)),
                    bit
                );
                admitted += 1;
            }
        }
        assert_eq!(admitted, 12);

        let base = epic_guidance_fixture_row(
            "webcache",
            r"G:\Users\qa-new\AppData\Local\EpicGamesLauncher\Saved\webcache",
            99,
        );
        let mut rejects = Vec::new();
        let mut file = base.clone();
        file.is_dir = false;
        rejects.push(("file-kind", file, "G", Some(parent.clone())));
        let mut no_id = base.clone();
        no_id.frn = 0;
        rejects.push(("unbound-id", no_id, "G", Some(parent.clone())));
        let mut wrong_parent = base.clone();
        wrong_parent.parent_frn = 8;
        rejects.push(("parent-mismatch", wrong_parent, "G", Some(parent.clone())));
        rejects.push((
            "wrong-parent-name",
            base.clone(),
            "G",
            Some((7, "qa".into())),
        ));
        let mut self_parent = base.clone();
        self_parent.frn = 7;
        rejects.push(("self-parent", self_parent, "G", Some(parent.clone())));
        rejects.push(("drive-mismatch", base.clone(), "H", Some(parent.clone())));
        let mut bad_name = base.clone();
        bad_name.name = "webcache_4430".into();
        rejects.push(("name-mismatch", bad_name, "G", Some(parent.clone())));
        let lexical = [
            (
                "unknown-version",
                "webcache_9898",
                r"G:\Users\qa-new\AppData\Local\EpicGamesLauncher\Saved\webcache_9898",
            ),
            (
                "extra-descendant",
                "webcache",
                r"G:\Users\qa-new\AppData\Local\EpicGamesLauncher\Saved\webcache_4147\webcache",
            ),
            (
                "ambiguous-profile",
                "webcache",
                r"G:\Users\NUL\AppData\Local\EpicGamesLauncher\Saved\webcache",
            ),
            (
                "unexpected-separator",
                "webcache",
                r"G:\Users\qa-new\AppData/Local\EpicGamesLauncher\Saved\webcache",
            ),
            (
                "wrong-locality",
                "webcache",
                r"G:\Users\qa-new\AppData\Roaming\EpicGamesLauncher\Saved\webcache",
            ),
        ];
        for (id, name, path) in lexical {
            rejects.push((
                id,
                epic_guidance_fixture_row(name, path, 99),
                "G",
                Some(parent.clone()),
            ));
        }
        assert_eq!(rejects.len(), 12);
        for (id, row, drive, parent) in rejects {
            assert_eq!(
                epic_documented_tree_name_bit(&row, drive, parent.as_ref()),
                0,
                "{id}"
            );
        }
        // Additional ambiguity controls, not independent corpus records.
        for path in [
            r"\\?\G:\Users\qa-new\AppData\Local\EpicGamesLauncher\Saved\webcache",
            r"\\qa-server\share\Users\qa-new\AppData\Local\EpicGamesLauncher\Saved\webcache",
            "G:\\Users\\qa\u{fffd}\\AppData\\Local\\EpicGamesLauncher\\Saved\\webcache",
            r"G:\Users\qa-new\AppData\Local\EpicGamesLauncher\Saved\webcache.",
            r"G:\Users\qa-new\AppData\Local\EpicGamesLauncher\Saved\webcache\",
        ] {
            let row = epic_guidance_fixture_row("webcache", path, 99);
            assert_eq!(epic_documented_tree_name_bit(&row, "G", Some(&parent)), 0);
        }
        assert_eq!(epic_documented_tree_name_bit(&base, "G", None), 0);
        assert_eq!(
            epic_documented_tree_name_bit(&base, "G", Some(&(0, "Saved".into()))),
            0
        );
    }

    fn epic_fixture_mask(state: &AppState) -> u8 {
        let unknown = state.file_candidates_require_full_analysis();
        let count = state
            .tree_nodes
            .iter()
            .filter(|row| row.is_dir || !unknown)
            .count()
            .min(120);
        epic_guidance_visible_name_mask(state, accepted_tree_projection(state), unknown, count)
    }

    #[test]
    fn epic_guidance_fresh_projection_scope_and_display_cap() {
        use crate::state::CleanupSelection;
        use fadda_core::FileCandidateCoverage;

        let root = epic_guidance_fixture_row(
            "webcache",
            r"G:\Users\qa-card\AppData\Local\EpicGamesLauncher\Saved\webcache",
            900,
        );
        let mut tested = 0;
        let state = epic_guidance_fixture_state(vec![root.clone()]);
        assert_eq!(epic_fixture_mask(&state), 1);
        tested += 1;
        let mut many = state.clone();
        let group = [
            epic_guidance_fixture_row(
                "webcache_4147",
                r"G:\Users\qa-card\AppData\Local\EpicGamesLauncher\Saved\webcache_4147",
                901,
            ),
            epic_guidance_fixture_row(
                "webcache_4430",
                r"G:\Users\qa-card\AppData\Local\EpicGamesLauncher\Saved\webcache_4430",
                902,
            ),
        ];
        many.tree_nodes.extend(group);
        many.tree_nodes.push(root.clone());
        assert_eq!(epic_fixture_mask(&many), 7);
        tested += 1;

        let mut capped = state.clone();
        capped.tree_nodes = (0..119)
            .map(|i| {
                epic_guidance_fixture_row(
                    "other",
                    &format!(r"G:\Users\qa-card\AppData\Local\EpicGamesLauncher\Saved\other-{i}"),
                    i + 10,
                )
            })
            .collect();
        capped.tree_nodes.push(root.clone());
        assert_eq!(epic_fixture_mask(&capped), 1);
        tested += 1;
        let mut file = epic_guidance_fixture_row(
            "qa-file",
            r"G:\Users\qa-card\AppData\Local\EpicGamesLauncher\Saved\qa-file",
            903,
        );
        file.is_dir = false;
        capped.tree_nodes.insert(0, file);
        assert_eq!(epic_fixture_mask(&capped), 0);
        tested += 1;
        capped.inventory.as_mut().unwrap().file_candidate_coverage =
            FileCandidateCoverage::RequiresFullAnalysis;
        assert_eq!(epic_fixture_mask(&capped), 1);
        tested += 1;

        let mut stale = state.clone();
        stale.completed_clean_scan = None;
        assert_eq!(epic_fixture_mask(&stale), 0);
        tested += 1;
        let mut busy = state.clone();
        busy.cleaner_busy = true;
        assert_eq!(epic_fixture_mask(&busy), 0);
        tested += 1;
        let mut loading = state.clone();
        loading.tree_loading = true;
        assert_eq!(epic_fixture_mask(&loading), 0);
        tested += 1;
        let mut pending = state.clone();
        pending.pending_clean = Some(CleanupSelection {
            scan_id: pending.clean_scan_id,
            drive: pending.cleaner_drive.clone(),
            paths: vec![],
            estimated_bytes: 0,
        });
        assert_eq!(epic_fixture_mask(&pending), 0);
        tested += 1;
        let mut wrong_route = state.clone();
        wrong_route.cleaner_subtab = CleanerSubTab::Smart;
        assert_eq!(epic_fixture_mask(&wrong_route), 0);
        tested += 1;
        wrong_route.cleaner_subtab = CleanerSubTab::Tree;
        wrong_route.tab = ActiveTab::Transfer;
        assert_eq!(epic_fixture_mask(&wrong_route), 0);
        let mut wrong_inventory = state.clone();
        wrong_inventory.inventory.as_mut().unwrap().drive_letter = "Z".into();
        assert_eq!(epic_fixture_mask(&wrong_inventory), 0);
        tested += 1;
        let mut no_drive = state.clone();
        no_drive.drives.clear();
        assert_eq!(epic_fixture_mask(&no_drive), 0);
        tested += 1;
        no_drive = state;
        no_drive.summary = None;
        assert_eq!(epic_fixture_mask(&no_drive), 0);
        assert_eq!(tested, 12);
    }

    fn epic_guidance_translate_draw_y(cmd: &mut DrawCmd, delta: f32) {
        match cmd {
            DrawCmd::FillRect { rect, .. }
            | DrawCmd::FillRoundedRect { rect, .. }
            | DrawCmd::StrokeRoundedRect { rect, .. }
            | DrawCmd::Icon { rect, .. }
            | DrawCmd::Text { rect, .. }
            | DrawCmd::PushClip(rect) => rect.y += delta,
            DrawCmd::FillCircle { cy, .. } => *cy += delta,
            DrawCmd::Line { y0, y1, .. } => {
                *y0 += delta;
                *y1 += delta;
            }
            DrawCmd::PopClip => {}
        }
    }

    #[test]
    fn epic_guidance_fresh_paired_tree_panel_geometry_and_actions() {
        let masks = [
            (0, None),
            (1, Some("webcache")),
            (3, Some("webcache, webcache_4147")),
            (7, Some("webcache, webcache_4147, webcache_4430")),
        ];
        let mut tested = 0;
        for (mask, expected_names) in masks {
            let mut rows = vec![epic_guidance_fixture_row(
                "ordinary",
                r"G:\Users\qa-card\AppData\Local\EpicGamesLauncher\Saved\ordinary",
                99,
            )];
            for (i, name) in EPIC_DOCUMENTED_NAMES.into_iter().enumerate() {
                if mask & (1 << i) != 0 {
                    rows.push(epic_guidance_fixture_row(
                        name,
                        &format!(r"G:\Users\qa-card\AppData\Local\EpicGamesLauncher\Saved\{name}"),
                        100 + i as u64,
                    ));
                }
            }
            let state = epic_guidance_fixture_state(rows.clone());
            let mut retired = state.clone();
            // Only retire the evidence epoch in the paired panel control.
            // Existing row drawing/hits are otherwise precisely the same.
            retired.completed_clean_scan = None;
            for client_w in [640.0_f32, 820.0, 1060.0] {
                let w = (client_w - SIDEBAR_WIDTH - CONTENT_PAD_X * 2.0)
                    .clamp(320.0, CONTENT_MAX_WIDTH);
                let p = Palette::for_theme(state.theme);
                let mut with = Builder::new(p, None, None);
                let mut without = Builder::new(p, None, None);
                let with_end = build_cleaner_tree_panel(&mut with, &state, 28.0, 12.0, w);
                let without_end = build_cleaner_tree_panel(&mut without, &retired, 28.0, 12.0, w);
                let mut normalized = with.cmds.clone();
                let title = with.cmds.iter().position(
                    |cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == EPIC_GUIDANCE_TITLE),
                );
                let mut card_rect = None;
                let delta = if let Some(expected_names) = expected_names {
                    let start = title.expect("one card title") - 2;
                    let DrawCmd::FillRoundedRect { rect, .. } = &with.cmds[start] else {
                        panic!("expected card");
                    };
                    let rect = *rect;
                    assert_eq!(rect.h, 156.0);
                    assert!(matches!(
                        with.cmds[start + 1],
                        DrawCmd::StrokeRoundedRect { .. }
                    ));
                    assert!(
                        matches!(&with.cmds[start + 3], DrawCmd::Text { text, rtl: false, .. } if text == expected_names)
                    );
                    assert!(
                        matches!(&with.cmds[start + 4], DrawCmd::Text { text, .. } if text == EPIC_GUIDANCE_LEGACY)
                    );
                    assert!(
                        matches!(&with.cmds[start + 5], DrawCmd::Text { text, .. } if text == EPIC_GUIDANCE_PREVIEW)
                    );
                    assert_eq!(with.cmds.iter().filter(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == EPIC_GUIDANCE_TITLE)).count(), 1);
                    normalized.drain(start..start + 6);
                    for cmd in &mut normalized[start..] {
                        epic_guidance_translate_draw_y(cmd, -168.0);
                    }
                    card_rect = Some(rect);
                    168.0
                } else {
                    assert!(title.is_none());
                    0.0
                };
                assert_eq!(with_end, without_end + delta);
                assert_eq!(normalized, without.cmds);
                for (current, original) in [
                    (&with.hits, &without.hits),
                    (&with.keyboard_targets, &without.keyboard_targets),
                ] {
                    assert_eq!(current.len(), original.len());
                    for (new, old) in current.iter().zip(original) {
                        assert_eq!(new.action, old.action);
                        let mut expected = old.rect;
                        if card_rect.is_some_and(|card| expected.y >= card.y) {
                            expected.y += delta;
                        }
                        assert_eq!(new.rect, expected);
                        assert!(card_rect.is_none_or(|card| card.intersect(new.rect).is_none()));
                    }
                }
                assert_eq!(with.tree_evidence_rows.len(), rows.len());
                assert!(without.tree_evidence_rows.is_empty());
                for (ordinal, (evidence, row)) in
                    with.tree_evidence_rows.iter().zip(&rows).enumerate()
                {
                    assert_eq!(evidence.key.ordinal, ordinal);
                    assert_eq!(evidence.key.frn, row.frn);
                    assert_eq!(evidence.key.parent_frn, row.parent_frn);
                    assert_eq!(evidence.key.name, row.name);
                    assert_eq!(evidence.key.path, row.full_path.as_os_str());
                    assert_eq!(evidence.key.is_dir, row.is_dir);
                    assert_eq!(evidence.key.scope.drive, state.cleaner_drive);
                    assert_eq!(evidence.key.scope.scan_id, state.clean_scan_id);
                    assert_eq!(
                        evidence.key.scope.projection_revision,
                        state.tree_projection_revision()
                    );
                    assert_eq!(evidence.key.scope.stack, state.tree_stack);
                    assert!(card_rect.is_none_or(|card| card.intersect(evidence.rect).is_none()));
                }
                assert_eq!(state.tree_nodes, rows);
                assert_eq!(state.selected_safe_paths, retired.selected_safe_paths);
                assert_eq!(state.selected_smart_ids, retired.selected_smart_ids);
                tested += 1;
            }
        }
        assert_eq!(tested, 12);

        // Outside the independently measured inner width, keep the exact old
        // panel rather than display any incomplete guidance.
        let state = epic_guidance_fixture_state(vec![epic_guidance_fixture_row(
            "webcache",
            r"G:\Users\qa-card\AppData\Local\EpicGamesLauncher\Saved\webcache",
            900,
        )]);
        let mut retired = state.clone();
        retired.completed_clean_scan = None;
        let p = Palette::for_theme(state.theme);
        let mut narrow = Builder::new(p, None, None);
        let mut baseline = Builder::new(p, None, None);
        assert_eq!(
            build_cleaner_tree_panel(&mut narrow, &state, 28.0, 12.0, 351.0),
            build_cleaner_tree_panel(&mut baseline, &retired, 28.0, 12.0, 351.0),
        );
        assert_eq!(narrow.cmds, baseline.cmds);
    }
}
