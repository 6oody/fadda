//! Declarative RTL Fluent layout & Direct2D display-list builder for Fadda.
//!
//! Pure cross-platform Rust: computes exact DIP geometry, colors, typography runs,
//! vector icons, and interactive hit-test regions so layout invariants are unit-tested
//! on both Linux and Windows before rendering with Direct2D + DirectWrite.

use crate::fast_overview::{OverviewEnd, VolumeResult, VolumeStatus};
use crate::profile_advisory::{AdvisoryError, ObservationRule};
use crate::state::{
    format_bytes_human, ActiveTab, AppState, AppSubTab, CleanerSubTab, HomeGoal, StatusBanner,
    StatusTone, ThemeMode, TransferSubTab, UndeleteActivity, UndeleteCategoryFilter,
    UndeleteSubTab, LAN_RECEIVE_PAUSED_AR,
};
use crate::transfer_text_flow::{
    appmove_folder_literal_proposal, appmove_literal_drive, appmove_literal_proposal,
    duplicate_result_matches_inputs, indexed_logical_share_display, measure_safety_flow,
    measure_text, ordered_path_display, MeasureRequest, SafetyAction, SafetyText, TextMeasurement,
    TextScale, TransferTextRole, TransferTextStyle,
};
use fadda_core::{SmartFileCategory, VerdictTier};
use fadda_mover::{AppSizeOrigin, AppUsageStatus, DetectedApp};
use fadda_undelete::{validate_recovery_destination, DiskHealthStatus, Recoverability, ScanSource};
use std::path::{Path, PathBuf};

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
    /// Prepared native text uses the padded outer rectangle. Only the opt-in
    /// measured Transfer scene may emit it; the baseline renderer has none.
    MeasuredTransferText {
        text: String,
        rect: Rect,
        style: TransferTextStyle,
        color: Color,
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

/// Enlarged rail scrolls independently of the existing content viewport.
#[derive(Debug, Clone)]
pub(crate) struct SidebarGeometry {
    pub(crate) viewport: Rect,
    pub(crate) scrollbar: Option<ScrollbarGeometry>,
    pub(crate) scroll_offset: f32,
    pub(crate) max_scroll: f32,
}

#[derive(Debug, Clone)]
struct AppMoveReviewBinding {
    index: usize,
    id: String,
    name: String,
    path: PathBuf,
    source_drive: String,
    target_drive: String,
    size_origin: AppSizeOrigin,
    size_bytes: u64,
    file_count: u64,
}

impl AppMoveReviewBinding {
    fn current(&self, state: &AppState, index: usize) -> bool {
        if self.index != index
            || state.tab != ActiveTab::AppMove
            || state.app_subtab != AppSubTab::Move
            || state.apps_busy
            || !state.apps_loaded
            || state.drives_busy
            || !state.drives_loaded
            || self.target_drive != state.appmove_target_drive
            || state
                .drives
                .iter()
                .filter(|d| d.letter.eq_ignore_ascii_case(&self.target_drive))
                .take(2)
                .count()
                != 1
        {
            return false;
        }
        let Some(app) = state.apps.get(index) else {
            return false;
        };
        app.id == self.id
            && app.name == self.name
            && app.install_path == self.path
            && app.drive_letter == self.source_drive
            && app
                .original_drive_letter
                .eq_ignore_ascii_case(&self.source_drive)
            && app.size_origin == self.size_origin
            && app.size_bytes == self.size_bytes
            && app.file_count == self.file_count
            && app.is_movable
            && !app.is_moved
            && !app.is_running
            && state
                .apps
                .iter()
                .filter(|a| a.id == self.id)
                .take(2)
                .count()
                == 1
            && state
                .apps
                .iter()
                .filter(|a| {
                    a.install_path
                        .to_str()
                        .zip(self.path.to_str())
                        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
                })
                .take(2)
                .count()
                == 1
            && appmove_literal_proposal(&self.name, &self.source_drive, &self.target_drive)
                .is_some()
    }
}

#[derive(Debug, Clone)]
pub struct Scene {
    pub width: f32,
    pub height: f32,
    pub content_viewport: Rect,
    advisory_controls: Option<Rect>,
    advisory_status_bottom: Option<f32>,
    advisory_status_top: Option<f32>,
    pub content_height: f32,
    pub max_scroll: f32,
    pub scroll_offset: f32,
    pub scrollbar: Option<ScrollbarGeometry>,
    pub(crate) sidebar: Option<SidebarGeometry>,
    pub cmds: Vec<DrawCmd>,
    pub hits: Vec<HitRegion>,
    keyboard_targets: Vec<HitRegion>,
    duplicate_entry: Option<Rect>,
    recovery_preview: Option<(String, Rect)>,
    appmove_review_bindings: Vec<AppMoveReviewBinding>,
    appmove_review_anchor: Option<(usize, Rect)>,
    #[cfg(any(windows, test))]
    selected_recovery_source: Option<String>,
}

impl Scene {
    pub fn keyboard_target(&self, action: &UiAction) -> Option<&HitRegion> {
        self.keyboard_targets.iter().find(|h| &h.action == action)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn keyboard_focus_overlay(
        &self,
        action: &UiAction,
        theme: ThemeMode,
    ) -> Option<DrawCmd> {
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
        let mut lower_edge = status_bottom.unwrap_or_else(|| controls.bottom());
        let view_top = self.content_viewport.y + 8.0;
        let view_bottom = self.content_viewport.bottom() - 8.0;
        let view_height = view_bottom - view_top;
        let mut upper_edge = controls.y;
        if status_bottom.is_some() && lower_edge - upper_edge > view_height {
            // Enlarged measured status and first result may be taller than
            // the viewport *with* its controls. Anchor the status rather
            // than pretend an impossible whole band can be shown at once.
            // If even status+first row is taller, start at status and allow
            // ordinary scrolling to read the remainder.
            if let Some(top) = self.advisory_status_top {
                upper_edge = top;
                lower_edge = lower_edge.min(top + view_height);
            }
        }
        let delta = if upper_edge < view_top {
            upper_edge - view_top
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
    pub(crate) fn reveal_keyboard_target(&self, action: &UiAction) -> Option<f32> {
        let target = self.keyboard_target(action)?.rect;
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
        let mut nav_y = self
            .keyboard_target(&UiAction::SetCleanerSubTab(CleanerSubTab::Duplicates))
            .map_or(card.y, |nav| nav.rect.y.min(card.y));
        let top = self.content_viewport.y + 8.0;
        let bottom = self.content_viewport.bottom() - 8.0;
        let mut lower = card.bottom();
        // The enlarged independent route can have a taller header. If
        // the whole nav/header band cannot fit, reveal the exact measured
        // chooser instead of pretending the oversized band is visible.
        if self.sidebar.is_some() && lower - nav_y > bottom - top {
            if let Some(pick) = self.keyboard_target(&UiAction::PickDuplicateFiles) {
                nav_y = pick.rect.y;
                lower = pick.rect.bottom();
            } else {
                nav_y = card.y;
                lower = lower.min(nav_y + (bottom - top));
            }
        }
        let delta = if nav_y < top {
            nav_y - top
        } else if lower > bottom {
            lower - bottom
        } else {
            0.0
        };
        Some((self.scroll_offset + delta).clamp(0.0, self.max_scroll))
    }

    /// Reveal the inline read-only evidence just opened for this exact ID.
    pub(crate) fn reveal_recovery_preview(&self, id: &str) -> Option<f32> {
        let (current, rect) = self.recovery_preview.as_ref()?;
        if current != id {
            return None;
        }
        let top = self.content_viewport.y + 8.0;
        Some((self.scroll_offset + rect.y - top).clamp(0.0, self.max_scroll))
    }

    /// A pointer index alone cannot bind an app identity after list replacement.
    pub(crate) fn appmove_review_matches(&self, state: &AppState, index: usize) -> bool {
        self.hits
            .iter()
            .any(|hit| hit.action == UiAction::RequestMoveApp(index))
            && self
                .appmove_review_bindings
                .iter()
                .any(|binding| binding.current(state, index))
    }

    pub(crate) fn reveal_appmove_review(&self, index: usize) -> Option<f32> {
        let (current, rect) = self.appmove_review_anchor.as_ref()?;
        if *current != index {
            return None;
        }
        Some(
            (self.scroll_offset + rect.y - self.content_viewport.y - 8.0)
                .clamp(0.0, self.max_scroll),
        )
    }

    /// Keyboard activation requires a current, enabled target fully inside the viewport.
    /// A repeated keydown must never activate a newly focused control.
    pub fn keyboard_activation(&self, focus: &UiAction, repeat: bool) -> Option<UiAction> {
        if repeat {
            return None;
        }
        let r = self.keyboard_target(focus)?.rect;
        let vp = self.content_viewport;
        if r.x < vp.x || r.y < vp.y || r.right() > vp.right() || r.bottom() > vp.bottom() {
            return None;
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
        (
            ActiveTab::Transfer,
            UiAction::SetTransferSubTab(
                sub @ (TransferSubTab::BackupRestore | TransferSubTab::LanTransfer),
            ),
        ) => state.transfer_subtab != *sub,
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
            | UiAction::SetCleanerSubTab(CleanerSubTab::Safe | CleanerSubTab::Duplicates)
            | UiAction::PickDuplicateFiles
            | UiAction::VerifyDuplicateFiles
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
            | UiAction::SetTransferSubTab(
                TransferSubTab::BackupRestore | TransferSubTab::LanTransfer
            )
            | UiAction::RefreshTransferHub
    )
}

struct TransferMeasure<'a> {
    scale: TextScale,
    allow_safety_actions: bool,
    measure: &'a mut dyn FnMut(MeasureRequest<'_>) -> Option<TextMeasurement>,
}

struct Builder<'a> {
    p: Palette,
    advisory_controls: Option<Rect>,
    advisory_status_bottom: Option<f32>,
    advisory_status_top: Option<f32>,
    hovered: Option<&'a UiAction>,
    pressed: Option<&'a UiAction>,
    clip_rect: Option<Rect>,
    cmds: Vec<DrawCmd>,
    hits: Vec<HitRegion>,
    keyboard_targets: Vec<HitRegion>,
    duplicate_entry: Option<Rect>,
    recovery_preview: Option<(String, Rect)>,
    appmove_review_bindings: Vec<AppMoveReviewBinding>,
    appmove_review_anchor: Option<(usize, Rect)>,
    transfer_measure: Option<TransferMeasure<'a>>,
    transfer_scope_ok: bool,
    home_scope_ok: bool,
    overview_scope_ok: bool,
    cleaner_scope_ok: bool,
    recovery_scope_ok: bool,
    appmove_scope_ok: bool,
}

impl<'a> Builder<'a> {
    fn new(p: Palette, hovered: Option<&'a UiAction>, pressed: Option<&'a UiAction>) -> Self {
        Self {
            p,
            advisory_controls: None,
            advisory_status_bottom: None,
            advisory_status_top: None,
            hovered,
            pressed,
            clip_rect: None,
            cmds: Vec::with_capacity(256),
            hits: Vec::with_capacity(48),
            keyboard_targets: Vec::new(),
            duplicate_entry: None,
            recovery_preview: None,
            appmove_review_bindings: Vec::new(),
            appmove_review_anchor: None,
            transfer_measure: None,
            transfer_scope_ok: true,
            home_scope_ok: true,
            overview_scope_ok: true,
            cleaner_scope_ok: true,
            recovery_scope_ok: true,
            appmove_scope_ok: true,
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

    /// Uses already-checked measuring geometry and records the exact text
    /// command for the paired native layout. Never turn an incomplete readout
    /// into an actionable hit.
    fn transfer_safety_card(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        rows: &[SafetyText<'_>],
        action: SafetyAction<'_>,
        fill: Color,
    ) -> f32 {
        self.transfer_measured_card(x, y, w, rows, Some(action), fill)
            .0
    }

    // Receipt/list readouts share the complete measured-text path, but never
    // publish an action. Callers can withhold a later restore on incomplete
    // receipt/list evidence rather than silently proceeding.
    fn transfer_readout_card(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        rows: &[SafetyText<'_>],
    ) -> (f32, bool) {
        self.transfer_measured_card(x, y, w, rows, None, self.p.card)
    }

    fn transfer_measured_card(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        rows: &[SafetyText<'_>],
        action: Option<SafetyAction<'_>>,
        fill: Color,
    ) -> (f32, bool) {
        let Some(ctx) = self.transfer_measure.as_mut() else {
            return (y, false);
        };
        let stale_rows;
        let scope_blocked = !self.transfer_scope_ok
            && action.is_some_and(|action| {
                matches!(
                    action.action,
                    UiAction::ConfirmArchiveTarget(_)
                        | UiAction::CreatePersonalBackup(_)
                        | UiAction::RestoreBackup(_, _)
                        | UiAction::RescueOfflineProfile(_)
                )
            });
        let (rows, action) = if (ctx.allow_safety_actions && !scope_blocked) || action.is_none() {
            (rows, action)
        } else {
            let mut with_notice = rows.to_vec();
            with_notice.push(SafetyText {
                role: TransferTextRole::Body,
                text: if scope_blocked {
                    "تعذّر عرض معلومات لازمة للعملية. العملية غير متاحة."
                } else {
                    "حجم النص لسه مش متأكدين منه. العملية غير متاحة مؤقتًا."
                },
            });
            stale_rows = with_notice;
            (
                stale_rows.as_slice(),
                action.map(|action| SafetyAction {
                    enabled: false,
                    ..action
                }),
            )
        };
        let measured =
            measure_safety_flow(rows, action, ctx.scale, w, |request| (ctx.measure)(request));
        let Ok(flow) = measured else {
            let blocked = Rect::new(x, y, w, 64.0);
            self.card(blocked);
            self.text(
                if action.is_some() {
                    "تعذّر عرض تفاصيل العملية. العملية غير متاحة."
                } else {
                    "تعذّر عرض التفاصيل كاملة. الإجراء المعتمد عليها غير متاح."
                },
                Rect::new(x + 14.0, y + 8.0, w - 28.0, 48.0),
                13.0,
                TextWeight::SemiBold,
                self.p.warning_fg,
                true,
                TextAlign::Right,
                VAlign::Top,
                true,
            );
            return (blocked.bottom() + 12.0, false);
        };
        let shifted = |rect: Rect| Rect::new(rect.x + x, rect.y + y, rect.w, rect.h);
        self.card(shifted(flow.card));
        for placed in &flow.text {
            let color = if matches!(
                placed.role,
                TransferTextRole::ArchivePrivacyWarning
                    | TransferTextRole::ArchiveFidelityNote
                    | TransferTextRole::RescueDestinationWarning
                    | TransferTextRole::RestoreNoReplacementWarning
                    | TransferTextRole::RestoreSpaceWarning
                    | TransferTextRole::RestoreReceiptUnread
                    | TransferTextRole::RestoreNotice
                    | TransferTextRole::TransferStatusNotice
            ) {
                self.p.warning_fg
            } else {
                self.p.ink
            };
            self.cmds.push(DrawCmd::MeasuredTransferText {
                text: placed.text.to_owned(),
                rect: shifted(placed.rect),
                style: placed.style,
                color,
            });
        }
        if let Some(placed) = &flow.action {
            let rect = shifted(placed.rect);
            let fully_visible = self
                .clip_rect
                .is_none_or(|clip| clip.intersect(rect) == Some(rect));
            let enabled = placed.enabled;
            let color = if !enabled {
                self.p.track
            } else if fully_visible
                && (self.is_hovered(placed.identity) || self.is_pressed(placed.identity))
            {
                self.p.accent_hover
            } else {
                fill
            };
            self.fill_rounded(rect, 9.0, color);
            self.cmds.push(DrawCmd::MeasuredTransferText {
                text: placed.label.text.to_owned(),
                rect: shifted(placed.label.rect),
                style: placed.label.style,
                color: if enabled { Color::WHITE } else { self.p.muted },
            });
            // Only a fully visible, already eligible existing action receives
            // a pointer target; never a readout or a partial/clipped button.
            if enabled && scoped_keyboard_action(placed.identity) {
                // Read-only navigation/refresh only, further retained by the
                // same first-screen allowlist as the default Scene. Full
                // rectangle supports scroll-to-focus; no new write key path.
                self.keyboard_targets.push(HitRegion {
                    rect,
                    action: placed.identity.clone(),
                });
            }
            if enabled && fully_visible {
                self.push_pointer_hit(rect, placed.identity.clone());
            }
        }
        (y + flow.card.h + 12.0, true)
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
    let scene = build_scene_at_scroll(state, width, height, hovered, pressed, scroll, 0.0, None);
    if matches!(state.tab, ActiveTab::Home | ActiveTab::Overview) && scroll > scene.max_scroll {
        // A scope change or resize can shrink the page. Render and hit-test from the
        // same clamped geometry immediately, even when the animation timer is idle.
        build_scene_at_scroll(
            state,
            width,
            height,
            hovered,
            pressed,
            scene.max_scroll,
            0.0,
            None,
        )
    } else {
        scene
    }
}

/// Explicit snapshot route; no operating-system setting is read here.
/// All normal 100% and unsupported-tab calls use the exact baseline scene.
pub fn build_transfer_scene_with_measurement<'a>(
    state: &AppState,
    width: f32,
    height: f32,
    hovered: Option<&'a UiAction>,
    pressed: Option<&'a UiAction>,
    scale: TextScale,
    measure: &'a mut dyn FnMut(MeasureRequest<'_>) -> Option<TextMeasurement>,
) -> Scene {
    build_transfer_scene_with_measurement_policy(
        state, width, height, hovered, pressed, scale, true, measure,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_transfer_scene_with_measurement_policy<'a>(
    state: &AppState,
    width: f32,
    height: f32,
    hovered: Option<&'a UiAction>,
    pressed: Option<&'a UiAction>,
    scale: TextScale,
    allow_safety_actions: bool,
    measure: &'a mut dyn FnMut(MeasureRequest<'_>) -> Option<TextMeasurement>,
) -> Scene {
    build_measured_scene_with_sidebar_policy(
        state,
        width,
        height,
        hovered,
        pressed,
        scale,
        allow_safety_actions,
        0.0,
        measure,
    )
}

/// Explicit enlarged snapshot for the measured shared rail. Home content is
/// intentionally unchanged; unreviewed application tabs still use the old scene.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_measured_scene_with_sidebar_policy<'a>(
    state: &AppState,
    width: f32,
    height: f32,
    hovered: Option<&'a UiAction>,
    pressed: Option<&'a UiAction>,
    scale: TextScale,
    allow_safety_actions: bool,
    sidebar_scroll: f32,
    measure: &'a mut dyn FnMut(MeasureRequest<'_>) -> Option<TextMeasurement>,
) -> Scene {
    if scale == TextScale::from_percent(100.0).unwrap()
        || !matches!(
            state.tab,
            ActiveTab::Transfer
                | ActiveTab::Home
                | ActiveTab::Overview
                | ActiveTab::Cleaner
                | ActiveTab::Undelete
                | ActiveTab::AppMove
                | ActiveTab::Settings
        )
    {
        return build_scene(state, width, height, hovered, pressed);
    }
    let scroll = state.current_scroll();
    let rail_scroll = if sidebar_scroll.is_finite() {
        sidebar_scroll.max(0.0)
    } else {
        0.0
    };
    let scene = build_scene_at_scroll(
        state,
        width,
        height,
        hovered,
        pressed,
        scroll,
        rail_scroll,
        Some(TransferMeasure {
            scale,
            allow_safety_actions,
            measure: &mut *measure,
        }),
    );
    let rail_max = scene.sidebar.as_ref().map_or(0.0, |rail| rail.max_scroll);
    if scroll > scene.max_scroll || rail_scroll > rail_max {
        build_scene_at_scroll(
            state,
            width,
            height,
            hovered,
            pressed,
            scroll.clamp(0.0, scene.max_scroll),
            rail_scroll.clamp(0.0, rail_max),
            Some(TransferMeasure {
                scale,
                allow_safety_actions,
                measure: &mut *measure,
            }),
        )
    } else {
        scene
    }
}

fn build_scene_at_scroll<'a>(
    state: &AppState,
    width: f32,
    height: f32,
    hovered: Option<&'a UiAction>,
    pressed: Option<&'a UiAction>,
    raw_scroll: f32,
    raw_sidebar_scroll: f32,
    transfer_measure: Option<TransferMeasure<'a>>,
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
    b.transfer_measure = transfer_measure;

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

    let sidebar = if b.transfer_measure.is_some() {
        Some(build_measured_sidebar(
            &mut b,
            state,
            sb_rect,
            shell,
            raw_sidebar_scroll,
        ))
    } else {
        build_sidebar(&mut b, state, sb_rect, shell);
        None
    };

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
        if b.transfer_measure.is_some() && state.tab == ActiveTab::Transfer {
            let (next, ok) = b.transfer_readout_card(
                col_x,
                y,
                col_w,
                &[SafetyText {
                    role: TransferTextRole::TransferStatusNotice,
                    text: &gb.text,
                }],
            );
            y = next;
            b.transfer_scope_ok &= ok;
        } else if b.transfer_measure.is_some() && state.tab == ActiveTab::Home {
            let (next, ok) = build_measured_home_status(&mut b, col_x, y, col_w, gb);
            y = next;
            b.home_scope_ok &= ok;
        } else if b.transfer_measure.is_some() && state.tab == ActiveTab::Overview {
            let (next, ok) = overview_status_card(&mut b, col_x, y, col_w, gb);
            y = next;
            b.overview_scope_ok &= ok;
        } else if b.transfer_measure.is_some() && state.tab == ActiveTab::Cleaner {
            let (next, ok) = cleaner_status_card(&mut b, col_x, y, col_w, gb);
            y = next;
            b.cleaner_scope_ok &= ok;
        } else if b.transfer_measure.is_some() && state.tab == ActiveTab::Undelete {
            let (next, ok) = recovery_status_card(&mut b, col_x, y, col_w, gb);
            y = next;
            b.recovery_scope_ok &= ok;
        } else if b.transfer_measure.is_some() && state.tab == ActiveTab::AppMove {
            let (next, ok) = appmove_status_card(&mut b, col_x, y, col_w, gb);
            y = next;
            b.appmove_scope_ok &= ok;
        } else if b.transfer_measure.is_some() && state.tab == ActiveTab::Settings {
            y = readout_status_card(&mut b, col_x, y, col_w, gb).0;
        } else {
            b.status_banner(Rect::new(col_x, y, col_w, 42.0), gb);
            y += 54.0;
        }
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
        advisory_status_top: b.advisory_status_top,
        content_height,
        max_scroll,
        scroll_offset: raw_scroll,
        scrollbar,
        sidebar,
        cmds: b.cmds,
        hits: b.hits,
        keyboard_targets: b.keyboard_targets,
        duplicate_entry: b.duplicate_entry,
        recovery_preview: b.recovery_preview,
        appmove_review_bindings: b.appmove_review_bindings,
        appmove_review_anchor: b.appmove_review_anchor,
        #[cfg(any(windows, test))]
        selected_recovery_source: (state.tab == ActiveTab::Undelete
            && state.undelete_subtab == UndeleteSubTab::Recovery)
            .then(|| state.undelete_source_drive.clone()),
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

/// Sidebar-only measured rows share the exact same DirectWrite preparation
/// path as Transfer. They do not acquire keyboard authority: baseline rail
/// navigation is pointer-only (the existing Ctrl+digit shortcuts are separate).
struct MeasuredSidebarRow<'a> {
    role: TransferTextRole,
    text: &'a str,
    icon: Option<(IconKind, Color)>,
    fill: Option<Color>,
    color: Color,
    active: bool,
    action: Option<UiAction>,
}

fn build_measured_sidebar_row(
    b: &mut Builder<'_>,
    p: Palette,
    viewport: Rect,
    x: f32,
    y: f32,
    w: f32,
    row: MeasuredSidebarRow<'_>,
) -> f32 {
    use TransferTextRole::*;
    let label_x = x + 10.0;
    let label_w = w - 20.0 - if row.icon.is_some() { 34.0 } else { 0.0 };
    let available = b
        .transfer_measure
        .as_ref()
        .is_some_and(|ctx| ctx.allow_safety_actions);
    let measure = |b: &mut Builder<'_>, role, text| {
        let ctx = b.transfer_measure.as_mut()?;
        let scale = ctx.scale;
        measure_text(
            SafetyText { role, text },
            scale,
            label_w,
            0.0,
            0.0,
            &mut |request| (ctx.measure)(request),
        )
        .ok()
        .map(|placed| (placed.style, placed.rect.h))
    };
    let Some((style, height)) = measure(b, row.role, row.text) else {
        let rect = Rect::new(x, y, w, 58.0);
        b.fill_rounded(rect, 8.0, p.card_alt);
        b.text(
            "تعذّر عرض النص. التحكم غير متاح.",
            Rect::new(x + 10.0, y + 8.0, w - 20.0, 42.0),
            12.0,
            TextWeight::SemiBold,
            p.warning_fg,
            true,
            TextAlign::Right,
            VAlign::Top,
            true,
        );
        return rect.bottom() + 6.0;
    };
    let marker_label = "التبويب الحالي";
    let active_marker = if row.active {
        let Some(marker) = measure(b, SidebarActiveMarker, marker_label) else {
            let rect = Rect::new(x, y, w, 58.0);
            b.fill_rounded(rect, 8.0, p.card_alt);
            b.text(
                "تعذّر عرض حالة التبويب. التحكم غير متاح.",
                Rect::new(x + 10.0, y + 8.0, w - 20.0, 42.0),
                12.0,
                TextWeight::SemiBold,
                p.warning_fg,
                true,
                TextAlign::Right,
                VAlign::Top,
                true,
            );
            return rect.bottom() + 6.0;
        };
        Some(marker)
    } else {
        None
    };
    let marker_height = active_marker.map_or(0.0, |(_, h)| h + 2.0);
    let row_h = (height + marker_height + 12.0).max(32.0);
    let rect = Rect::new(x, y, w, row_h);
    let enabled = available && row.action.is_some();
    let color = if row.action.is_some() && !enabled {
        p.muted
    } else {
        row.color
    };
    if let Some(fill) = row.fill {
        b.fill_rounded(
            rect,
            9.0,
            if row.action.is_some() && !enabled {
                p.track
            } else {
                fill
            },
        );
    }
    let label_y = y + (row_h - height - marker_height) / 2.0;
    b.cmds.push(DrawCmd::MeasuredTransferText {
        text: row.text.to_owned(),
        rect: Rect::new(label_x, label_y, label_w, height),
        style,
        color,
    });
    if let Some((style, marker_h)) = active_marker {
        b.cmds.push(DrawCmd::MeasuredTransferText {
            text: marker_label.to_owned(),
            rect: Rect::new(label_x, label_y + height + 2.0, label_w, marker_h),
            style,
            color,
        });
    }
    if let Some((kind, icon_color)) = row.icon {
        let icon_size = if row.role == SidebarBrand { 24.0 } else { 18.0 };
        b.cmds.push(DrawCmd::Icon {
            kind,
            rect: Rect::new(
                rect.right() - 12.0 - icon_size,
                y + (row_h - icon_size) / 2.0,
                icon_size,
                icon_size,
            ),
            color: if row.action.is_some() && !enabled {
                p.muted
            } else {
                icon_color
            },
        });
    }
    if enabled
        && rect.x >= viewport.x
        && rect.right() <= viewport.right()
        && rect.y >= viewport.y
        && rect.bottom() <= viewport.bottom()
    {
        // Never expose a sliver of a clipped, unread label as a button.
        b.push_pointer_hit(rect, row.action.unwrap());
    }
    rect.bottom() + 6.0
}

fn build_measured_sidebar(
    b: &mut Builder<'_>,
    state: &AppState,
    sb: Rect,
    p: Palette,
    scroll: f32,
) -> SidebarGeometry {
    use TransferTextRole::*;
    let viewport = sb;
    b.cmds.push(DrawCmd::PushClip(viewport));
    b.clip_rect = Some(viewport);
    // Reserve the left-hand rail scrollbar gutter; RTL label and icon order
    // remain the same regardless of the independent content pane scroll.
    let x = sb.x + 16.0;
    let w = sb.w - 28.0;
    let mut y = 12.0 - scroll;
    y = build_measured_sidebar_row(
        b,
        p,
        viewport,
        x,
        y,
        w,
        MeasuredSidebarRow {
            role: SidebarBrand,
            text: "فضّي",
            icon: Some((IconKind::BrandEmblem, p.ink)),
            fill: Some(p.card_alt),
            color: p.ink,
            active: false,
            action: None,
        },
    );
    y = build_measured_sidebar_row(
        b,
        p,
        viewport,
        x,
        y,
        w,
        MeasuredSidebarRow {
            role: SidebarSubtitle,
            text: "المساحة والملفات",
            icon: None,
            fill: None,
            color: p.muted,
            active: false,
            action: None,
        },
    );
    if !b
        .transfer_measure
        .as_ref()
        .is_some_and(|ctx| ctx.allow_safety_actions)
    {
        y = build_measured_sidebar_row(
            b,
            p,
            viewport,
            x,
            y,
            w,
            MeasuredSidebarRow {
                role: SidebarUnavailable,
                text: "حجم النص غير مؤكّد. التحكم في الشريط غير متاح مؤقتًا.",
                icon: None,
                fill: Some(p.warning_bg),
                color: p.warning_fg,
                active: false,
                action: None,
            },
        );
    }
    for tab in ActiveTab::ALL {
        let act = UiAction::SwitchTab(tab);
        let active = state.tab == tab;
        let icon = match tab {
            ActiveTab::Home => IconKind::BrandEmblem,
            ActiveTab::Cleaner => IconKind::Cleaner,
            ActiveTab::AppMove => IconKind::AppMove,
            ActiveTab::Transfer => IconKind::Folder,
            ActiveTab::Undelete => IconKind::Undelete,
            ActiveTab::Settings => IconKind::Settings,
            ActiveTab::Overview => IconKind::Folder,
        };
        let fill = if active {
            Some(p.nav_active)
        } else if b.is_hovered(&act) {
            Some(p.nav_hover)
        } else {
            None
        };
        y = build_measured_sidebar_row(
            b,
            p,
            viewport,
            x,
            y,
            w,
            MeasuredSidebarRow {
                role: if active { SidebarActiveNav } else { SidebarNav },
                text: tab.label_ar(),
                icon: Some((icon, if active { p.accent } else { p.muted })),
                fill,
                color: if active { p.accent } else { p.ink },
                active,
                action: Some(act),
            },
        );
    }
    b.cmds.push(DrawCmd::Line {
        x0: x,
        y0: y + 4.0,
        x1: x + w,
        y1: y + 4.0,
        width: 1.0,
        color: p.hairline,
    });
    y += 14.0;
    let (admin_text, icon, fill, color, action) = if state.tab == ActiveTab::Home {
        ("اختار المهمة الأول", None, p.card_alt, p.muted, None)
    } else if state.tab == ActiveTab::Overview {
        (
            "للقراءة فقط • بدون طلب صلاحيات",
            None,
            p.card_alt,
            p.muted,
            None,
        )
    } else if matches!(
        state.tab,
        ActiveTab::Undelete | ActiveTab::AppMove | ActiveTab::Settings
    ) {
        (
            "مراجعة فقط • لا طلب صلاحيات في عرض النص المكبّر",
            None,
            p.card_alt,
            p.muted,
            None,
        )
    } else if state.is_elevated {
        (
            "وضع المسؤول مفعّل",
            Some((IconKind::Shield, p.success_fg)),
            p.success_bg,
            p.success_fg,
            None,
        )
    } else {
        let action = UiAction::ElevateAdmin;
        let fill = if b.is_hovered(&action) {
            p.warning_bg
        } else {
            p.card_alt
        };
        (
            "تشغيل كمسؤول",
            Some((IconKind::Shield, p.warning_fg)),
            fill,
            p.warning_fg,
            Some(action),
        )
    };
    y = build_measured_sidebar_row(
        b,
        p,
        viewport,
        x,
        y,
        w,
        MeasuredSidebarRow {
            role: if action.is_some() {
                SidebarUtility
            } else {
                SidebarStatus
            },
            text: admin_text,
            icon,
            fill: Some(fill),
            color,
            active: false,
            action,
        },
    );
    let theme = UiAction::ToggleTheme;
    let theme_held = state.tab == ActiveTab::Settings
        || (state.tab == ActiveTab::Undelete && state.undelete_subtab != UndeleteSubTab::Recovery);
    let theme_fill = if b.is_hovered(&theme) && !theme_held {
        p.ghost_hover
    } else {
        p.ghost_bg
    };
    y = build_measured_sidebar_row(
        b,
        p,
        viewport,
        x,
        y,
        w,
        MeasuredSidebarRow {
            role: if theme_held {
                SidebarStatus
            } else {
                SidebarUtility
            },
            text: if theme_held {
                if state.theme.is_dark() {
                    "المظهر الحالي: داكن (للقراءة فقط)"
                } else {
                    "المظهر الحالي: فاتح (للقراءة فقط)"
                }
            } else if state.theme.is_dark() {
                "الوضع الفاتح"
            } else {
                "الوضع الداكن"
            },
            icon: Some((
                if state.theme.is_dark() != theme_held {
                    IconKind::Sun
                } else {
                    IconKind::Moon
                },
                p.muted,
            )),
            fill: Some(theme_fill),
            color: p.ink,
            active: false,
            action: (!theme_held).then_some(theme),
        },
    );
    y = build_measured_sidebar_row(
        b,
        p,
        viewport,
        x,
        y,
        w,
        MeasuredSidebarRow {
            role: SidebarVersion,
            text: concat!("v", env!("CARGO_PKG_VERSION")),
            icon: None,
            fill: None,
            color: p.muted,
            active: false,
            action: None,
        },
    );
    let extent = y + scroll + 12.0;
    let max_scroll = (extent - viewport.h).max(0.0);
    b.clip_rect = None;
    b.cmds.push(DrawCmd::PopClip);
    let scrollbar = if max_scroll > 1.0 {
        let track = Rect::new(sb.x + 4.0, 10.0, 7.0, (sb.h - 20.0).max(40.0));
        let thumb_h = (track.h * (viewport.h / extent).clamp(0.12, 1.0)).max(34.0);
        let thumb = Rect::new(
            track.x,
            track.y + (track.h - thumb_h) * scroll.clamp(0.0, max_scroll) / max_scroll,
            track.w,
            thumb_h,
        );
        b.fill_rounded(thumb, 3.5, p.scrollbar);
        Some(ScrollbarGeometry {
            track,
            thumb,
            max_scroll,
        })
    } else {
        None
    };
    SidebarGeometry {
        viewport,
        scrollbar,
        scroll_offset: scroll,
        max_scroll,
    }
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
    if b.transfer_measure.is_some() {
        return build_measured_home_tab(b, show_more, x, y, w);
    }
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

/// Home content uses the prior measured native layout bridge but has its
/// own roles: opening a Home goal remains navigation-only, never a worker action.
fn home_measure(
    b: &mut Builder<'_>,
    role: TransferTextRole,
    text: &str,
    width: f32,
) -> Option<(TransferTextStyle, f32)> {
    let ctx = b.transfer_measure.as_mut()?;
    let scale = ctx.scale;
    measure_text(
        SafetyText { role, text },
        scale,
        width,
        0.0,
        0.0,
        &mut |request| (ctx.measure)(request),
    )
    .ok()
    .map(|placed| (placed.style, placed.rect.h))
}

fn home_measured_run(
    b: &mut Builder<'_>,
    text: &str,
    rect: Rect,
    style: TransferTextStyle,
    color: Color,
) {
    b.cmds.push(DrawCmd::MeasuredTransferText {
        text: text.to_owned(),
        rect,
        style,
        color,
    });
}

fn home_unavailable(b: &mut Builder<'_>, x: f32, y: f32, w: f32) -> f32 {
    let p = b.p;
    let rect = Rect::new(x, y, w, 60.0);
    b.card(rect);
    b.text(
        "تعذّر عرض تفاصيل المهمة. الاختيار غير متاح.",
        Rect::new(x + 12.0, y + 8.0, w - 24.0, 44.0),
        13.0,
        TextWeight::SemiBold,
        p.warning_fg,
        true,
        TextAlign::Right,
        VAlign::Top,
        true,
    );
    rect.bottom() + 8.0
}

fn build_measured_home_status(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    status: &StatusBanner,
) -> (f32, bool) {
    let Some((style, height)) = home_measure(
        b,
        TransferTextRole::HomeStatusNotice,
        &status.text,
        w - 28.0,
    ) else {
        return (home_unavailable(b, x, y, w), false);
    };
    let rect = Rect::new(x, y, w, height + 12.0);
    let (bg, fg) = b.p.tone_colors(status.tone);
    b.fill_rounded(rect, 10.0, bg);
    b.stroke_rounded(rect, 10.0, 1.0, Color { a: 0.35, ..fg });
    home_measured_run(
        b,
        &status.text,
        Rect::new(x + 14.0, y + 6.0, w - 28.0, height),
        style,
        fg,
    );
    (rect.bottom() + 12.0, true)
}

fn home_heading(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    role: TransferTextRole,
    text: &str,
    color: Color,
) -> (f32, bool) {
    let Some((style, height)) = home_measure(b, role, text, w - 16.0) else {
        return (home_unavailable(b, x, y, w), false);
    };
    home_measured_run(
        b,
        text,
        Rect::new(x + 8.0, y, w - 16.0, height),
        style,
        color,
    );
    (y + height + 8.0, true)
}

fn home_action_hit(b: &mut Builder<'_>, rect: Rect, action: UiAction, enabled: bool) {
    if !enabled {
        return;
    }
    // Retain exact existing Home keyboard order, including off-screen rows;
    // only the fully revealed row may be clicked or activated.
    if scoped_keyboard_action(&action) {
        b.keyboard_targets.push(HitRegion {
            rect,
            action: action.clone(),
        });
    }
    let fully_visible = b.clip_rect.is_none_or(|clip| {
        rect.x >= clip.x
            && rect.y >= clip.y
            && rect.right() <= clip.right()
            && rect.bottom() <= clip.bottom()
    });
    if fully_visible {
        b.push_pointer_hit(rect, action);
    }
}

fn build_measured_home_row(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    item: HomeRow,
    enabled: bool,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let action = UiAction::OpenHomeGoal(item.goal);
    // Enlarged Product Keys route explicitly withholds reveal/export; don't
    // advertise those as available from this measured Home row.
    let detail = if item.goal == HomeGoal::ProductKeys {
        "راجع أسماء المنتجات. إظهار أو تصدير المفاتيح غير متاح في عرض النص المكبّر."
    } else {
        item.detail
    };
    let label_w = w - 75.0;
    let (Some((title_style, title_h)), Some((detail_style, detail_h))) = (
        home_measure(b, HomeTaskTitle, item.title, label_w),
        home_measure(b, HomeTaskDetail, detail, label_w),
    ) else {
        return home_unavailable(b, x, y, w);
    };
    let height = (title_h + detail_h + 18.0).max(58.0);
    let row = Rect::new(x, y, w, height);
    b.card(row);
    if enabled && (b.is_hovered(&action) || b.is_pressed(&action)) {
        b.fill_rounded(row, 10.0, p.ghost_hover);
    }
    let label_x = x + 32.0;
    home_measured_run(
        b,
        item.title,
        Rect::new(label_x, y + 8.0, label_w, title_h),
        title_style,
        if enabled { p.ink } else { p.muted },
    );
    home_measured_run(
        b,
        detail,
        Rect::new(label_x, y + 10.0 + title_h, label_w, detail_h),
        detail_style,
        p.muted,
    );
    b.cmds.push(DrawCmd::Icon {
        kind: item.icon,
        rect: Rect::new(row.right() - 32.0, y + (height - 19.0) / 2.0, 19.0, 19.0),
        color: p.muted,
    });
    b.cmds.push(DrawCmd::Icon {
        kind: IconKind::ChevronLeft,
        rect: Rect::new(x + 12.0, y + (height - 12.0) / 2.0, 12.0, 12.0),
        color: p.muted,
    });
    home_action_hit(b, row, action, enabled);
    row.bottom() + 6.0
}

fn build_measured_home_disclosure(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    show_more: bool,
    enabled: bool,
) -> (f32, bool) {
    use TransferTextRole::*;
    let p = b.p;
    let action = UiAction::ToggleHomeTasks;
    let title = "مهام تانية";
    let detail = "الملفات المتكررة، حالة الأقراص، والإعدادات.";
    let state_text = if show_more {
        "المهام الإضافية مفتوحة"
    } else {
        "المهام الإضافية مخفية"
    };
    let width = w - 50.0;
    let (
        Some((title_style, title_h)),
        Some((detail_style, detail_h)),
        Some((state_style, state_h)),
    ) = (
        home_measure(b, HomeDisclosureTitle, title, width),
        home_measure(b, HomeDisclosureDetail, detail, width),
        home_measure(b, HomeDisclosureState, state_text, width),
    )
    else {
        return (home_unavailable(b, x, y, w), false);
    };
    let height = title_h + detail_h + state_h + 20.0;
    let row = Rect::new(x, y, w, height);
    b.card(row);
    if enabled && (b.is_hovered(&action) || b.is_pressed(&action)) {
        b.fill_rounded(row, 10.0, p.ghost_hover);
    }
    let tx = x + 36.0;
    home_measured_run(
        b,
        title,
        Rect::new(tx, y + 8.0, width, title_h),
        title_style,
        if enabled { p.ink } else { p.muted },
    );
    home_measured_run(
        b,
        detail,
        Rect::new(tx, y + 10.0 + title_h, width, detail_h),
        detail_style,
        p.muted,
    );
    home_measured_run(
        b,
        state_text,
        Rect::new(tx, y + 12.0 + title_h + detail_h, width, state_h),
        state_style,
        p.muted,
    );
    b.cmds.push(DrawCmd::Icon {
        kind: if show_more {
            IconKind::ChevronDown
        } else {
            IconKind::ChevronLeft
        },
        rect: Rect::new(x + 13.0, y + (height - 13.0) / 2.0, 13.0, 13.0),
        color: p.muted,
    });
    home_action_hit(b, row, action, enabled);
    (row.bottom() + 8.0, true)
}

fn build_measured_home_tab(
    b: &mut Builder<'_>,
    show_more: bool,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let (next, title_ok) = home_heading(b, x, y, w, HomePageTitle, "اختار مهمة", p.ink);
    y = next;
    let (next, scope_ok) = home_heading(
        b,
        x,
        y,
        w,
        HomeScopeNotice,
        "افتح صفحة المهمة من غير ما تبدأها.",
        p.muted,
    );
    y = next + 4.0;
    let fresh = b
        .transfer_measure
        .as_ref()
        .is_some_and(|ctx| ctx.allow_safety_actions);
    let enabled = b.home_scope_ok && title_ok && scope_ok && fresh;
    if !fresh {
        let status = StatusBanner {
            tone: StatusTone::Warning,
            text: "حجم النص غير مؤكّد. اختيارات المهمة متوقفة مؤقتًا.".into(),
        };
        y = build_measured_home_status(b, x, y, w, &status).0;
    }
    for (heading, rows) in [
        ("المساحة والتنظيف", HOME_SPACE.as_slice()),
        ("استعادة ونقل الملفات", HOME_FILES.as_slice()),
    ] {
        let (next, ok) = home_heading(b, x, y, w, HomeGroupHeading, heading, p.accent);
        y = next;
        for &item in rows {
            y = build_measured_home_row(b, x, y, w, item, enabled && ok);
        }
        y += 6.0;
    }
    let (next, disclosure_ok) = build_measured_home_disclosure(b, x, y, w, show_more, enabled);
    y = next;
    if show_more {
        for item in HOME_MORE {
            y = build_measured_home_row(b, x, y, w, item, enabled && disclosure_ok);
        }
    }
    y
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
    if b.transfer_measure.is_some() {
        return build_measured_overview_tab(b, state, x, y, w);
    }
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

            let mut text = format!("{message}\nأقراص تأكد فحصها: {}", counts.confirmed);
            for (label, count) in [
                ("قيد الفحص", counts.scanning),
                ("في الانتظار", counts.waiting),
                ("بلا نتيجة مؤكدة", counts.unconfirmed),
                ("حروف مكررة", counts.duplicate_letters),
                ("حروف لم يتحدد نوعها", counts.unclassified_letters),
            ] {
                if count != 0 {
                    let _ = write!(text, " • {label}: {count}");
                }
            }
            (text, 60.0)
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

// Checked enlarged Overview content. The fast census and optional logical
// profile observation remain separate read-only workflows.
fn overview_measure(
    b: &mut Builder<'_>,
    role: TransferTextRole,
    text: &str,
    width: f32,
) -> Option<(TransferTextStyle, f32)> {
    let ctx = b.transfer_measure.as_mut()?;
    let scale = ctx.scale;
    measure_text(
        SafetyText { role, text },
        scale,
        width,
        0.0,
        0.0,
        &mut |request| (ctx.measure)(request),
    )
    .ok()
    .map(|placed| (placed.style, placed.rect.h))
}

fn overview_run(
    b: &mut Builder<'_>,
    text: &str,
    rect: Rect,
    style: TransferTextStyle,
    color: Color,
) {
    b.cmds.push(DrawCmd::MeasuredTransferText {
        text: text.to_owned(),
        rect,
        style,
        color,
    });
}

fn overview_unavailable(b: &mut Builder<'_>, x: f32, y: f32, w: f32) -> f32 {
    let p = b.p;
    let rect = Rect::new(x, y, w, 60.0);
    b.card(rect);
    b.text(
        "تعذّر عرض التفاصيل كاملة. التحكم المعتمد عليها غير متاح.",
        Rect::new(x + 12.0, y + 8.0, w - 24.0, 44.0),
        13.0,
        TextWeight::SemiBold,
        p.warning_fg,
        true,
        TextAlign::Right,
        VAlign::Top,
        true,
    );
    rect.bottom() + 10.0
}

fn overview_heading(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    role: TransferTextRole,
    text: &str,
    color: Color,
) -> (f32, bool) {
    let Some((style, height)) = overview_measure(b, role, text, w - 24.0) else {
        return (overview_unavailable(b, x, y, w), false);
    };
    overview_run(
        b,
        text,
        Rect::new(x + 12.0, y, w - 24.0, height),
        style,
        color,
    );
    (y + height + 8.0, true)
}

fn overview_status_card(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    status: &StatusBanner,
) -> (f32, bool) {
    let Some((style, height)) =
        overview_measure(b, TransferTextRole::OverviewStatus, &status.text, w - 28.0)
    else {
        return (overview_unavailable(b, x, y, w), false);
    };
    let rect = Rect::new(x, y, w, height + 12.0);
    let (bg, fg) = b.p.tone_colors(status.tone);
    b.fill_rounded(rect, 10.0, bg);
    b.stroke_rounded(rect, 10.0, 1.0, Color { a: 0.35, ..fg });
    overview_run(
        b,
        &status.text,
        Rect::new(x + 14.0, y + 6.0, w - 28.0, height),
        style,
        fg,
    );
    (rect.bottom() + 12.0, true)
}

#[allow(clippy::too_many_arguments)]
fn overview_action(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    action: UiAction,
    enabled: bool,
    accent: bool,
) -> (f32, Option<Rect>) {
    let p = b.p;
    let Some((style, height)) =
        overview_measure(b, TransferTextRole::OverviewAction, label, w - 24.0)
    else {
        return (overview_unavailable(b, x, y, w), None);
    };
    let rect = Rect::new(x, y, w, (height + 12.0).max(40.0));
    let fill = if !enabled {
        p.track
    } else if accent && (b.is_hovered(&action) || b.is_pressed(&action)) {
        p.accent_hover
    } else if accent {
        p.accent
    } else if b.is_hovered(&action) || b.is_pressed(&action) {
        p.ghost_hover
    } else {
        p.ghost_bg
    };
    b.fill_rounded(rect, 9.0, fill);
    if !accent {
        b.stroke_rounded(rect, 9.0, 1.0, p.border);
    }
    overview_run(
        b,
        label,
        Rect::new(x + 12.0, y + (rect.h - height) / 2.0, w - 24.0, height),
        style,
        if !enabled {
            p.muted
        } else if accent {
            Color::WHITE
        } else {
            p.ink
        },
    );
    // Same existing keyboard allowlist, complete pointer row only. No
    // new actions or keyboard authority are inferred from measurements.
    if enabled {
        if scoped_keyboard_action(&action) {
            b.keyboard_targets.push(HitRegion {
                rect,
                action: action.clone(),
            });
        }
        if b.clip_rect.is_none_or(|clip| {
            rect.x >= clip.x
                && rect.y >= clip.y
                && rect.right() <= clip.right()
                && rect.bottom() <= clip.bottom()
        }) {
            b.push_pointer_hit(rect, action);
        }
    }
    (rect.bottom() + 8.0, Some(rect))
}

fn overview_progress_banner(
    overview: &crate::fast_overview::OverviewState,
) -> Option<StatusBanner> {
    let counts = overview.progress_summary();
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
    let (tone, message) = progress?;
    let text = if let Some(counts) = counts {
        use std::fmt::Write;
        let mut text = format!("{message}\nأقراص تأكد فحصها: {}", counts.confirmed);
        for (label, count) in [
            ("قيد الفحص", counts.scanning),
            ("في الانتظار", counts.waiting),
            ("بلا نتيجة مؤكدة", counts.unconfirmed),
            ("حروف مكررة", counts.duplicate_letters),
            ("حروف لم يتحدد نوعها", counts.unclassified_letters),
        ] {
            if count != 0 {
                let _ = write!(text, " • {label}: {count}");
            }
        }
        text
    } else {
        message.into()
    };
    Some(StatusBanner { tone, text })
}

fn overview_volume_row(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    row: &crate::fast_overview::VolumeRow,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let letter = format!("{}:", char::from(row.letter));
    let label = row.label.as_deref().unwrap_or("قرص محلي");
    let (status, color) = match row.status {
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
    let body = w - 24.0;
    // A separately measured LTR drive identity; its RTL label/status are
    // not inferred from the letter or combined into a reordered paragraph.
    let letter_w = 88.0;
    let (
        Some((letter_style, letter_h)),
        Some((label_style, label_h)),
        Some((status_style, status_h)),
    ) = (
        overview_measure(b, OverviewLetter, &letter, letter_w),
        overview_measure(b, OverviewVolumeLabel, label, body),
        overview_measure(b, OverviewVolumeStatus, &status, body),
    )
    else {
        return overview_unavailable(b, x, y, w);
    };
    let height = letter_h + label_h + status_h + 32.0;
    let rect = Rect::new(x, y, w, height);
    b.card(rect);
    let badge = Rect::new(rect.right() - 12.0 - letter_w, y + 8.0, letter_w, letter_h);
    b.fill_rounded(badge, 7.0, p.accent_soft);
    overview_run(b, &letter, badge, letter_style, p.accent);
    overview_run(
        b,
        label,
        Rect::new(x + 12.0, badge.bottom() + 4.0, body, label_h),
        label_style,
        p.ink,
    );
    overview_run(
        b,
        &status,
        Rect::new(x + 12.0, badge.bottom() + 8.0 + label_h, body, status_h),
        status_style,
        color,
    );
    // No volume row is actionable.
    rect.bottom() + 8.0
}

fn build_measured_overview_tab(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let overview = &state.fast_overview;
    let (next, title_ok) = overview_heading(b, x, y, w, OverviewTitle, "نظرة على الأقراص", p.ink);
    y = next;
    let (next, paths_ok) = overview_heading(
        b,
        x,
        y,
        w,
        OverviewScope,
        "مساران منفصلان • للقراءة فقط",
        p.muted,
    );
    y = next;
    let (next,scope_ok)=overview_heading(b,x,y,w,OverviewScope,
        "فحص الأقراص المحلية الثابتة يعرض أسماء وهويات NTFS فقط. الأحجام والمساحة الفعلية وترشيحات الحذف غير متاحة.",p.muted);
    y = next;
    let fresh = b
        .transfer_measure
        .as_ref()
        .is_some_and(|ctx| ctx.allow_safety_actions);
    let common = b.overview_scope_ok && title_ok && paths_ok && fresh;
    if !fresh {
        let status = StatusBanner {
            tone: StatusTone::Warning,
            text: "حجم النص غير مؤكّد. بدء الفحص والمراجعة غير متاح مؤقتًا.".into(),
        };
        y = overview_status_card(b, x, y, w, &status).0;
    }
    let mut progress_ok = true;
    if let Some(status) = overview_progress_banner(overview) {
        let (next, ok) = overview_status_card(b, x, y, w, &status);
        y = next;
        progress_ok = ok;
    }
    let (label, enabled, action) = if overview.busy() {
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
    y = overview_action(
        b,
        x,
        y,
        w,
        label,
        action,
        enabled && common && scope_ok && progress_ok,
        true,
    )
    .0;
    for row in overview.rows() {
        y = overview_volume_row(b, x, y, w, row);
    }
    build_measured_profile_advisory(b, state, x, y + 10.0, w, common)
}

fn build_measured_profile_advisory(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
    common: bool,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let view = &state.profile_advisory;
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
    let (next, title_ok) = overview_heading(b, x, y, w, OverviewAdvisoryTitle, step, p.ink);
    y = next;
    let (next,scope_ok)=overview_heading(b,x,y,w,OverviewAdvisoryScope,
        "مراجعة اختيارية لحساب واحد داخل Users. هنراجع خصائص الملفات المؤقتة وكاش فايرفوكس فقط، من غير قراءة المحتوى أو الحذف.",p.muted);
    y = next;
    let mut path_ok = true;
    if let Some(path) = view.profile() {
        let displayed = path_display(&path.to_string_lossy());
        let (next, ok) = overview_heading(b, x, y, w, OverviewPath, &displayed, p.ink);
        y = next;
        path_ok = ok;
    }
    let enabled = common && title_ok && scope_ok && path_ok;
    let (next, pick_rect) = overview_action(
        b,
        x,
        y,
        w,
        "اختار مجلّد الحساب",
        UiAction::PickAdvisoryProfile,
        enabled && !view.busy(),
        false,
    );
    y = next;
    let (label, action_ok, action) = if view.busy() {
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
    let (next, run_rect) = overview_action(b, x, y, w, label, action, enabled && action_ok, true);
    y = next;
    if let (Some(pick), Some(run)) = (pick_rect, run_rect) {
        b.advisory_controls = Some(Rect::new(x, pick.y, w, run.bottom() - pick.y));
    }
    // Status/first result geometry is derived from complete measured rows.
    // For a taller-than-viewport group, the Scene reveal policy anchors the
    // status and leaves the remainder scrollable instead of claiming fit.
    if view.busy() {
        let message = if view.cancelling() {
            "جارٍ إيقاف مراجعة الحساب"
        } else {
            "جارٍ رصد خصائص الملفات في المجلّد المختار فقط"
        };
        b.advisory_status_top = Some(y);
        let (next, _) = overview_status_card(
            b,
            x,
            y,
            w,
            &StatusBanner {
                tone: StatusTone::Info,
                text: message.into(),
            },
        );
        b.advisory_status_bottom = Some(next - 12.0);
        return next;
    }
    match view.outcome() {
        Some(Err(error)) => {
            b.advisory_status_top = Some(y);
            let (next, _) = overview_status_card(
                b,
                x,
                y,
                w,
                &StatusBanner {
                    tone: if matches!(error, AdvisoryError::Cancelled) {
                        StatusTone::Info
                    } else {
                        StatusTone::Warning
                    },
                    text: error.label_ar().into(),
                },
            );
            b.advisory_status_bottom = Some(next - 12.0);
            y = next;
        }
        Some(Ok(report)) => {
            let headline = if report.items.is_empty() {
                "لم تُرصد ملاحظات ضمن الحدود دي".into()
            } else {
                format!("{} ملاحظة للعرض فقط", report.items.len())
            };
            b.advisory_status_top = Some(y);
            let summary=format!("{headline} • {} موضع غير مُقيّم • {:.2} ثانية\nالأحجام منطقية مرصودة، وليست مساحة قابلة للاسترجاع. المساحة المخصّصة على القرص غير مقاسة.",report.omitted,report.elapsed_ms as f64/1_000.0);
            let (next, _) = overview_status_card(
                b,
                x,
                y,
                w,
                &StatusBanner {
                    tone: StatusTone::Info,
                    text: summary,
                },
            );
            b.advisory_status_bottom = Some(next - 12.0);
            y = next;
            for (i, item) in report.items.iter().enumerate() {
                let reason = match item.rule {
                    ObservationRule::UserTemp => "أسماء ملفات مؤقتة في مجلّد Temp المعروف",
                    ObservationRule::FirefoxCache => "خصائص تتوافق مع كاش فايرفوكس المحلي",
                };
                let path = path_display(&item.relative);
                let count = format!("{} ملف • حجم منطقي مرصود:", item.files);
                let value = format_bytes_human(item.logical_bytes);
                let body = w - 24.0;
                let (
                    Some((reason_style, reason_h)),
                    Some((path_style, path_h)),
                    Some((count_style, count_h)),
                    Some((value_style, value_h)),
                ) = (
                    overview_measure(b, OverviewResultReason, reason, body),
                    overview_measure(b, OverviewPath, &path, body),
                    overview_measure(b, OverviewLogicalLabel, &count, body),
                    overview_measure(b, OverviewLogicalValue, &value, body),
                )
                else {
                    y = overview_unavailable(b, x, y, w);
                    if i == 0 {
                        b.advisory_status_bottom = Some(y - 10.0);
                    }
                    continue;
                };
                let height = reason_h + path_h + count_h + value_h + 32.0;
                let rect = Rect::new(x, y, w, height);
                b.card(rect);
                let tx = x + 12.0;
                let mut ty = y + 8.0;
                for (text, style, h, color) in [
                    (reason, reason_style, reason_h, p.ink),
                    (path.as_str(), path_style, path_h, p.muted),
                    (count.as_str(), count_style, count_h, p.ink),
                    (value.as_str(), value_style, value_h, p.ink),
                ] {
                    overview_run(b, text, Rect::new(tx, ty, body, h), style, color);
                    ty += h + 4.0;
                }
                // Observations are never selected or cleaned from this route.
                if i == 0 {
                    b.advisory_status_bottom = Some(rect.bottom());
                }
                y = rect.bottom() + 8.0;
            }
        }
        None => {}
    }
    y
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
    if b.transfer_measure.is_some() {
        return build_measured_cleaner_tab(b, state, x, y, w);
    }
    let p = b.p;
    y = build_page_header(
        b,
        x,
        y,
        w,
        "تنظيف القرص",
        "تحديد تلقائي لملفات الكاش والملفات المؤقتة الآمنة فقط — ملفاتك وبرامجك محمية",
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

    // 2. Hero action card
    let mut extra_notices: Vec<(StatusTone, String)> = Vec::new();
    if let Some(ref sum) = state.summary {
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
    let hero_h = 152.0 + confirm_h + notices_h;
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
                format!("جارٍ فحص القرص {}: بأمان...", state.cleaner_drive),
                "يتم التحقق من القواعد الآمنة وفهرس الملفات في الخلفية بدون تجميد الواجهة",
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
        if w <= 640.0 - SIDEBAR_WIDTH - CONTENT_PAD_X * 2.0 {
            // Keyboard reveal can scroll the selected drive row away. Reuse
            // the heading slot to name only the current target, not coverage.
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
        } else {
            b.text(
                "ملخص الفحص",
                heading,
                20.0,
                TextWeight::Bold,
                p.ink,
                true,
                TextAlign::Right,
                VAlign::Center,
                false,
            );
        }
        let sub_text = if state.analyzed_items.is_empty() {
            "ما ظهرش عناصر آمنة للحجر في النتائج دي.".into()
        } else {
            format!(
                "{} عنصر آمن للحجر • الحجم المنطقي: {}",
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
            "اضغط «فحص الآن» لاكتشاف الكاش والملفات المؤقتة الآمنة فقط — مع إمكانية الاسترجاع لمدة 30 يوماً",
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

    if !state.analyzed_items.is_empty()
        && state.pending_clean.is_none()
        && state.cleaner_subtab == CleanerSubTab::Safe
    {
        let clean_lbl = format!("مراجعة المختار ({})", state.selected_safe_paths.len());
        let clean_w = 186.0;
        bx -= 10.0 + clean_w;
        b.button(
            Rect::new(bx, hy, clean_w, 38.0),
            &clean_lbl,
            p.success_btn,
            Color::rgb(12, 102, 52),
            Color::WHITE,
            None,
            !state.cleaner_busy
                && state.completed_clean_scan.is_some()
                && !state.selected_safe_paths.is_empty(),
            UiAction::RequestConfirmClean,
        );
    }

    if state.can_undo {
        let undo_w = 156.0;
        bx -= 10.0 + undo_w;
        b.button(
            Rect::new(bx, hy, undo_w, 38.0),
            "استرجاع آخر تنظيف",
            p.ghost_bg,
            p.ghost_hover,
            p.ink,
            Some(p.border),
            !state.cleaner_busy,
            UiAction::RunUndo,
        );
    }

    hy += 50.0;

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
            !state.cleaner_busy,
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

    // 3. Explicit duplicate verification is available without running a disk scan.
    {
        let smart_count = state.inventory.as_ref().map(|i| i.smart_findings.len());
        let subbar = Rect::new(x, y, w, 46.0);
        b.card(subbar);
        let gap = 8.0;
        let tabs = CleanerSubTab::ALL.len() as f32;
        let btn_w = (w - 20.0 - gap * (tabs - 1.0)) / tabs;
        for (idx, sub) in CleanerSubTab::ALL.iter().enumerate() {
            // RTL right-to-left placement
            let bx = subbar.right() - 10.0 - (idx as f32 + 1.0) * btn_w - (idx as f32) * gap;
            let brect = Rect::new(bx, subbar.y + 6.0, btn_w, 34.0);
            let active = state.cleaner_subtab == *sub;
            let lbl = match sub {
                CleanerSubTab::Safe if state.summary.is_some() => {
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
                if active { p.accent } else { p.ghost_bg },
                if active {
                    p.accent_hover
                } else {
                    p.ghost_hover
                },
                if active { Color::WHITE } else { p.ink },
                if active { None } else { Some(p.border) },
                true,
                UiAction::SetCleanerSubTab(*sub),
            );
        }
        y += 58.0;
    }

    if state.cleaner_subtab == CleanerSubTab::Duplicates {
        return build_cleaner_duplicates_panel(b, state, x, y, w);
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
            format!("معاينة العناصر المختارة للحجر ({})", selection.paths.len())
        } else {
            format!(
                "العناصر الآمنة ({}) — اختر ما تريد مراجعته",
                state.analyzed_items.len()
            )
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
            format_bytes_human(total_safe),
            Rect::new(list_rect.x + 18.0, list_rect.y, 110.0, 42.0),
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

// Enlarged Cleaner pilot: measured Safe read/review flow. Final mutation
// authority is deliberately held until independently reviewed across every
// selected page. Other Cleaner tabs remain navigable but explicitly held.
fn cleaner_measure(
    b: &mut Builder<'_>,
    role: TransferTextRole,
    text: &str,
    width: f32,
) -> Option<(TransferTextStyle, f32)> {
    let ctx = b.transfer_measure.as_mut()?;
    let scale = ctx.scale;
    measure_text(
        SafetyText { role, text },
        scale,
        width,
        0.0,
        0.0,
        &mut |request| (ctx.measure)(request),
    )
    .ok()
    .filter(|placed| {
        !matches!(
            role,
            TransferTextRole::DuplicateTitle
                | TransferTextRole::DuplicateScope
                | TransferTextRole::DuplicateStatus
                | TransferTextRole::DuplicateInputOrdinal
                | TransferTextRole::DuplicatePath
                | TransferTextRole::DuplicateOrderedPath
                | TransferTextRole::DuplicateGroupTitle
                | TransferTextRole::DuplicateLogicalBytes
                | TransferTextRole::DuplicateAction
                | TransferTextRole::RecoveryPageTitle
                | TransferTextRole::RecoveryHeading
                | TransferTextRole::RecoveryScope
                | TransferTextRole::RecoveryStatus
                | TransferTextRole::RecoverySourceLetter
                | TransferTextRole::RecoveryName
                | TransferTextRole::RecoveryPath
                | TransferTextRole::RecoveryOrderedPath
                | TransferTextRole::RecoveryExactBytes
                | TransferTextRole::RecoveryEvidence
                | TransferTextRole::RecoverySampleLine
                | TransferTextRole::RecoveryAction
                | TransferTextRole::AppMovePageTitle
                | TransferTextRole::AppMoveHeading
                | TransferTextRole::AppMoveScope
                | TransferTextRole::AppMoveStatus
                | TransferTextRole::AppMoveName
                | TransferTextRole::AppMovePath
                | TransferTextRole::AppMoveOrderedPath
                | TransferTextRole::AppMoveDrive
                | TransferTextRole::AppMoveExactBytes
                | TransferTextRole::AppMoveEvidence
                | TransferTextRole::AppMoveAction
                | TransferTextRole::ReadoutTitle
                | TransferTextRole::ReadoutHeading
                | TransferTextRole::ReadoutNarrative
                | TransferTextRole::ReadoutStatus
                | TransferTextRole::ReadoutPath
                | TransferTextRole::ReadoutOrderedPath
                | TransferTextRole::ReadoutValue
                | TransferTextRole::ReadoutDrive
        ) || b.clip_rect.is_none_or(|clip| placed.rect.h <= clip.h)
    })
    .map(|placed| (placed.style, placed.rect.h))
}

fn cleaner_run(
    b: &mut Builder<'_>,
    text: &str,
    rect: Rect,
    style: TransferTextStyle,
    color: Color,
) {
    b.cmds.push(DrawCmd::MeasuredTransferText {
        text: text.to_owned(),
        rect,
        style,
        color,
    });
}

fn cleaner_unavailable(b: &mut Builder<'_>, x: f32, y: f32, w: f32) -> f32 {
    let p = b.p;
    let rect = Rect::new(x, y, w, 66.0);
    b.card(rect);
    b.text(
        "تعذّر عرض التفاصيل كاملة. الإجراء المعتمد عليها غير متاح.",
        Rect::new(x + 12.0, y + 8.0, w - 24.0, 50.0),
        13.0,
        TextWeight::SemiBold,
        p.warning_fg,
        true,
        TextAlign::Right,
        VAlign::Top,
        true,
    );
    rect.bottom() + 8.0
}

fn cleaner_heading(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    role: TransferTextRole,
    text: &str,
    color: Color,
) -> (f32, bool) {
    let Some((style, height)) = cleaner_measure(b, role, text, w - 24.0) else {
        return (cleaner_unavailable(b, x, y, w), false);
    };
    cleaner_run(
        b,
        text,
        Rect::new(x + 12.0, y, w - 24.0, height),
        style,
        color,
    );
    (y + height + 8.0, true)
}

fn cleaner_status_card(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    status: &StatusBanner,
) -> (f32, bool) {
    let Some((style, height)) =
        cleaner_measure(b, TransferTextRole::CleanerStatus, &status.text, w - 28.0)
    else {
        return (cleaner_unavailable(b, x, y, w), false);
    };
    let rect = Rect::new(x, y, w, height + 12.0);
    let (bg, fg) = b.p.tone_colors(status.tone);
    b.fill_rounded(rect, 10.0, bg);
    b.stroke_rounded(rect, 10.0, 1.0, Color { a: 0.35, ..fg });
    cleaner_run(
        b,
        &status.text,
        Rect::new(x + 14.0, y + 6.0, w - 28.0, height),
        style,
        fg,
    );
    (rect.bottom() + 12.0, true)
}

fn cleaner_action_hit(b: &mut Builder<'_>, rect: Rect, action: UiAction, enabled: bool) {
    if !enabled {
        return;
    }
    if scoped_keyboard_action(&action) {
        b.keyboard_targets.push(HitRegion {
            rect,
            action: action.clone(),
        });
    }
    if b.clip_rect.is_none_or(|clip| {
        rect.x >= clip.x
            && rect.y >= clip.y
            && rect.right() <= clip.right()
            && rect.bottom() <= clip.bottom()
    }) {
        // Already exactly fully contained; retain the checked geometry
        // rather than reconstructing a clipped rectangle at fractional
        // scroll offsets (which can introduce a floating rounding drift).
        b.hits.push(HitRegion { rect, action });
    }
}

#[allow(clippy::too_many_arguments)]
fn cleaner_action(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    action: UiAction,
    enabled: bool,
    accent: bool,
) -> (f32, bool) {
    let p = b.p;
    let Some((style, height)) =
        cleaner_measure(b, TransferTextRole::CleanerAction, label, w - 24.0)
    else {
        return (cleaner_unavailable(b, x, y, w), false);
    };
    let rect = Rect::new(x, y, w, (height + 12.0).max(40.0));
    if b.clip_rect
        .is_some_and(|clip| rect.h > clip.h || rect.w > clip.w)
    {
        return (cleaner_unavailable(b, x, y, w), false);
    }
    let fill = if !enabled {
        p.track
    } else if accent && (b.is_hovered(&action) || b.is_pressed(&action)) {
        p.accent_fill_hover
    } else if accent {
        p.accent_fill
    } else if b.is_hovered(&action) || b.is_pressed(&action) {
        p.ghost_hover
    } else {
        p.ghost_bg
    };
    b.fill_rounded(rect, 9.0, fill);
    if !accent {
        b.stroke_rounded(rect, 9.0, 1.0, p.border);
    }
    cleaner_run(
        b,
        label,
        Rect::new(x + 12.0, y + (rect.h - height) / 2.0, w - 24.0, height),
        style,
        if !enabled {
            p.muted
        } else if accent {
            Color::WHITE
        } else {
            p.ink
        },
    );
    cleaner_action_hit(b, rect, action, enabled);
    (rect.bottom() + 8.0, true)
}

/// Complete readouts in a single measured row. Never publish a row hit
/// with partly measured identity, status, selection or capacity.
fn cleaner_stacked_card(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    rows: &[(TransferTextRole, String, Color)],
    active: bool,
) -> (f32, Option<Rect>) {
    let p = b.p;
    let width = w - 24.0;
    let mut measured = Vec::with_capacity(rows.len());
    let mut total = 16.0;
    for (role, text, color) in rows {
        let Some((style, height)) = cleaner_measure(b, *role, text, width) else {
            return (cleaner_unavailable(b, x, y, w), None);
        };
        total += height + 4.0;
        measured.push((text, style, height, *color));
    }
    let rect = Rect::new(x, y, w, total);
    b.card(rect);
    if active {
        b.fill_rounded(rect, 10.0, p.accent_soft);
        b.stroke_rounded(rect, 10.0, 1.5, p.accent);
    }
    let mut ry = y + 8.0;
    for (text, style, height, color) in measured {
        cleaner_run(
            b,
            text,
            Rect::new(x + 12.0, ry, width, height),
            style,
            color,
        );
        ry += height + 4.0;
    }
    (rect.bottom() + 6.0, Some(rect))
}

fn cleaner_drive_rows(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
    enabled: bool,
) -> (f32, bool) {
    use TransferTextRole::*;
    let p = b.p;
    if state.drives.is_empty() {
        let status = if state.drives_busy {
            "جارٍ قراءة الأقراص المتصلة..."
        } else {
            "لم يتم اكتشاف أقراص — اضغط تحديث الأقراص"
        };
        return (
            cleaner_heading(b, x, y, w, CleanerStatus, status, p.muted).0,
            false,
        );
    }
    let mut current_drive_ok = false;
    for d in &state.drives {
        let active = state.cleaner_drive.eq_ignore_ascii_case(&d.letter);
        let mut rows = vec![
            (CleanerDriveLetter, format!("{}:", d.letter), p.accent),
            (
                CleanerDriveLabel,
                if d.label.trim().is_empty() {
                    "قرص بدون اسم".into()
                } else {
                    d.label.clone()
                },
                p.ink,
            ),
            (
                CleanerDriveType,
                format!("{} • {}", d.filesystem, d.drive_type),
                p.muted,
            ),
            (
                CleanerSelectionState,
                if active {
                    "القرص المختار".into()
                } else {
                    "اختيار القرص".into()
                },
                p.ink,
            ),
        ];
        if d.total_bytes > 0 {
            rows.push((
                CleanerStatus,
                "الاستخدام غير مقاس. المساحة الفارغة المبلّغ عنها للقرص:".into(),
                p.muted,
            ));
            rows.push((
                CleanerCapacityValue,
                format_bytes_human(d.free_bytes),
                p.ink,
            ));
        } else {
            rows.push((CleanerStatus, "السعة غير متاحة".into(), p.muted));
        }
        let (next, rect) = cleaner_stacked_card(b, x, y, w, &rows, active);
        y = next;
        if rect.is_some() {
            current_drive_ok |= active;
            // At 225% a complete drive readout card can approach the
            // viewport height. Its selection is a separate measured button
            // with the exact letter, so no cropped card is clickable and
            // the existing identity is still reachable by keyboard reveal.
            y = cleaner_action(
                b,
                x,
                y,
                w,
                &format!("اختيار القرص {}:", d.letter),
                UiAction::SelectCleanerDrive(d.letter.clone()),
                enabled,
                active,
            )
            .0;
        }
    }
    (y + 8.0, current_drive_ok)
}

fn cleaner_safe_item(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
    idx: usize,
    item: &fadda_core::AnalyzedItem,
    enabled: bool,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let preview = state.pending_clean.is_some();
    let expanded = preview || state.expanded_item_idx == Some(idx);
    let safe = item.tier == VerdictTier::Safe;
    let selected = safe && state.selected_safe_paths.contains(&item.path);
    let folder = item
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("اسم غير متاح");
    let primary = match item.owner_app.as_deref() {
        Some(owner) if !owner.is_empty() => format!("{owner} • {folder}"),
        _ => folder.to_owned(),
    };
    let status = if !safe {
        "غير متاح للاختيار في قائمة العناصر الآمنة"
    } else if preview {
        "ضمن المعاينة للحجر فقط"
    } else if selected {
        "العنصر مختار للمراجعة"
    } else {
        "العنصر غير مختار"
    };
    let mut rows = vec![
        (CleanerItemTitle, primary, p.ink),
        (CleanerItemReason, item.reason_ar.clone(), p.muted),
        (
            CleanerScope,
            format!("{} ملف • حجم منطقي مرصود:", item.file_count),
            p.muted,
        ),
        (
            CleanerLogicalValue,
            format_bytes_human(item.size_bytes),
            p.ink,
        ),
        (CleanerSelectionState, status.into(), p.ink),
    ];
    if expanded {
        rows.push((
            CleanerPath,
            path_display(&item.path.to_string_lossy()),
            p.muted,
        ));
    }
    let (next, rect) = cleaner_stacked_card(b, x, y, w, &rows, selected);
    y = next;
    if rect.is_none() {
        return y;
    }
    if !preview {
        y = cleaner_action(
            b,
            x,
            y,
            w,
            if expanded {
                "إخفاء المسار"
            } else {
                "إظهار المسار"
            },
            UiAction::ToggleExpandItem(idx),
            enabled,
            false,
        )
        .0;
        if safe {
            y = cleaner_action(
                b,
                x,
                y,
                w,
                if selected {
                    "إلغاء اختيار العنصر"
                } else {
                    "اختيار العنصر للمراجعة"
                },
                UiAction::ToggleSafeItem(idx),
                enabled && !state.cleaner_busy && state.completed_clean_scan.is_some(),
                true,
            )
            .0;
        }
    }
    y + 4.0
}

fn build_measured_cleaner_nav(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
    enabled: bool,
) -> f32 {
    for sub in CleanerSubTab::ALL {
        let active = state.cleaner_subtab == sub;
        let text = if active {
            format!("{} • التبويب الحالي", sub.label_ar())
        } else {
            sub.label_ar().to_owned()
        };
        y = cleaner_action(
            b,
            x,
            y,
            w,
            &text,
            UiAction::SetCleanerSubTab(sub),
            enabled,
            active,
        )
        .0;
    }
    y
}

fn build_measured_cleaner_tab(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let supported = state.cleaner_subtab == CleanerSubTab::Safe;
    let fresh = b
        .transfer_measure
        .as_ref()
        .is_some_and(|ctx| ctx.allow_safety_actions);
    let (next, title_ok) = cleaner_heading(b, x, y, w, CleanerPageTitle, "تنظيف القرص", p.ink);
    y = next;
    let (next, scope_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        CleanerScope,
        if supported {
            "مراجعة عناصر الكاش والملفات المؤقتة التي رشّحها الفحص للحجر. مفيش حذف تلقائي."
        } else if state.cleaner_subtab == CleanerSubTab::Duplicates {
            "التحقق من التكرار مستقل عن فحص القرص. البيانات الأساسية للملفات التي تختارها فقط. مفيش حذف تلقائي."
        } else {
            "استعراض نتائج المراجعة والملفات المفهرسة فقط. الحجر والحذف غير متاحين في عرض النص المكبّر هنا. مفيش حذف تلقائي."
        },
        p.muted,
    );
    y = next;
    let common = fresh && title_ok && scope_ok && b.cleaner_scope_ok;
    let preview = state.pending_clean.is_some();
    if !fresh {
        y = cleaner_status_card(
            b,
            x,
            y,
            w,
            &StatusBanner {
                tone: StatusTone::Warning,
                text: "حجم النص غير مؤكّد. إجراءات الفحص والاختيار غير متاحة مؤقتًا.".into(),
            },
        )
        .0;
    }
    if state.cleaner_subtab == CleanerSubTab::Duplicates {
        let mut enabled = common && !preview;
        if let Some(status) = &state.cleaner_status {
            let (next, ok) = cleaner_status_card(b, x, y, w, status);
            y = next;
            enabled &= ok;
        }
        y = build_measured_cleaner_nav(b, state, x, y, w, common && !preview);
        return build_measured_duplicate_review(b, state, x, y, w, enabled);
    }
    y = cleaner_action(
        b,
        x,
        y,
        w,
        "تحديث الأقراص",
        UiAction::RefreshDrives,
        common && supported && !state.drives_busy && !preview,
        false,
    )
    .0;
    let (next, drive_ok) = cleaner_drive_rows(
        b,
        state,
        x,
        y,
        w,
        common && supported && !state.cleaner_busy && !preview,
    );
    y = next;
    if !drive_ok {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            CleanerStatus,
            "القرص المختار مش مؤكّد في قائمة الأقراص المعروضة.",
            p.warning_fg,
        )
        .0;
    }
    let mut summary_ok = true;
    if state.cleaner_busy {
        let (heading, detail) = if let Some(drive) = state.pending_clean_scan_drive() {
            (
                format!("في انتظار نتيجة فحص القرص {drive}:"),
                "النتائج الجديدة لسه مش جاهزة.",
            )
        } else {
            (
                format!("عملية في الخلفية للقرص {}:", state.cleaner_drive),
                "انتظر نتيجة الطلب قبل مراجعة العناصر.",
            )
        };
        let (next, ok) = cleaner_heading(b, x, y, w, CleanerCardTitle, &heading, p.ink);
        y = next;
        summary_ok &= ok;
        let (next, ok) = cleaner_heading(b, x, y, w, CleanerStatus, detail, p.muted);
        y = next;
        summary_ok &= ok;
    } else if let Some(sum) = &state.summary {
        let rows = [
            (
                CleanerCardTitle,
                format!("نتائج فحص القرص {}:", state.cleaner_drive),
                p.ink,
            ),
            (
                CleanerStatus,
                if sum.warm_path {
                    format!("{:.2} ث • تحديث الفحص", sum.elapsed_ms as f64 / 1000.0)
                } else {
                    format!("{:.2} ث • فحص جديد", sum.elapsed_ms as f64 / 1000.0)
                },
                p.muted,
            ),
            (
                CleanerScope,
                format!(
                    "{} عنصر مصنّف آمناً للحجر في الملخص • الحجم المنطقي المبلّغ عنه:",
                    sum.safe_count
                ),
                p.ink,
            ),
            (
                CleanerLogicalValue,
                format_bytes_human(sum.safe_bytes),
                p.ink,
            ),
            (
                CleanerStatus,
                "النتيجة الحالية لا تثبت تغطية كل الملفات، والحجم المنطقي مش مساحة مضمونة للاسترجاع."
                    .into(),
                p.muted,
            ),
        ];
        let (next, rect) = cleaner_stacked_card(b, x, y, w, &rows, false);
        y = next;
        summary_ok &= rect.is_some();
        if state.completed_clean_scan.is_none() {
            let (next, ok) = cleaner_heading(
                b,
                x,
                y,
                w,
                CleanerStatus,
                "النتيجة للعرض فقط؛ مفيش فحص مُسلّم مرتبط باختيارات الحجر.",
                p.muted,
            );
            y = next;
            summary_ok &= ok;
        }
        for (tone, notice) in [
            (
                StatusTone::Warning,
                sum.low_disk_notice_ar
                    .as_ref()
                    .map(|_| "المساحة منخفضة. الترشيحات للحجر فقط، من غير مسح نهائي.".to_owned()),
            ),
            (StatusTone::Info, sum.fallback_notice_ar.clone()),
            (StatusTone::Info, sum.completeness_notice_ar.clone()),
        ] {
            if let Some(text) = notice {
                let (next, ok) = cleaner_status_card(b, x, y, w, &StatusBanner { tone, text });
                y = next;
                summary_ok &= ok;
            }
        }
    } else {
        let (next, ok) = cleaner_heading(
            b,
            x,
            y,
            w,
            CleanerCardTitle,
            &format!("جاهز لمراجعة القرص {}:", state.cleaner_drive),
            p.ink,
        );
        y = next;
        summary_ok &= ok;
        let (next, ok) = cleaner_heading(
            b,
            x,
            y,
            w,
            CleanerStatus,
            "لسه مفيش نتيجة فحص معروضة.",
            p.muted,
        );
        y = next;
        summary_ok &= ok;
    }
    if let Some(status) = &state.cleaner_status {
        let (next, ok) = cleaner_status_card(b, x, y, w, status);
        y = next;
        summary_ok &= ok;
    }
    let enabled = common && supported && summary_ok && drive_ok;
    let scan = if state.summary.is_some() {
        "إعادة الفحص"
    } else {
        "فحص الآن"
    };
    y = cleaner_action(
        b,
        x,
        y,
        w,
        scan,
        UiAction::RunAnalyze,
        enabled && !state.cleaner_busy && !state.drives.is_empty() && !preview,
        true,
    )
    .0;
    if supported && !preview && !state.cleaner_busy && !state.analyzed_items.is_empty() {
        let valid_paths = state
            .analyzed_items
            .iter()
            .filter(|it| {
                it.tier == VerdictTier::Safe && state.selected_safe_paths.contains(&it.path)
            })
            .count();
        let selected = state.selected_safe_paths.len();
        let selection_ok = valid_paths == selected;
        if !selection_ok {
            y = cleaner_heading(
                b,
                x,
                y,
                w,
                CleanerStatus,
                "الاختيار مش مرتبط بكل العناصر المعروضة؛ راجع الاختيارات من جديد.",
                p.warning_fg,
            )
            .0;
        }
        y = cleaner_action(
            b,
            x,
            y,
            w,
            &format!("مراجعة المختار ({selected})"),
            UiAction::RequestConfirmClean,
            enabled && selection_ok && selected > 0 && state.completed_clean_scan.is_some(),
            true,
        )
        .0;
    }
    if let Some(selection) = &state.pending_clean {
        let rows = [
            (
                CleanerCardTitle,
                format!(
                    "معاينة {} عنصر من {} للحجر فقط",
                    selection.paths.len(),
                    selection.drive
                ),
                p.ink,
            ),
            (
                CleanerScope,
                "الحجم المنطقي للعناصر المختارة:".into(),
                p.muted,
            ),
            (
                CleanerLogicalValue,
                format_bytes_human(selection.estimated_bytes),
                p.ink,
            ),
            (
                CleanerStatus,
                "يشمل محتويات المجلد. مش مساحة مضمونة.".into(),
                p.muted,
            ),
            (
                CleanerStatus,
                "تأكيد الحجر غير متاح في عرض النص المكبّر حاليًا. دي معاينة للقراءة فقط.".into(),
                p.warning_fg,
            ),
        ];
        y = cleaner_stacked_card(b, x, y, w, &rows, false).0;
        // Safe cancellation never gains cleanup authority. Escape can also
        // cancel a preview independently of failed/stale UI geometry.
        y = cleaner_action(
            b,
            x,
            y,
            w,
            "إلغاء",
            UiAction::CancelConfirmClean,
            fresh,
            false,
        )
        .0;
    }
    if state.can_undo {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            CleanerStatus,
            "استرجاع آخر تنظيف غير متاح في عرض النص المكبّر حاليًا.",
            p.warning_fg,
        )
        .0;
    }
    y = build_measured_cleaner_nav(b, state, x, y, w, common && !preview);
    if !supported {
        match state.cleaner_subtab {
            CleanerSubTab::Smart | CleanerSubTab::Tree => {
                y=cleaner_heading(b,x,y,w,CleanerStatus,"ابدأ أو حدّث الفحص من تبويب العناصر الآمنة.",p.muted).0;
                if state.cleaner_subtab==CleanerSubTab::Smart {
                    return build_measured_smart_review(b,state,x,y,w,common&&summary_ok&&drive_ok&&!preview);
                }
                return build_measured_tree_review(b,state,x,y,w);
            }
            _=>return cleaner_heading(b,x,y,w,CleanerStatus,
                "مراجعة النص المكبّر للتبويب ده لسه غير مكتملة. إجراءاته غير متاحة في العرض ده؛ ارجع للعناصر الآمنة.",p.warning_fg).0,
        }
    }
    if state.cleaner_busy {
        return cleaner_heading(
            b,
            x,
            y,
            w,
            CleanerStatus,
            "مراجعة العناصر متوقفة مؤقتًا لحين نتيجة الطلب الجاري.",
            p.muted,
        )
        .0;
    }
    if state.summary.is_none() {
        return cleaner_heading(
            b,
            x,
            y,
            w,
            CleanerStatus,
            "مافيش قائمة عناصر من فحص معروض.",
            p.muted,
        )
        .0;
    }
    let count = state
        .pending_clean
        .as_ref()
        .map_or(state.analyzed_items.len(), |selection| {
            selection.paths.len()
        });
    let total = state.pending_clean.as_ref().map_or_else(
        || state.summary.as_ref().map_or(0, |sum| sum.safe_bytes),
        |selection| selection.estimated_bytes,
    );
    let pages = state.safe_page_count();
    let page = state.safe_page.min(pages - 1);
    let title = if preview {
        format!("معاينة العناصر المختارة للحجر ({count})")
    } else {
        format!("عناصر النتيجة المعروضة ({count}) — اختر ما تريد مراجعته")
    };
    let rows = [
        (CleanerCardTitle, title, p.ink),
        (
            CleanerScope,
            "الحجم المنطقي المبلّغ عنه للقائمة:".into(),
            p.muted,
        ),
        (CleanerLogicalValue, format_bytes_human(total), p.ink),
        (
            CleanerSelectionState,
            format!(
                "الصفحة {} من {} • الاختيار الكلي: {}",
                page + 1,
                pages,
                state.selected_safe_paths.len()
            ),
            p.muted,
        ),
    ];
    let (next, rect) = cleaner_stacked_card(b, x, y, w, &rows, false);
    y = next;
    let list_enabled = enabled && rect.is_some();
    if pages > 1 {
        y = cleaner_action(
            b,
            x,
            y,
            w,
            "السابق",
            UiAction::SafePagePrevious,
            list_enabled && page > 0,
            false,
        )
        .0;
        y = cleaner_action(
            b,
            x,
            y,
            w,
            "التالي",
            UiAction::SafePageNext,
            list_enabled && page + 1 < pages,
            false,
        )
        .0;
    }
    let mut any = false;
    for (idx, item) in state.safe_page_rows() {
        any = true;
        y = cleaner_safe_item(b, state, x, y, w, idx, item, list_enabled);
    }
    if !any {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            CleanerStatus,
            "لا توجد عناصر معروضة للحجر",
            p.muted,
        )
        .0;
    }
    y
}

// Enlarged Duplicate Review: explicit main-stream evidence only. This
// is independent of the disk census and cannot create cleanup authority.
fn duplicate_button(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    action: UiAction,
    enabled: bool,
    accent: bool,
) -> (f32, bool) {
    let p = b.p;
    let Some((style, height)) =
        cleaner_measure(b, TransferTextRole::DuplicateAction, label, w - 24.0)
    else {
        return (cleaner_unavailable(b, x, y, w), false);
    };
    let rect = Rect::new(x, y, w, (height + 12.0).max(40.0));
    if b.clip_rect
        .is_some_and(|clip| rect.h > clip.h || rect.w > clip.w)
    {
        return (cleaner_unavailable(b, x, y, w), false);
    }
    let fill = if !enabled {
        p.track
    } else if accent && (b.is_hovered(&action) || b.is_pressed(&action)) {
        p.accent_fill_hover
    } else if accent {
        p.accent_fill
    } else if b.is_hovered(&action) || b.is_pressed(&action) {
        p.ghost_hover
    } else {
        p.ghost_bg
    };
    b.fill_rounded(rect, 9.0, fill);
    if !accent {
        b.stroke_rounded(rect, 9.0, 1.0, p.border);
    }
    cleaner_run(
        b,
        label,
        Rect::new(x + 12.0, y + (rect.h - height) / 2.0, w - 24.0, height),
        style,
        if !enabled {
            p.muted
        } else if accent {
            Color::WHITE
        } else {
            p.ink
        },
    );
    cleaner_action_hit(b, rect, action, enabled);
    (rect.bottom() + 8.0, true)
}

fn duplicate_input_rows(
    number: usize,
    path: &Path,
    p: Palette,
) -> Option<Vec<(TransferTextRole, String, Color)>> {
    use TransferTextRole::*;
    // Do not present a lossy replacement string as an exact selected path.
    // The original PathBuf is never changed or used for access here.
    let raw = path.to_str().filter(|raw| !raw.trim().is_empty())?;
    let mut rows = vec![
        (DuplicateInputOrdinal, format!("{number}."), p.ink),
        (DuplicatePath, path_display(raw), p.ink),
    ];
    if let Some(order) = ordered_path_display(raw).filter(|text| text.contains('\n')) {
        rows.push((
            DuplicateStatus,
            "مكونات المسار بالترتيب من الجذر، كل سطر جزء متتابع:".into(),
            p.muted,
        ));
        rows.push((DuplicateOrderedPath, order, p.muted));
    }
    Some(rows)
}

fn build_measured_duplicate_review(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
    enabled: bool,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let review = &state.duplicate_review;
    let start = y;
    let (next, title_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        DuplicateTitle,
        "التحقق من تطابق البيانات الأساسية",
        p.ink,
    );
    y = next;
    let (next,scope_ok)=cleaner_heading(b,x,y,w,DuplicateScope,
        "اختار من ٢ لـ١٦ ملف محلي. بنقارن البيانات الأساسية فقط، من غير مجاري NTFS الإضافية أو خصائص الملف. مفيش حذف أو حجر.",p.muted);
    y = next;
    let (next, bounds_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        DuplicateScope,
        "المقارنة للملفات المؤهلة من 1 MiB لحد 128 MiB، وفي حدود الفحص.",
        p.muted,
    );
    y = next;
    let (next,caveat_ok)=cleaner_heading(b,x,y,w,DuplicateScope,
        "الحجم المنطقي للبيانات الأساسية مش مساحة قابلة للاسترجاع. التخصيص غير مقاس. لا نحدد ملفًا للاحتفاظ أو الحذف.",p.muted);
    y = next;
    let enabled = enabled && title_ok && scope_ok && bounds_ok && caveat_ok;
    if state.pending_clean.is_some() {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            DuplicateStatus,
            "اضغط Escape لإلغاء معاينة الحجر المعلقة قبل التحقق.",
            p.warning_fg,
        )
        .0;
    }
    if state.cleaner_busy {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            DuplicateStatus,
            "في عملية أخرى جارية؛ التحقق مش متاح لحد نتيجتها.",
            p.muted,
        )
        .0;
    }
    if review.pending() {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            DuplicateStatus,
            "جارٍ التحقق من البيانات الأساسية للملفات المختارة فقط.",
            p.muted,
        )
        .0;
    }
    let (next, _pick_ok) = duplicate_button(
        b,
        x,
        y,
        w,
        "اختار الملفات",
        UiAction::PickDuplicateFiles,
        enabled && !review.pending(),
        false,
    );
    y = next;
    // Anchor the measured header/picker, not the potentially very tall list.
    b.duplicate_entry = Some(Rect::new(x, start, w, y - start));

    let paths = review.paths();
    let (next, list_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        DuplicateGroupTitle,
        &format!(
            "الملفات المختارة: {} — أرقام النتيجة تشير لنفس القائمة بالترتيب.",
            paths.len()
        ),
        p.ink,
    );
    y = next;
    let mut paths_ok = list_ok;
    if paths.is_empty() {
        let (next, ok) = cleaner_heading(
            b,
            x,
            y,
            w,
            DuplicateStatus,
            "لسه ما اخترتش ملفين للتحقق.",
            p.muted,
        );
        y = next;
        paths_ok &= ok;
    }
    for (index, path) in paths.iter().enumerate() {
        let Some(rows) = duplicate_input_rows(index + 1, path, p) else {
            y = cleaner_heading(
                b,
                x,
                y,
                w,
                DuplicateStatus,
                &format!(
                    "تعذّر عرض المسار رقم {} بدقة. أعد اختيار الملفات.",
                    index + 1
                ),
                p.warning_fg,
            )
            .0;
            paths_ok = false;
            continue;
        };
        let (next, rect) = cleaner_stacked_card(b, x, y, w, &rows, false);
        y = next;
        paths_ok &= rect.is_some();
    }
    if !paths_ok && !paths.is_empty() {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            DuplicateStatus,
            "تعذّر عرض قائمة الاختيار كاملة؛ التحقق والنتيجة المرتبطة بها غير متاحين.",
            p.warning_fg,
        )
        .0;
    }
    y = duplicate_button(
        b,
        x,
        y,
        w,
        "تحقّق",
        UiAction::VerifyDuplicateFiles,
        enabled && paths_ok && review.can_verify() && !state.cleaner_busy,
        true,
    )
    .0;
    if review.pending() {
        return y;
    }
    match review.outcome(){
        None=>{
            cleaner_heading(b,x,y,w,DuplicateStatus,"لم تظهر نتيجة تحقق لهذه القائمة حتى الآن.",p.muted).0
        }
        Some(Err(text))=>{
            cleaner_status_card(b,x,y,w,&StatusBanner{tone:StatusTone::Error,text:text.clone()}).0
        }
        Some(Ok(_)) if !paths_ok=>y,
        Some(Ok(result)) if !duplicate_result_matches_inputs(paths.len(),result)=>{
            cleaner_status_card(b,x,y,w,&StatusBanner{tone:StatusTone::Warning,
                text:"نتيجة التحقق لا تطابق أرقام أو حدود قائمة الملفات الحالية. أعد التحقق؛ لم تُعرض مجموعات منها.".into()}).0
        }
        Some(Ok(result))=>{
            let lead=if !result.groups.is_empty(){
                format!("{} مجموعة تطابقت بياناتها الأساسية وقت التحقق • للعرض فقط",result.groups.len())
            }else if result.accepted_inputs.saturating_sub(result.below_minimum+result.above_maximum)<2{
                "لم يتبق ملفان مؤهلان للمقارنة".into()
            }else{
                "مفيش تطابق مؤكد في البيانات الأساسية للملفات اللي أمكن فحصها.".into()
            };
            let coverage=format!("قُبلت للمرحلة الأولية: {} • مرفوض: {} • أقل من 1 MiB: {} • فوق الحد: {} • تعذّر فحصه: {}{}",
                result.accepted_inputs,result.rejected.len(),result.below_minimum,result.above_maximum,result.unverified,
                if result.limit_reached{" • الفحص غير مكتمل (وصل للحد)"}else{""});
            let(next,ok)=cleaner_status_card(b,x,y,w,&StatusBanner{tone:StatusTone::Info,text:format!("{lead}\n{coverage}")});
            y=next;
            if !ok{return y;} // Do not show groups without their summary/coverage.
            for (i,group)in result.groups.iter().enumerate(){
                let numbers=group.input_numbers.iter().map(ToString::to_string).collect::<Vec<_>>().join("، ");
                let mut rows=vec![
                    (DuplicateGroupTitle,format!("مجموعة {} • تطابق البيانات الأساسية وقت التحقق",i+1),p.ink),
                    (DuplicateStatus,format!("الملفات رقم {numbers}"),p.ink),
                    (DuplicateScope,"الحجم المنطقي للبيانات الأساسية لكل ملف (بايت، وليس حجمًا مسترجعًا):".into(),p.muted),
                    (DuplicateLogicalBytes,format!("{} B • {}",group.logical_bytes_per_file,format_bytes_human(group.logical_bytes_per_file)),p.ink),
                ];
                let mut complete=true;
                // Structural check above ensures each exact original
                // current ordinal is in-range and occurs in only one group.
                for &number in &group.input_numbers{
                    if let Some(parts)=duplicate_input_rows(number,&paths[number-1],p){rows.extend(parts);}
                    else{complete=false;break;}
                }
                y=if complete{cleaner_stacked_card(b,x,y,w,&rows,false).0}
                    else{cleaner_unavailable(b,x,y,w)};
            }
            for rejected in &result.rejected{
                if let Some(parts)=duplicate_input_rows(rejected.input_number,&paths[rejected.input_number-1],p){
                    let mut rows=vec![(DuplicateStatus,
                        format!("لم يُفحص الملف رقم {} (غير مؤهل أو غير متاح)",rejected.input_number),p.warning_fg)];
                    rows.extend(parts);
                    y=cleaner_stacked_card(b,x,y,w,&rows,false).0;
                }else{y=cleaner_unavailable(b,x,y,w);}
            }
            y
        }
    }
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
    for (index, path) in review.paths().iter().enumerate() {
        let row = Rect::new(x, y, w, 46.0);
        b.card(row);
        b.text(
            format!("{}.", index + 1),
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
            Rect::new(x + 12.0, y + 3.0, w - 66.0, 40.0),
            11.5,
            TextWeight::Regular,
            p.ink,
            false,
            TextAlign::Left,
            VAlign::Center,
            true,
        );
        y += 50.0;
    }
    y
}

// Smart is a review-only enlarged display. The existing eligibility
// predicate is retained for local selection only, not cleanup authority.
fn build_measured_smart_review(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
    enabled: bool,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let (next, scope_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        SmartReviewTitle,
        "المراجعة الذكية — للعرض والاختيار فقط",
        p.ink,
    );
    y = next;
    let(next,logic_ok)=cleaner_heading(b,x,y,w,SmartReviewStatus,
        "الأحجام منطقية مرصودة. التخصيص على القرص والمساحة القابلة للاسترجاع غير مقاسين. التصنيف مش حكم إنه آمن للحذف.",p.muted);
    y = next;
    let mut enabled = enabled
        && scope_ok
        && logic_ok
        && state.summary.is_some()
        && state.completed_clean_scan.is_some();
    if state.cleaner_busy {
        return cleaner_heading(
            b,
            x,
            y,
            w,
            SmartReviewStatus,
            "نتائج المراجعة والاختيارات متوقفة لحد نتيجة الطلب الجاري.",
            p.muted,
        )
        .0;
    }
    let Some(inventory) = state
        .inventory
        .as_ref()
        .filter(|inv| inv.drive_letter.eq_ignore_ascii_case(&state.cleaner_drive))
    else {
        return cleaner_heading(
            b,
            x,
            y,
            w,
            SmartReviewStatus,
            "نتائج المراجعة مش متاحة للقرص المختار.",
            p.muted,
        )
        .0;
    };
    if state.summary.is_none() || state.completed_clean_scan.is_none() {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            SmartReviewStatus,
            "النتيجة للعرض فقط؛ لا يوجد فحص مُسلّم مرتبط بالاختيار الحالي.",
            p.warning_fg,
        )
        .0;
    }
    let findings = &inventory.smart_findings;
    let mut identities = std::collections::BTreeMap::<&str, usize>::new();
    for finding in findings {
        *identities.entry(finding.id.as_str()).or_default() += 1;
    }
    let unique = |finding: &fadda_core::SmartFinding| {
        !finding.id.trim().is_empty() && identities.get(finding.id.as_str()) == Some(&1)
    };
    let eligible =
        |finding: &fadda_core::SmartFinding| finding.offers_manual_quarantine() && unique(finding);
    let eligible_count = findings.iter().filter(|f| eligible(f)).count();
    let selected_count = findings
        .iter()
        .filter(|f| eligible(f) && state.selected_smart_ids.contains(&f.id))
        .count();
    let selected_bytes = findings
        .iter()
        .filter(|f| eligible(f) && state.selected_smart_ids.contains(&f.id))
        .try_fold(0u64, |total, f| total.checked_add(f.size_bytes));
    let cap = 150;
    let count = findings.len().min(cap);
    let visible_selected = findings
        .iter()
        .take(count)
        .filter(|f| eligible(f) && state.selected_smart_ids.contains(&f.id))
        .count();
    let mut summary = vec![
        (
            SmartReviewStatus,
            if findings.is_empty() {
                "مفيش ملاحظات في النتيجة المرصودة.".into()
            } else {
                format!(
                    "{eligible_count} مرشح للاختيار والمراجعة فقط • {} بدون اختيار",
                    findings.len() - eligible_count
                )
            },
            p.ink,
        ),
        (
            SmartReviewStatus,
            format!(
                "المعروض {count} من {} نتيجة مرصودة، مش كل الملفات.",
                findings.len()
            ),
            p.muted,
        ),
        (
            CleanerSelectionState,
            format!(
                "المختار للمراجعة: {selected_count} • منها {} خارج العرض الحالي",
                selected_count.saturating_sub(visible_selected)
            ),
            p.ink,
        ),
    ];
    if let Some(bytes) = selected_bytes {
        summary.push((
            CleanerScope,
            "الحجم المنطقي المختار للمراجعة:".into(),
            p.muted,
        ));
        summary.push((CleanerLogicalValue, format_bytes_human(bytes), p.ink));
    } else {
        summary.push((
            SmartReviewStatus,
            "الحجم المنطقي المختار غير متاح.".into(),
            p.muted,
        ));
    }
    if state.selected_smart_ids.len() > selected_count {
        summary.push((
            SmartReviewStatus,
            "في اختيارات قديمة أو هويات مش مرتبطة بمرشح متاح هنا؛ مش محسوبة ضمن الاختيار الحالي."
                .into(),
            p.warning_fg,
        ));
    }
    summary.push((
        SmartReviewStatus,
        "حجر المختار غير متاح في عرض النص المكبّر حاليًا. الاختيار هنا للمراجعة فقط.".into(),
        p.warning_fg,
    ));
    let (next, rect) = cleaner_stacked_card(b, x, y, w, &summary, false);
    y = next;
    enabled &= rect.is_some();
    let duplicate_notice = match &inventory.duplicate_coverage {
        None => "فحص التكرار منفصل ولا يُشغَّل مع التحليل الأولي.".into(),
        Some(coverage) => {
            let cap_mib = fadda_core::DUPLICATE_MAX_FILE_BYTES / (1024 * 1024);
            let sum = inventory
                .duplicate_groups
                .iter()
                .try_fold(0u64, |total, g| total.checked_add(g.wasted_bytes));
            let value = sum.map_or_else(|| "غير متاح".into(), format_bytes_human);
            let mut text=format!("فحص التكرار للملفات المرشحة فقط (حتى {cap_mib} MiB للملف) • حجم منطقي مرصود للتكرار: {value}.");
            if coverage.large_candidates_skipped > 0 {
                text.push_str(&format!(
                    " • فوق الحد: {}",
                    coverage.large_candidates_skipped
                ));
            }
            if coverage.limit_reached {
                text.push_str(" • لم تُفحص كل المجموعات بسبب حدود الفحص");
            }
            if coverage.unverified_candidates > 0 {
                text.push_str(&format!(
                    " • تعذّر التحقق: {}",
                    coverage.unverified_candidates
                ));
            }
            text
        }
    };
    let (next, coverage_ok) =
        cleaner_heading(b, x, y, w, SmartReviewStatus, &duplicate_notice, p.muted);
    y = next;
    enabled &= coverage_ok;
    let mut all_rows_ok = true;
    for finding in findings.iter().take(count) {
        let can_select = eligible(finding);
        let checked = can_select && state.selected_smart_ids.contains(&finding.id);
        let status = if !finding.offers_manual_quarantine() {
            "ملاحظة للعرض فقط"
        } else if !unique(finding) {
            "هوية غير مؤكدة؛ الاختيار غير متاح"
        } else if checked {
            "مختار للمراجعة فقط"
        } else {
            "غير مختار؛ متاح للمراجعة اليدوية فقط"
        };
        let category_color = match finding.category {
            SmartFileCategory::DuplicateCopy => p.danger_fg,
            SmartFileCategory::OldInstaller | SmartFileCategory::ArchiveOrBackup => p.warning_fg,
            SmartFileCategory::LogOrDump | SmartFileCategory::TempOrCache => p.success_fg,
            _ => p.accent,
        };
        let raw = finding.path.to_string_lossy();
        let mut rows = vec![
            (SmartReviewName, finding.name.clone(), p.ink),
            (
                SmartCategoryLabel,
                finding.category.label_ar().into(),
                category_color,
            ),
            (SmartReviewReason, finding.reason_ar.clone(), p.ink),
            (
                SmartReviewStatus,
                format!("{} ملف • حجم منطقي مرصود:", finding.file_count),
                p.muted,
            ),
            (
                CleanerLogicalValue,
                format_bytes_human(finding.size_bytes),
                p.ink,
            ),
            (SmartReviewPath, path_display(&raw), p.muted),
            (CleanerSelectionState, status.into(), p.muted),
        ];
        if let Some(order) = ordered_path_display(&raw).filter(|text| text.contains('\n')) {
            rows.push((
                SmartReviewStatus,
                "مكونات المسار بالترتيب من الجذر، كل سطر جزء متتابع:".into(),
                p.muted,
            ));
            rows.push((TreeOrderedPath, order, p.muted));
        }
        let (next, rect) = cleaner_stacked_card(b, x, y, w, &rows, checked);
        y = next;
        all_rows_ok &= rect.is_some();
        if rect.is_some() && can_select {
            let caption = format!(
                "{} {} للمراجعة\n{}",
                if checked {
                    "إلغاء اختيار"
                } else {
                    "اختيار"
                },
                path_display(&finding.name),
                path_display(&raw)
            );
            let (next, ok) = cleaner_action(
                b,
                x,
                y,
                w,
                &caption,
                UiAction::ToggleSmartFinding(finding.id.clone()),
                enabled,
                false,
            );
            y = next;
            all_rows_ok &= ok;
        }
    }
    let exact_all = findings.len() <= cap
        && all_rows_ok
        && findings.iter().all(|f| unique(f))
        && eligible_count > 0;
    if exact_all {
        y = cleaner_action(
            b,
            x,
            y,
            w,
            if selected_count == eligible_count {
                "إلغاء اختيار كل المرشحات للمراجعة"
            } else {
                "اختيار كل المرشحات للمراجعة"
            },
            UiAction::ToggleSmartSelectAll,
            enabled,
            false,
        )
        .0;
    } else if eligible_count > 0 && !exact_all {
        y=cleaner_heading(b,x,y,w,SmartReviewStatus,
            "اختيار الكل غير متاح؛ بعض النتائج خارج العرض أو تفاصيلها أو هويتها غير مؤكدة. اختار المرشحات الظاهرة المؤكدة واحدًا واحدًا.",p.warning_fg).0;
    }
    y
}

// Tree review here does not issue a worker request. Exact current indexed
// snapshot, path ordering and logical share are measured; worker-backed
// drilling/back and all quarantine actions are explicitly held.
fn build_measured_tree_review(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    y = cleaner_heading(
        b,
        x,
        y,
        w,
        TreeReviewTitle,
        "شجرة الملفات المفهرسة — للعرض فقط",
        p.ink,
    )
    .0;
    y = cleaner_heading(
        b,
        x,
        y,
        w,
        TreeShareUnknown,
        "الحجم الظاهر للملفات المفهرسة، مش استخدام القرص. التخصيص ومساحة الاسترجاع غير مقاسين.",
        p.muted,
    )
    .0;
    y = cleaner_heading(
        b,
        x,
        y,
        w,
        SmartReviewStatus,
        "فتح مجلدات جديدة والرجوع للأعلى ونقل العناصر للحجر غير متاحين في عرض النص المكبّر حاليًا.",
        p.warning_fg,
    )
    .0;
    if state.cleaner_busy {
        return cleaner_heading(
            b,
            x,
            y,
            w,
            TreeShareUnknown,
            "مراجعة الشجرة متوقفة لحين نتيجة الطلب الجاري.",
            p.muted,
        )
        .0;
    }
    let Some(inv) = state
        .inventory
        .as_ref()
        .filter(|inv| inv.drive_letter.eq_ignore_ascii_case(&state.cleaner_drive))
    else {
        return cleaner_heading(
            b,
            x,
            y,
            w,
            TreeShareUnknown,
            "فهرس القرص المختار مش متاح هنا. النسبة غير متاحة.",
            p.muted,
        )
        .0;
    };
    if state.summary.is_none() || state.completed_clean_scan.is_none() {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            TreeShareUnknown,
            "الفهرس للعرض فقط؛ ملخص الفحص المرتبط غير مؤكد.",
            p.muted,
        )
        .0;
    }
    let index_info = if inv.total_dirs == 0 && inv.total_files == 0 && inv.total_bytes == 0 {
        "حجم الملفات المفهرسة مش متاح".into()
    } else {
        format!(
            "فهرس الملفات ({:.2} ث) • {} ملف • {} مجلد • إجمالي منطقي مرصود:",
            inv.elapsed_ms as f64 / 1000.0,
            inv.total_files,
            inv.total_dirs
        )
    };
    let mut header = vec![(TreeShareUnknown, index_info, p.ink)];
    if inv.total_dirs != 0 || inv.total_files != 0 || inv.total_bytes != 0 {
        header.push((
            CleanerLogicalValue,
            format_bytes_human(inv.total_bytes),
            p.ink,
        ));
    }
    let mut crumb = format!("{}:\\", state.cleaner_drive);
    for (_, name) in &state.tree_stack {
        crumb.push_str(name);
        crumb.push('\\');
    }
    header.push((TreeReviewPath, path_display(&crumb), p.muted));
    if let Some(order) = ordered_path_display(&crumb).filter(|text| text.contains('\n')) {
        header.push((
            SmartReviewStatus,
            "مكونات المسار الحالي بالترتيب من الجذر، كل سطر جزء متتابع:".into(),
            p.muted,
        ));
        header.push((TreeOrderedPath, order, p.muted));
    }
    let count = if state.tree_loading {
        0
    } else {
        state.tree_nodes.len().min(120)
    };
    let tracked = state
        .tree_tracked_count
        .filter(|&n| n >= state.tree_nodes.len());
    header.push((
        TreeShareUnknown,
        if state.tree_loading {
            "عدد عناصر الطلب الجاري غير مؤكد بعد.".into()
        } else if let Some(n) = tracked {
            format!("المعروض: {count} من {n} عنصر مسجّل هنا")
        } else {
            format!("المعروض {count} عنصر؛ العدد المسجّل هنا مش متاح.")
        },
        p.muted,
    ));
    y = cleaner_stacked_card(b, x, y, w, &header, false).0;
    if count == 0 {
        let text = if state.tree_loading {
            "جارٍ تحميل عناصر المجلد…"
        } else if tracked == Some(0) {
            "مافيش عناصر مسجّلة للعرض هنا"
        } else {
            "القائمة مش متاحة هنا"
        };
        return cleaner_heading(b, x, y, w, TreeShareUnknown, text, p.muted).0;
    }
    for node in state.tree_nodes.iter().take(count) {
        let (label, fraction) = indexed_logical_share_display(
            node.size_bytes,
            node.pct_of_drive,
            Some(inv.total_bytes),
        );
        let path = node.full_path.to_string_lossy();
        let mut rows = vec![
            (TreeReviewName, node.name.clone(), p.ink),
            (
                SmartReviewStatus,
                if node.is_dir {
                    format!("مجلد مفهرس • {} ملف", node.file_count)
                } else {
                    "ملف مفهرس".into()
                },
                p.muted,
            ),
            (CleanerScope, "الحجم المنطقي الظاهر للعنصر:".into(), p.muted),
            (
                CleanerLogicalValue,
                format_bytes_human(node.size_bytes),
                p.ink,
            ),
            (TreeReviewPath, path_display(&path), p.muted),
        ];
        if let Some(order) = ordered_path_display(&path).filter(|text| text.contains('\n')) {
            rows.push((
                SmartReviewStatus,
                "مكونات المسار بالترتيب من الجذر، كل سطر جزء متتابع:".into(),
                p.muted,
            ));
            rows.push((TreeOrderedPath, order, p.muted));
        }
        rows.push((
            TreeShareUnknown,
            "نصيبه من الحجم المنطقي المفهرس المرصود:".into(),
            p.muted,
        ));
        rows.push((
            if fraction.is_some() {
                TreeShareKnown
            } else {
                TreeShareUnknown
            },
            label,
            p.ink,
        ));
        let (next, rect) = cleaner_stacked_card(b, x, y, w, &rows, false);
        y = next;
        if rect.is_some() {
            // Unknown share has *no* track or fill. Exact zero is known and
            // may show an empty track. A tiny positive share never gets a
            // fabricated minimum-width visual allocation.
            if let Some(fraction) = fraction {
                let bar = Rect::new(x + 12.0, y, w - 24.0, 7.0);
                b.fill_rounded(bar, 3.5, p.track);
                let fill = (f64::from(bar.w) * fraction) as f32;
                if fill > 0.0 {
                    b.fill_rounded(
                        Rect::new(bar.right() - fill, bar.y, fill, bar.h),
                        3.5f32.min(fill / 2.0),
                        if fraction >= 0.25 {
                            p.warning_fg
                        } else {
                            p.accent
                        },
                    );
                }
                y += 15.0;
            }
        }
        y += 4.0;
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
    let p = b.p;
    let findings = state
        .inventory
        .as_ref()
        .map(|i| i.smart_findings.as_slice())
        .unwrap_or(&[]);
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
    let sel_bytes: u64 = findings
        .iter()
        .filter(|f| f.offers_manual_quarantine() && state.selected_smart_ids.contains(&f.id))
        .map(|f| f.size_bytes)
        .sum();
    let selectable_count = findings
        .iter()
        .filter(|f| f.offers_manual_quarantine())
        .count();
    let sel_cnt = findings
        .iter()
        .filter(|f| f.offers_manual_quarantine() && state.selected_smart_ids.contains(&f.id))
        .count();

    // Summary & quarantine action bar; no disabled-looking actions on an observation-only result.
    let bar = Rect::new(x, y, w, 82.0);
    b.card(bar);
    let observation_count = findings.len() - selectable_count;
    let (heading, guidance) = if state.inventory.is_none() {
        (
            "نتائج المراجعة مش متاحة".to_owned(),
            "حلّل القرص لعرض نتائج المراجعة.",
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
            "اختار العناصر اللي عايز تنقلها للحجر.",
        )
    };
    let text_offset = if selectable_count > 0 { 280.0 } else { 14.0 };
    let text_width = (bar.w - text_offset - 16.0).max(120.0);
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
            Rect::new(bar.x + 14.0, bar.y + 14.0, 174.0, 34.0),
            &if sel_cnt > 0 {
                format!(
                    "حجر المختار ({sel_cnt} • {})",
                    format_bytes_human(sel_bytes)
                )
            } else {
                "حدد عناصر للحجر".into()
            },
            p.success_btn,
            Color::rgb(12, 102, 52),
            Color::WHITE,
            None,
            sel_cnt > 0 && !state.cleaner_busy,
            UiAction::QuarantineSelectedSmart,
        );
        b.button(
            Rect::new(bar.x + 196.0, bar.y + 14.0, 76.0, 34.0),
            if sel_cnt == selectable_count {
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
    b.text(
        coverage_notice,
        Rect::new(bar.x + 14.0, bar.y + 56.0, bar.w - 28.0, 20.0),
        11.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    y += 94.0;

    let count = findings.len().min(150);
    if count == 0 {
        return y;
    }
    let row_h = 62.0;
    let card = Rect::new(x, y, w, count as f32 * row_h);
    b.card(card);

    let mut ry = card.y;
    for (idx, f) in findings.iter().take(count).enumerate() {
        if idx > 0 {
            b.hairline(card.x + 14.0, card.right() - 14.0, ry);
        }
        let row_rect = Rect::new(card.x + 2.0, ry, card.w - 4.0, row_h);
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

        // Size on left
        b.text(
            format_bytes_human(f.size_bytes),
            Rect::new(row_rect.x + 14.0, ry + 8.0, 86.0, 22.0),
            12.5,
            TextWeight::Bold,
            p.ink,
            false,
            TextAlign::Left,
            VAlign::Center,
            false,
        );
        // Category badge next to size
        let (cbg, cfg) = match f.category {
            SmartFileCategory::DuplicateCopy => (p.danger_bg, p.danger_fg),
            SmartFileCategory::OldInstaller | SmartFileCategory::ArchiveOrBackup => {
                (p.warning_bg, p.warning_fg)
            }
            SmartFileCategory::LogOrDump | SmartFileCategory::TempOrCache => {
                (p.success_bg, p.success_fg)
            }
            _ => (p.accent_soft, p.accent),
        };
        b.badge(
            Rect::new(row_rect.x + 104.0, ry + 19.0, 118.0, 24.0),
            f.category.label_ar(),
            cbg,
            cfg,
            true,
        );

        let tx = row_rect.x + 230.0;
        let tw = (cb.x - 10.0 - tx).max(100.0);
        b.text(
            &f.name,
            Rect::new(tx, ry + 8.0, tw, 22.0),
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
            Rect::new(tx, ry + 32.0, tw, 20.0),
            11.0,
            TextWeight::Regular,
            p.muted,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );

        if can_quarantine && !state.cleaner_busy {
            b.push_hit(row_rect, act);
        }
        ry += row_h;
    }

    y + card.h + 12.0
}

fn build_cleaner_tree_panel(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    let p = b.p;
    let count = state.tree_nodes.len().min(120);
    let tracked_count = state
        .tree_tracked_count
        .filter(|&n| n >= state.tree_nodes.len());
    // Keep the caveat independent of the nested Back button and path.
    let scope_h = if w < 400.0 { 40.0 } else { 22.0 };
    let base_h = if tracked_count.is_some() { 96.0 } else { 74.0 };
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

    let crumb = if state.tree_stack.is_empty() {
        format!("{}:\\", state.cleaner_drive)
    } else {
        let mut s = format!("{}:\\", state.cleaner_drive);
        for (_, name) in &state.tree_stack {
            s.push_str(name);
            s.push('\\');
        }
        s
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
        "الحجم الظاهر للملفات المفهرسة، مش استخدام القرص",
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
    b.text(
        crumb,
        Rect::new(text_x, detail_y + 22.0, text_w, 18.0),
        11.0,
        TextWeight::Regular,
        p.muted,
        false,
        TextAlign::Left,
        VAlign::Center,
        false,
    );
    if let Some(tracked) = tracked_count {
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
    for (idx, node) in state.tree_nodes.iter().take(count).enumerate() {
        if idx > 0 {
            b.hairline(card.x + 14.0, card.right() - 14.0, ry);
        }
        let row_rect = Rect::new(card.x + 2.0, ry, card.w - 4.0, row_h);
        let drill_act = UiAction::DrillTreeNode(node.frn, node.name.clone());
        if node.is_dir && b.is_hovered(&drill_act) {
            b.fill_rounded(
                Rect::new(row_rect.x + 4.0, ry + 2.0, row_rect.w - 8.0, row_h - 4.0),
                8.0,
                p.card_alt,
            );
        }

        // Rightmost folder/file badge
        let icon_rect = Rect::new(row_rect.right() - 40.0, ry + 15.0, 24.0, 24.0);
        b.cmds.push(DrawCmd::Icon {
            kind: if node.is_dir {
                IconKind::Folder
            } else {
                IconKind::Cleaner
            },
            rect: icon_rect,
            color: if node.is_dir { p.accent } else { p.muted },
        });

        // Left: Quarantine button for non-system items + size & %
        let q_btn = Rect::new(row_rect.x + 12.0, ry + 12.0, 74.0, 30.0);
        let path_l = node.full_path.to_string_lossy().to_ascii_lowercase();
        let is_sys = path_l.contains("\\windows") || path_l.contains("\\program files");
        if !is_sys {
            b.button(
                q_btn,
                "نقل للحجر",
                p.ghost_bg,
                p.ghost_hover,
                p.danger_fg,
                Some(p.border),
                !state.cleaner_busy,
                UiAction::QuarantineTreePath(node.full_path.clone()),
            );
        }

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
        let indexed_share = node.pct_of_drive;
        b.text(
            indexed_share.map_or_else(|| "غير متاح".into(), |pct| format!("{pct:.1}%")),
            Rect::new(row_rect.x + 92.0, ry + 28.0, 88.0, 18.0),
            11.0,
            TextWeight::Regular,
            p.muted,
            indexed_share.is_none(),
            TextAlign::Left,
            VAlign::Center,
            false,
        );

        // Middle proportional size bar + name
        let mid_x = row_rect.x + 188.0;
        let mid_w = (icon_rect.x - 10.0 - mid_x).max(100.0);
        b.text(
            if node.is_dir {
                format!("{}  ({} ملف)", node.name, node.file_count)
            } else {
                node.name.clone()
            },
            Rect::new(mid_x, ry + 6.0, mid_w, 22.0),
            12.5,
            TextWeight::SemiBold,
            p.ink,
            false,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        let bar_rect = Rect::new(mid_x, ry + 34.0, mid_w, 7.0);
        b.fill_rounded(bar_rect, 3.5, p.track);
        if let Some(pct) = indexed_share.filter(|pct| *pct > 0.0) {
            let fill_w = (bar_rect.w * (pct / 100.0)).clamp(4.0, bar_rect.w);
            b.fill_rounded(
                Rect::new(bar_rect.right() - fill_w, bar_rect.y, fill_w, bar_rect.h),
                3.5,
                if pct >= 25.0 { p.warning_fg } else { p.accent },
            );
        }

        if node.is_dir && node.frn > 0 {
            let hit = Rect::new(mid_x, ry, row_rect.right() - mid_x, row_h);
            b.push_hit(hit, drill_act);
        }
        ry += row_h;
    }

    y + card.h + 12.0
}

fn appmove_status_card(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    status: &StatusBanner,
) -> (f32, bool) {
    let Some((style, height)) =
        cleaner_measure(b, TransferTextRole::AppMoveStatus, &status.text, w - 28.0)
    else {
        return (cleaner_unavailable(b, x, y, w), false);
    };
    let rect = Rect::new(x, y, w, height + 12.0);
    let (bg, fg) = b.p.tone_colors(status.tone);
    b.fill_rounded(rect, 10.0, bg);
    b.stroke_rounded(rect, 10.0, 1.0, Color { a: 0.35, ..fg });
    cleaner_run(
        b,
        &status.text,
        Rect::new(x + 14.0, y + 6.0, w - 28.0, height),
        style,
        fg,
    );
    (rect.bottom() + 12.0, true)
}

fn appmove_path_rows(
    label: &str,
    path: Option<&str>,
    p: Palette,
) -> Vec<(TransferTextRole, String, Color)> {
    use TransferTextRole::*;
    let mut rows = vec![(AppMoveHeading, label.into(), p.ink)];
    if let Some(raw) = path.filter(|s| !s.is_empty()) {
        rows.push((AppMovePath, path_display(raw), p.ink));
        if let Some(order) = ordered_path_display(raw).filter(|s| s.contains('\n')) {
            rows.push((
                AppMoveEvidence,
                "مكونات المسار بالترتيب من الجذر:".into(),
                p.muted,
            ));
            rows.push((AppMoveOrderedPath, order, p.muted));
        }
    } else {
        rows.push((
            AppMoveStatus,
            "المسار غير متاح للعرض بدقة.".into(),
            p.warning_fg,
        ));
    }
    rows
}

fn appmove_size_rows(app: &DetectedApp, p: Palette) -> Vec<(TransferTextRole, String, Color)> {
    use TransferTextRole::*;
    if app.size_origin == AppSizeOrigin::Unavailable {
        return vec![(
            AppMoveStatus,
            "الحجم غير متاح (مش صفرًا معروفًا)".into(),
            p.muted,
        )];
    }
    let label = match app.size_origin {
        AppSizeOrigin::ObservedFolder => "حجم منطقي مرصود بالمجلد؛ قد يكون الجرد ناقصًا.",
        AppSizeOrigin::InstallerEstimate => "حجم منطقي حسب تقدير المُثبّت؛ ليس قياسًا حاليًا.",
        AppSizeOrigin::MoveRecord => "حجم منطقي من سجل النقل؛ ليس قياسًا حاليًا.",
        AppSizeOrigin::Unavailable => unreachable!(),
    };
    vec![
        (AppMoveEvidence, label.into(), p.muted),
        (
            AppMoveExactBytes,
            format!(
                "{} B • {}",
                app.size_bytes,
                format_bytes_human(app.size_bytes)
            ),
            p.ink,
        ),
        (
            AppMoveEvidence,
            "التخصيص والمساحة القابلة للتحرير غير مقاسين.".into(),
            p.muted,
        ),
    ]
}

fn appmove_identity_rows(app: &DetectedApp, p: Palette) -> Vec<(TransferTextRole, String, Color)> {
    use TransferTextRole::*;
    let mut rows = vec![(
        AppMoveName,
        if app.name.trim().is_empty() {
            "اسم غير متاح".into()
        } else {
            path_display(&app.name)
        },
        p.ink,
    )];
    if !app.publisher.is_empty() {
        rows.push((AppMoveEvidence, "الناشر حسب الجرد:".into(), p.muted));
        rows.push((AppMoveName, path_display(&app.publisher), p.ink));
    }
    if !app.version.is_empty() {
        rows.push((AppMoveEvidence, "الإصدار حسب الجرد:".into(), p.muted));
        rows.push((AppMoveName, path_display(&app.version), p.ink));
    }
    if !app.category.is_empty() {
        rows.push((AppMoveEvidence, "التصنيف حسب القائمة:".into(), p.muted));
        rows.push((AppMoveName, path_display(&app.category), p.muted));
    }
    rows.extend(appmove_path_rows(
        if app.is_moved {
            "مسار التثبيت الأصلي كما في سجل النقل"
        } else {
            "مسار التثبيت كما ظهر في القائمة"
        },
        app.install_path.to_str(),
        p,
    ));
    rows.push((
        AppMoveEvidence,
        if app.is_moved {
            "حرف المصدر الأصلي المسجّل".into()
        } else {
            "حرف المصدر كما في القائمة".into()
        },
        p.muted,
    ));
    rows.push((
        AppMoveDrive,
        format!(
            "{}:",
            if app.is_moved {
                &app.original_drive_letter
            } else {
                &app.drive_letter
            }
        ),
        p.ink,
    ));
    rows.extend(appmove_size_rows(app, p));
    if app.is_moved {
        rows.push((
            AppMoveStatus,
            "مسجّل نقل سابق؛ مش دليل على تشغيل البرنامج أو الترخيص.".into(),
            p.ink,
        ));
        rows.extend(appmove_path_rows(
            "الوجهة كما وردت في سجل النقل (مش تحقق حالي)",
            app.moved_to_path.as_ref().and_then(|path| path.to_str()),
            p,
        ));
        rows.push((AppMoveEvidence, "حرف الوجهة المسجّل".into(), p.muted));
        rows.push((AppMoveDrive, format!("{}:", app.drive_letter), p.ink));
        // Inventory's junction_active is merely is_reparse_point_path(orig).
        // Do not upgrade this observation to a verified junction or correct target.
        rows.push((
            AppMoveEvidence,
            if app.junction_active {
                "لوحظ Reparse Point في المسار الأصلي في الجرد. النوع والوجهة وصحة التشغيل غير مؤكّدة."
            } else {
                "لم تُرصد علامة إعادة توجيه في الجرد؛ السجل وحده لا يثبت وجود الوصلة."
            }
            .into(),
            p.warning_fg,
        ));
    }
    rows
}

fn appmove_selected_target(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
    enabled: bool,
) -> (f32, bool) {
    use TransferTextRole::*;
    let p = b.p;
    let (next, title_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        AppMoveHeading,
        "١. حرف وجهة النقل المقترح",
        p.ink,
    );
    y = next;
    let(next,policy_ok)=cleaner_heading(b,x,y,w,AppMoveScope,
        "سياسة النقل هنا تسمح بالوجهة G: فقط. الحرف لا يثبت هوية القرص أو توفره للكتابة. اختيار الوجهة لا ينقل أي شيء ولا يؤكد صلاحيتها.",p.muted);
    y = next;
    let loaded = state.drives_loaded && !state.drives_busy;
    let valid_letter = |s: &str| s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic();
    let current = state
        .drives
        .iter()
        .filter(|d| {
            valid_letter(&d.letter) && d.letter.eq_ignore_ascii_case(&state.appmove_target_drive)
        })
        .collect::<Vec<_>>();
    let unique = current.len() == 1 && loaded;
    let (next, selected_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        AppMoveDrive,
        &format!("{}:", state.appmove_target_drive),
        p.ink,
    );
    y = next;
    let (next, status_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        AppMoveStatus,
        if !loaded {
            "قائمة الأقراص الحالية غير مؤكّدة."
        } else if !unique {
            "حرف الوجهة غير ظاهر بشكل منفرد في آخر قائمة."
        } else if !state.appmove_target_drive.eq_ignore_ascii_case("G") {
            "الحرف المختار مش وجهة مسموحة للنقل."
        } else {
            "الحرف G ظاهر في آخر قائمة؛ لا يثبت هوية أو صلاحية القرص."
        },
        if unique { p.muted } else { p.warning_fg },
    );
    y = next;
    let mut capacity_ok = true;
    if unique {
        let d = current[0];
        if d.total_bytes == 0 || d.free_bytes > d.total_bytes {
            let (next, ok) = cleaner_heading(
                b,
                x,
                y,
                w,
                AppMoveStatus,
                "المساحة المتاحة على الوجهة غير معروفة.",
                p.muted,
            );
            y = next;
            capacity_ok &= ok;
        } else {
            let (next, ok) = cleaner_heading(
                b,
                x,
                y,
                w,
                AppMoveEvidence,
                "المتاح المبلّغ عنه على الوجهة (ليس ضمانًا للنقل)",
                p.muted,
            );
            y = next;
            capacity_ok &= ok;
            let (next, ok) = cleaner_heading(
                b,
                x,
                y,
                w,
                AppMoveExactBytes,
                &format!("{} B • {}", d.free_bytes, format_bytes_human(d.free_bytes)),
                p.ink,
            );
            y = next;
            capacity_ok &= ok;
        }
    }
    let ready = enabled && title_ok && policy_ok && selected_ok && status_ok && capacity_ok;
    let mut seen = std::collections::BTreeSet::new();
    for d in &state.drives {
        if !valid_letter(&d.letter) || !seen.insert(d.letter.to_ascii_uppercase()) {
            continue;
        }
        let active = d.letter.eq_ignore_ascii_case(&state.appmove_target_drive);
        let distinct = state
            .drives
            .iter()
            .filter(|other| other.letter.eq_ignore_ascii_case(&d.letter))
            .take(2)
            .count()
            == 1;
        let marker_ok = if active {
            let (next, ok) = cleaner_heading(
                b,
                x,
                y,
                w,
                AppMoveEvidence,
                "حرف الوجهة المختار في القائمة",
                p.ink,
            );
            y = next;
            ok
        } else {
            true
        };
        y = recovery_action(
            b,
            x,
            y,
            w,
            AppMoveDrive,
            &format!("{}:", d.letter),
            UiAction::SelectAppMoveTarget(d.letter.clone()),
            ready && loaded && !state.apps_busy && distinct && marker_ok,
            active,
        )
        .0;
    }
    (
        y,
        ready && unique && !state.apps_busy && state.appmove_target_drive.eq_ignore_ascii_case("G"),
    )
}

fn appmove_cancel_review(b: &mut Builder<'_>, x: f32, y: f32, w: f32, enabled: bool) -> f32 {
    recovery_action(
        b,
        x,
        y,
        w,
        TransferTextRole::AppMoveAction,
        "إلغاء المراجعة المحلية",
        UiAction::CancelMoveApp,
        enabled,
        false,
    )
    .0
}

fn build_measured_appmove_review(
    b: &mut Builder<'_>,
    state: &AppState,
    app: &DetectedApp,
    index: usize,
    target: &str,
    x: f32,
    mut y: f32,
    w: f32,
    enabled: bool,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let start = y;
    let (next, title_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        AppMoveHeading,
        "٣. مراجعة البرنامج والوجهة — قراءة فقط",
        p.ink,
    );
    y = next;
    let (next, name_ok) = cleaner_heading(b, x, y, w, AppMoveName, &path_display(&app.name), p.ink);
    y = next;
    if title_ok && name_ok {
        b.appmove_review_anchor = Some((index, Rect::new(x, start, w, y - start)));
    }
    let mut rows = appmove_path_rows(
        "المصدر كما ظهر في القائمة، مش تحقق من وجوده",
        app.install_path.to_str(),
        p,
    );
    rows.push((AppMoveEvidence, "حرف المصدر".into(), p.muted));
    rows.push((AppMoveDrive, format!("{}:", app.drive_letter), p.ink));
    rows.extend(appmove_path_rows(
        "المسار الاسمي المقترح للوجهة (مش مسار مؤكد)",
        Some(target),
        p,
    ));
    rows.push((AppMoveEvidence, "حرف الوجهة المقترح".into(), p.muted));
    rows.push((
        AppMoveDrive,
        format!("{}:", state.appmove_target_drive),
        p.ink,
    ));
    rows.extend(appmove_size_rows(app, p));
    rows.push((AppMoveStatus,"لا نختبر وجود المسار أو خلوّه أو أهلية النقل هنا. تنفيذ النقل غير متاح، ويلزم اختيار ومراجعة جديدة قبل أي عملية مستقبلية.".into(),p.warning_fg));
    y = cleaner_stacked_card(b, x, y, w, &rows, false).0;
    appmove_cancel_review(b, x, y, w, enabled)
}

fn build_measured_appmove_tab(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let fresh = b
        .transfer_measure
        .as_ref()
        .is_some_and(|ctx| ctx.allow_safety_actions);
    let (next, title_ok) = cleaner_heading(b, x, y, w, AppMovePageTitle, "نقل داخل الجهاز", p.ink);
    y = next;
    let(next,scope_ok)=cleaner_heading(b,x,y,w,AppMoveScope,
        "بين أقراص الكمبيوتر ده، مش ترحيل برامج لجهاز تاني. المراجعة هنا فقط؛ تحديث الجرد والنقل والاستعادة والإزالة والإصلاح غير متاحين في عرض النص المكبّر.",p.muted);
    y = next;
    let(next,limitation_ok)=cleaner_heading(b,x,y,w,AppMoveScope,
        "النقل المحلي يعتمد على NTFS Directory Junction. الجرد أو سجل النقل لا يثبت حفظ بيانات NTFS الإضافية والصلاحيات، أو عمل البرنامج وترخيصه، أو المساحة المحررة.",p.muted);
    y = next;
    let common = fresh && title_ok && scope_ok && limitation_ok && b.appmove_scope_ok;
    if !fresh {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            AppMoveStatus,
            "حجم النص غير مؤكّد. التحكم في المراجعة غير متاح مؤقتًا.",
            p.warning_fg,
        )
        .0;
    }
    for sub in AppSubTab::ALL {
        let active = state.app_subtab == sub;
        let label = match sub {
            AppSubTab::Move => "نقل البرامج",
            AppSubTab::UnusedAndManage => "استخدام البرامج",
            AppSubTab::PersonalFolders => "مجلداتك",
        };
        let caption = if active {
            format!("{label} • التبويب الحالي")
        } else {
            label.into()
        };
        y = recovery_action(
            b,
            x,
            y,
            w,
            AppMoveAction,
            &caption,
            UiAction::SetAppSubTab(sub),
            common,
            active,
        )
        .0;
    }
    let (next, target_ok) = appmove_selected_target(b, state, x, y, w, common);
    y = next;
    if state.apps_busy {
        y=cleaner_heading(b,x,y,w,AppMoveStatus,"عملية أو تجهيز قائمة قيد المعالجة؛ القائمة والمراجعة السابقة مخفية. نوع الطلب ونتيجته لسه غير مؤكّدين هنا.",p.muted).0;
        if state.pending_move_idx.is_some() {
            y = cleaner_heading(
                b,
                x,
                y,
                w,
                AppMoveEvidence,
                "إلغاء المراجعة المحلية لا يوقف طلبًا جاريًا.",
                p.muted,
            )
            .0;
            y = appmove_cancel_review(b, x, y, w, common);
        }
        return y;
    }
    let mut status_ok = true;
    if let Some(status) = &state.appmove_status {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            AppMoveEvidence,
            "آخر رسالة وصلت من المحرك (ليست إثباتًا للتشغيل أو تحرير المساحة):",
            p.muted,
        )
        .0;
        let (next, ok) = appmove_status_card(b, x, y, w, status);
        y = next;
        status_ok &= ok;
    }
    if !state.apps_loaded {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            AppMoveStatus,
            "قائمة البرامج والمجلدات لسه ما وصلتش. لا تبدأ عملية اكتشاف من عرض النص المكبّر.",
            p.muted,
        )
        .0;
        if state.pending_move_idx.is_some() {
            y = appmove_cancel_review(b, x, y, w, common);
        }
        return y;
    }
    match state.app_subtab {
        AppSubTab::UnusedAndManage => return build_measured_app_usage(b, state, x, y, w),
        AppSubTab::PersonalFolders => {
            return build_measured_personal_folders(b, state, x, y, w, target_ok)
        }
        AppSubTab::Move => {}
    }
    let (next, list_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        AppMoveHeading,
        "٢. البرامج المتاحة في القائمة للمراجعة",
        p.ink,
    );
    y = next;
    const CAP: usize = 200;
    let count = state.apps.len().min(CAP);
    let (next, count_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        AppMoveStatus,
        &format!(
            "المعروض: {count} من {} عنصر في القائمة التي وصلت{}",
            state.apps.len(),
            if state.apps.len() > CAP {
                " (حد العرض)"
            } else {
                ""
            }
        ),
        p.muted,
    );
    y = next;
    if count == 0 {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            AppMoveStatus,
            "مفيش برامج متاحة للنقل في القائمة دي؛ مش دليل على عدم وجود برامج بالجهاز.",
            p.muted,
        )
        .0;
    }
    let mut ids = state
        .apps
        .iter()
        .take(CAP)
        .map(|a| (a.id.as_str(), 0usize))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut paths = state
        .apps
        .iter()
        .take(CAP)
        .filter_map(|a| {
            a.install_path
                .to_str()
                .map(|s| (s.to_ascii_lowercase(), 0usize))
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    for a in &state.apps {
        if let Some(n) = ids.get_mut(a.id.as_str()) {
            *n = (*n + 1).min(2);
        }
        if let Some(n) = a
            .install_path
            .to_str()
            .and_then(|s| paths.get_mut(&s.to_ascii_lowercase()))
        {
            *n = (*n + 1).min(2);
        }
    }
    let mut pending_rendered = false;
    for (index, app) in state.apps.iter().take(CAP).enumerate() {
        let selected = state.pending_move_idx == Some(index);
        let proposed =
            appmove_literal_proposal(&app.name, &app.drive_letter, &state.appmove_target_drive);
        let path_ok = app.install_path.to_str().is_some_and(|raw| {
            appmove_literal_drive(raw).is_some_and(|d| d.eq_ignore_ascii_case(&app.drive_letter))
                && app
                    .original_drive_letter
                    .eq_ignore_ascii_case(&app.drive_letter)
                && paths.get(&raw.to_ascii_lowercase()) == Some(&1)
        });
        let identity_ok = !app.id.is_empty() && ids.get(app.id.as_str()) == Some(&1) && path_ok;
        let review_ok = identity_ok
            && app.is_movable
            && !app.is_moved
            && !app.is_running
            && proposed.is_some()
            && state.appmove_target_drive.eq_ignore_ascii_case("G")
            && !app
                .drive_letter
                .eq_ignore_ascii_case(&state.appmove_target_drive);
        let mut rows = appmove_identity_rows(app, p);
        if !app.is_moved {
            let reason = if app
                .drive_letter
                .eq_ignore_ascii_case(&state.appmove_target_drive)
            {
                "البرنامج على نفس الحرف المختار؛ ليس سجل نقل."
            } else if !app.is_movable {
                "القائمة لا تصنّف هذا البرنامج مرشّحًا للنقل."
            } else if app.is_running {
                "البرنامج مرصود كقيد التشغيل في القائمة."
            } else if !identity_ok {
                "هوية البرنامج أو مسار المصدر غير مؤكّدين بشكل منفرد."
            } else if !state.appmove_target_drive.eq_ignore_ascii_case("G") {
                "الحرف المختار غير مسموح للنقل."
            } else if proposed.is_none() {
                "الاسم النهائي لمجلد الوجهة غير متاح كاسم حرفي مطابق؛ لا نعرض مسارًا غير مؤكّد."
            } else if !target_ok {
                "الوجهة لم تُثبت في القائمة الحالية بما يسمح بمراجعة الاختيار."
            } else {
                "مرشّح للمراجعة فقط، وليس إذنًا للنقل."
            };
            rows.push((AppMoveStatus, reason.into(), p.muted));
            if let Some(reason) = &app.block_reason_ar {
                rows.push((AppMoveEvidence, reason.clone(), p.warning_fg));
            }
        } else {
            rows.push((
                AppMoveStatus,
                "استعادة البرنامج غير متاحة في عرض النص المكبّر.".into(),
                p.warning_fg,
            ));
        }
        if selected {
            rows.push((
                AppMoveStatus,
                "البرنامج المختار للمراجعة المحلية".into(),
                p.accent_ink,
            ));
        }
        let (next, rect) = cleaner_stacked_card(b, x, y, w, &rows, selected);
        y = next;
        let allowed =
            common && target_ok && status_ok && list_ok && count_ok && review_ok && rect.is_some();
        if allowed {
            let (next, ok) = recovery_action(
                b,
                x,
                y,
                w,
                AppMoveAction,
                &format!("راجع النقل: {}", path_display(&app.name)),
                UiAction::RequestMoveApp(index),
                true,
                false,
            );
            y = next;
            if ok {
                b.appmove_review_bindings.push(AppMoveReviewBinding {
                    index,
                    id: app.id.clone(),
                    name: app.name.clone(),
                    path: app.install_path.clone(),
                    source_drive: app.drive_letter.clone(),
                    target_drive: state.appmove_target_drive.clone(),
                    size_origin: app.size_origin,
                    size_bytes: app.size_bytes,
                    file_count: app.file_count,
                });
            }
        }
        if selected && review_ok && rect.is_some() && target_ok {
            pending_rendered = true;
            y = build_measured_appmove_review(
                b,
                state,
                app,
                index,
                proposed.as_deref().unwrap(),
                x,
                y,
                w,
                common,
            );
        }
    }
    if state.pending_move_idx.is_some() && !pending_rendered {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            AppMoveStatus,
            "المراجعة السابقة خارج نطاق القائمة أو لم تعد مؤكّدة. لا يوجد اختيار صالح للتنفيذ.",
            p.warning_fg,
        )
        .0;
        y = appmove_cancel_review(b, x, y, w, common);
    }
    y
}

fn build_measured_app_usage(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let unused = state
        .all_apps
        .iter()
        .filter(|a| a.usage_status.is_unused_candidate())
        .count();
    y = cleaner_heading(
        b,
        x,
        y,
        w,
        AppMoveHeading,
        &format!("مراجعة مؤشرات الاستخدام: {unused} مرشح في القائمة"),
        p.ink,
    )
    .0;
    y=cleaner_heading(b,x,y,w,AppMoveScope,"مؤشرات استخدام من ويندوز؛ غياب السجل ليس دليلًا على أن البرنامج غير مطلوب. لا نجمع أحجامًا مجهولة أو تقديرية كمساحة تتحرر. الإزالة والإصلاح غير متاحين.",p.muted).0;
    let rank = |status: AppUsageStatus| match status {
        AppUsageStatus::UnusedRecommendRemove => 0u8,
        AppUsageStatus::RarelyUsed => 1,
        AppUsageStatus::Unknown => 2,
        AppUsageStatus::Active => 3,
    };
    let mut order = (0..state.all_apps.len()).collect::<Vec<_>>();
    order.sort_by(|&a, &c| {
        rank(state.all_apps[a].usage_status)
            .cmp(&rank(state.all_apps[c].usage_status))
            .then_with(|| {
                state.all_apps[c]
                    .size_bytes
                    .cmp(&state.all_apps[a].size_bytes)
            })
    });
    let count = order.len().min(150);
    y = cleaner_heading(
        b,
        x,
        y,
        w,
        AppMoveStatus,
        &format!(
            "المعروض: {count} من {} عنصر في القائمة{}",
            order.len(),
            if order.len() > 150 {
                " (حد العرض)"
            } else {
                ""
            }
        ),
        p.muted,
    )
    .0;
    for i in order.into_iter().take(count) {
        let app = &state.all_apps[i];
        let mut rows = appmove_identity_rows(app, p);
        rows.push((
            AppMoveStatus,
            match app.usage_status {
                AppUsageStatus::UnusedRecommendRemove => {
                    "آخر استخدام مرصود قديم؛ للمراجعة فقط، وليس ترشيحًا للإزالة."
                }
                AppUsageStatus::RarelyUsed => "استخدام قليل حسب السجل؛ للمراجعة فقط.",
                AppUsageStatus::Active => "استخدام حديث حسب السجل.",
                AppUsageStatus::Unknown => "الاستخدام غير محدد؛ لا نستنتج عدم الاستخدام.",
            }
            .into(),
            p.muted,
        ));
        rows.push((
            AppMoveEvidence,
            match app.last_used_days {
                Some(days) if !app.usage_source.is_empty() => format!(
                    "آخر استخدام مرصود منذ {days} يوم • {}",
                    path_display(&app.usage_source)
                ),
                Some(days) => format!("عمر التثبيت المبلّغ عنه {days} يوم؛ لا يوجد سجل تشغيل مرصود."),
                None => "معلومات وقت الاستخدام غير متاحة.".into(),
            },
            p.muted,
        ));
        y = cleaner_stacked_card(b, x, y, w, &rows, false).0;
    }
    if count == 0 {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            AppMoveStatus,
            "مفيش بيانات استخدام معروضة في القائمة.",
            p.muted,
        )
        .0;
    }
    y
}

fn build_measured_personal_folders(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
    target_ok: bool,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    y = cleaner_heading(
        b,
        x,
        y,
        w,
        AppMoveHeading,
        "٢. المجلدات الشخصية ومواقعها الحالية",
        p.ink,
    )
    .0;
    y=cleaner_heading(b,x,y,w,AppMoveScope,"مراجعة المسارات فقط؛ النقل الفعلي للمجلدات غير متاح. الحجم وعدد الملفات المبلّغ عنهما قد يكونان ناقصين؛ الصفر لا يثبت فراغ المجلد.",p.muted).0;
    if state.personal_folders.is_empty() {
        return cleaner_heading(
            b,
            x,
            y,
            w,
            AppMoveStatus,
            "مفيش مجلدات شخصية معروضة في القائمة.",
            p.muted,
        )
        .0;
    }
    for folder in &state.personal_folders {
        let mut rows = vec![(AppMoveHeading, folder.name_ar.clone(), p.ink)];
        rows.extend(appmove_path_rows(
            "الموقع الحالي كما ظهر في القائمة",
            folder.current_path.to_str(),
            p,
        ));
        rows.push((AppMoveEvidence, "حرف المجلد المبلّغ عنه".into(), p.muted));
        rows.push((
            AppMoveDrive,
            if folder.drive_letter.is_empty() {
                "?".into()
            } else {
                format!("{}:", folder.drive_letter)
            },
            p.ink,
        ));
        rows.push((
            AppMoveEvidence,
            "الحجم المنطقي المبلّغ عنه؛ لا قياس للتخصيص أو المساحة القابلة للتحرير.".into(),
            p.muted,
        ));
        rows.push((
            AppMoveExactBytes,
            format!(
                "{} B • {}",
                folder.size_bytes,
                format_bytes_human(folder.size_bytes)
            ),
            p.ink,
        ));
        rows.push((
            AppMoveEvidence,
            format!("عدد الملفات المبلّغ عنها: {}", folder.file_count),
            p.muted,
        ));
        if folder.size_bytes == 0 || folder.file_count == 0 {
            rows.push((
                AppMoveStatus,
                "ورد صفر في الجرد؛ لا يثبت أن المجلد فارغ.".into(),
                p.muted,
            ));
        }
        if folder.is_moved {
            rows.push((
                AppMoveEvidence,
                "يُشير الجرد إلى إعادة توجيه أو حرف غير C؛ ليس سجل نقل مؤكدًا.".into(),
                p.muted,
            ));
        }
        if target_ok && !folder.is_moved {
            let proposed = folder.current_path.to_str().and_then(|raw| {
                appmove_folder_literal_proposal(
                    raw,
                    &folder.drive_letter,
                    &state.appmove_target_drive,
                )
            });
            rows.extend(appmove_path_rows(
                "المسار الاسمي المقترح للوجهة؛ ليس تأكيدًا",
                proposed.as_deref(),
                p,
            ));
        } else {
            rows.push((
                AppMoveEvidence,
                "مسار وجهة جديد غير مؤكّد هنا.".into(),
                p.muted,
            ));
        }
        y = cleaner_stacked_card(b, x, y, w, &rows, false).0;
    }
    y
}

fn build_appmove_tab(b: &mut Builder<'_>, state: &AppState, x: f32, mut y: f32, w: f32) -> f32 {
    if b.transfer_measure.is_some() {
        return build_measured_appmove_tab(b, state, x, y, w);
    }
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

    if let Some(ref status) = state.appmove_status {
        b.status_banner(Rect::new(x, y, w, 42.0), status);
        y += 54.0;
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
                &app.name,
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
        let (text, rtl) = if d.total_bytes == 0 {
            ("المساحة مش معروفة".into(), true)
        } else {
            (format_bytes_human(d.free_bytes), false)
        };
        b.text(
            text,
            Rect::new(x + 16.0, y + 36.0, 102.0, 19.0),
            11.5,
            TextWeight::Regular,
            p.muted,
            rtl,
            TextAlign::Left,
            VAlign::Center,
            false,
        );
        if d.total_bytes != 0 {
            b.text(
                "المتاح على الوجهة",
                Rect::new(x + 16.0, y + 14.0, 112.0, 19.0),
                10.5,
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

const APPMOVE_CONFIRM_HEIGHT: f32 = 152.0;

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
        &app.name,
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
    for (cell_x, label, drive) in [
        (x + w - 14.0 - half, "القرص الحالي", &app.drive_letter),
        (x + 14.0, "القرص الوجهة", &state.appmove_target_drive),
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
    b.button(
        Rect::new(x + 14.0, y + 108.0, 108.0, 34.0),
        "ابدأ النقل",
        p.accent,
        p.accent_hover,
        Color::WHITE,
        None,
        !state.apps_busy,
        UiAction::ConfirmMoveApp(idx),
    );
    b.button(
        Rect::new(x + 130.0, y + 108.0, 82.0, 34.0),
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

/// Enlarged Archive receipt/list evidence: use the existing typed state
/// receipts, not the intended next destination, and no pointer targets.
fn build_measured_archive_readouts(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> (f32, bool) {
    use TransferTextRole::*;
    let mut all_ok = true;
    let archive_restore = state.displayed_archive_restore();
    if let Some(receipt) = archive_restore.filter(|receipt| receipt.files_saved > 0) {
        let summary = format!("اتحفظ {} ملف.", receipt.files_saved);
        let destination = path_display(&receipt.destination.to_string_lossy());
        let rows = [
            SafetyText {
                role: Body,
                text: &summary,
            },
            SafetyText {
                role: RestoreReceiptProof,
                text: "بيانات الملفات طابقت بصماتها في الأرشيف قبل الحفظ.",
            },
            SafetyText {
                role: RestoreReceiptUnread,
                text: "الناتج ما اتقراش تاني.",
            },
            SafetyText {
                role: ArchivePathLabel,
                text: "مجلد الحفظ",
            },
            SafetyText {
                role: RestoreReceiptPath,
                text: &destination,
            },
        ];
        let (next, ok) = b.transfer_readout_card(x, y, w, &rows);
        y = next;
        all_ok &= ok;
    } else if archive_restore.is_some() {
        let (next, ok) = b.transfer_readout_card(
            x,
            y,
            w,
            &[SafetyText {
                role: Body,
                text: "مفيش ملفات مسجّلة للاستعادة.",
            }],
        );
        y = next;
        all_ok &= ok;
    } else if let Some(status) = state.displayed_transfer_status() {
        let role = if matches!(status.tone, StatusTone::Error | StatusTone::Warning) {
            RestoreNotice
        } else {
            Body
        };
        let (next, ok) = b.transfer_readout_card(
            x,
            y,
            w,
            &[SafetyText {
                role,
                text: &status.text,
            }],
        );
        y = next;
        all_ok &= ok;
    }
    if let Some(prefix) = state.displayed_archive_written_prefix() {
        let files = format!("ملفات اتكتبت قبل التوقف: {}", prefix.files_written);
        let bytes = format!("حجمها المنطقي: {} B", prefix.logical_bytes);
        let mut rows = vec![
            SafetyText {
                role: Body,
                text: &files,
            },
            SafetyText {
                role: Body,
                text: &bytes,
            },
        ];
        if prefix.files_written > 0 {
            rows.push(SafetyText {
                role: RestoreReceiptUnread,
                text: "الناتج ما اتقراش تاني.",
            });
        }
        let (next, ok) = b.transfer_readout_card(x, y, w, &rows);
        y = next;
        all_ok &= ok;
    }
    if let Some(path) = state.displayed_created_archive_path() {
        let display = path_display(&path.to_string_lossy());
        let rows = [
            SafetyText {
                role: ArchivePathLabel,
                text: "ملف النسخة اللي اتحفظ",
            },
            SafetyText {
                role: RestoreReceiptPath,
                text: &display,
            },
        ];
        let (next, ok) = b.transfer_readout_card(x, y, w, &rows);
        y = next;
        all_ok &= ok;
    }
    if let Some(bytes) = state.displayed_archive_logical_bytes() {
        let display = format!(
            "حجم الملفات المنطقي في آخر عملية: {}",
            format_bytes_human(bytes)
        );
        let (next, ok) = b.transfer_readout_card(
            x,
            y,
            w,
            &[SafetyText {
                role: Body,
                text: &display,
            }],
        );
        y = next;
        all_ok &= ok;
    }
    if let Some(notice) = state.displayed_archive_refresh_notice() {
        let (next, ok) = b.transfer_readout_card(
            x,
            y,
            w,
            &[SafetyText {
                role: RestoreNotice,
                text: &notice.text,
            }],
        );
        y = next;
        all_ok &= ok;
    }
    (y, all_ok)
}

fn build_transfer_tab(b: &mut Builder<'_>, state: &AppState, x: f32, mut y: f32, w: f32) -> f32 {
    let p = b.p;
    if b.transfer_measure.is_some() {
        use TransferTextRole::*;
        let refresh = UiAction::RefreshTransferHub;
        let rows = [
            SafetyText {
                role: PageTitle,
                text: "نسخ الملفات واستعادتها",
            },
            SafetyText {
                role: TransferScopeNotice,
                text: "مش لنقل ويندوز أو البرامج أو الإعدادات.",
            },
        ];
        let (next, ok) = b.transfer_measured_card(
            x,
            y,
            w,
            &rows,
            Some(SafetyAction {
                label: if state.transfer_subtab == TransferSubTab::BackupRestore {
                    "تحديث الأقراص"
                } else {
                    "تحديث القائمة"
                },
                action: &refresh,
                enabled: state.can_refresh_transfer_hub(),
            }),
            p.accent,
        );
        y = next;
        b.transfer_scope_ok &= ok;

        // Full-width measured tab targets avoid cramped fixed chips at
        // 225%; the active marker is itself a text readout, not color only.
        for sub in TransferSubTab::ALL {
            let active = state.transfer_subtab == sub;
            let rows = [SafetyText {
                role: TransferNavMarker,
                text: if active {
                    "التبويب المفتوح حاليًا"
                } else {
                    "انتقل للتبويب"
                },
            }];
            let identity = UiAction::SetTransferSubTab(sub);
            y = b.transfer_safety_card(
                x,
                y,
                w,
                &rows,
                SafetyAction {
                    label: sub.label_ar(),
                    action: &identity,
                    enabled: true,
                },
                if active { p.accent } else { p.accent_fill },
            );
        }
    } else {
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
                if active { p.accent } else { p.ghost_bg },
                if active {
                    p.accent_hover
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
    }

    let mut restore_readout_ok = true;
    if b.transfer_measure.is_some() {
        if state.transfer_subtab == TransferSubTab::BackupRestore {
            (y, restore_readout_ok) = build_measured_archive_readouts(b, state, x, y, w);
            b.transfer_scope_ok &= restore_readout_ok;
        } else if let Some(status) = state.displayed_transfer_status() {
            let (next, ok) = b.transfer_readout_card(
                x,
                y,
                w,
                &[SafetyText {
                    role: TransferTextRole::TransferStatusNotice,
                    text: &status.text,
                }],
            );
            y = next;
            b.transfer_scope_ok &= ok;
        }
    } else {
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
            b.status_banner(Rect::new(x, y, w, 42.0), status);
            y += 54.0;
        }
        if let Some(prefix) = state.displayed_archive_written_prefix() {
            let reread_note = prefix.files_written > 0;
            let card = Rect::new(x, y, w, if reread_note { 76.0 } else { 54.0 });
            b.card(card);
            for (idx, (label, value)) in [
                ("ملفات اتكتبت قبل التوقف", prefix.files_written.to_string()),
                ("حجمها المنطقي", format!("{} B", prefix.logical_bytes)),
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
                    "الناتج ما اتقراش تاني.",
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
            y = card.bottom() + 12.0;
        }
        if let Some(path) = state.displayed_created_archive_path() {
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
    }

    match state.transfer_subtab {
        TransferSubTab::BackupRestore => {
            // These are display paths only. The backend still chooses and validates all writes.
            let storage = Path::new(&state.storage_root_display);
            let list_dir = storage.join("backups");
            let candidate = state.archive_suggested_target();
            let reviewed = state.archive_reviewed_target();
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

            let (create_label, create_action) = if let Some(target) = reviewed {
                (
                    "إنشاء نسخة ملفات",
                    UiAction::CreatePersonalBackup(target.to_owned()),
                )
            } else {
                (
                    "اعتمد قرص الأرشيف",
                    UiAction::ConfirmArchiveTarget(candidate.unwrap_or_default().to_owned()),
                )
            };
            if b.transfer_measure.is_some() {
                use TransferTextRole::*;
                let target_label = if candidate.is_some() && reviewed.is_none() {
                    "مكان مقترح للنسخة"
                } else {
                    "مكان حفظ النسخة الجاية"
                };
                let target_path = preview_dirs
                    .as_ref()
                    .map(|(save_dir, _)| save_dir.to_string_lossy());
                let rows = [
                    SafetyText { role: CardTitle, text: "اعمل نسخة من ملفاتك" },
                    SafetyText { role: Body, text: "بيجمع الملفات اللي يقدر يقراها من المستندات وسطح المكتب والصور. انقل ملف النسخة بنفسك." },
                    SafetyText { role: ArchiveFidelityNote, text: "المحتوى الأساسي للملفات العادية بس. من غير تدفقات بيانات NTFS إضافية، أو تواريخ تعديل، أو مجلدات فاضية." },
                    SafetyText { role: ArchivePrivacyWarning, text: "ملف النسخة غير مشفّر. احفظه في مكان خاص." },
                    SafetyText { role: ArchivePathLabel, text: target_label },
                    SafetyText {
                        role: if target_path.is_some() { ArchivePath } else { Body },
                        text: target_path.as_deref().unwrap_or("مفيش وجهة محددة"),
                    },
                ];
                let action = SafetyAction {
                    label: if state.transfer_busy {
                        "جارٍ العمل..."
                    } else {
                        create_label
                    },
                    action: &create_action,
                    enabled: !state.transfer_busy && candidate.is_some(),
                };
                y = b.transfer_safety_card(x, y, w, &rows, action, p.accent);
            } else {
                const FIDELITY_ROW_H: f32 = 32.0;
                let hero = Rect::new(x, y, w, 150.0 + FIDELITY_ROW_H);
                b.card(hero);
                let right_line = |dy, h| Rect::new(x + 16.0, y + dy, w - 32.0, h);
                b.text(
                    "اعمل نسخة من ملفاتك",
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
                    "بيجمع الملفات اللي يقدر يقراها من المستندات وسطح المكتب والصور. انقل ملف النسخة بنفسك.",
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
                    "المحتوى الأساسي للملفات العادية بس. من غير تدفقات بيانات NTFS إضافية، أو تواريخ تعديل، أو مجلدات فاضية.",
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
                    "ملف النسخة غير مشفّر. احفظه في مكان خاص.",
                    right_line(76.0 + FIDELITY_ROW_H, 20.0),
                    12.0,
                    TextWeight::SemiBold,
                    p.warning_fg,
                    true,
                    TextAlign::Right,
                    VAlign::Center,
                    true,
                );
                b.text(
                    if candidate.is_some() && reviewed.is_none() {
                        "مكان مقترح للنسخة"
                    } else {
                        "مكان حفظ النسخة الجاية"
                    },
                    Rect::new(
                        hero.x + 192.0,
                        hero.y + 98.0 + FIDELITY_ROW_H,
                        hero.w - 208.0,
                        19.0,
                    ),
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
                        || "مفيش وجهة محددة".into(),
                        |(save_dir, _)| save_dir.to_string_lossy(),
                    ),
                    Rect::new(
                        hero.x + 192.0,
                        hero.y + 120.0 + FIDELITY_ROW_H,
                        hero.w - 208.0,
                        18.0,
                    ),
                    12.0,
                    TextWeight::Regular,
                    p.ink,
                    preview_dirs.is_none(),
                    TextAlign::Right,
                    VAlign::Center,
                    false,
                );
                b.button(
                    Rect::new(hero.x + 16.0, hero.y + 100.0 + FIDELITY_ROW_H, 160.0, 36.0),
                    if state.transfer_busy {
                        "جارٍ العمل..."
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
                y += hero.h + 12.0;
            }

            let count = state.backups.len();
            if b.transfer_measure.is_some() {
                use TransferTextRole::*;
                let guidance = if state.archive_refresh_pending() {
                    "جارٍ تحديث الأقراص وقائمة النسخ..."
                } else if !state.transfer_loaded && state.transfer_busy {
                    "جارٍ تحميل قائمة النسخ..."
                } else if count == 0 {
                    "مفيش نسخ ظاهرة في القائمة. دي بتدور في المجلد ده بس."
                } else if reviewed.is_none() {
                    "اعتمد قرص الأرشيف الأول. الملفات الموجودة مش هتتبدّل."
                } else {
                    "اختار نسخة من القائمة. لو ملف موجود في الوجهة، مش هيتستبدل."
                };
                let list_display = path_display(&list_dir.to_string_lossy());
                let heading_rows = [
                    SafetyText {
                        role: CardTitle,
                        text: "استعد من نسخة موجودة",
                    },
                    SafetyText {
                        role: Body,
                        text: guidance,
                    },
                    SafetyText {
                        role: ArchivePathLabel,
                        text: "مجلد قائمة النسخ",
                    },
                    SafetyText {
                        role: RestoreListPath,
                        text: &list_display,
                    },
                ];
                let (next, ok) = b.transfer_readout_card(x, y, w, &heading_rows);
                y = next;
                restore_readout_ok &= ok;

                // Bind the displayed proposed output to the same reviewed
                // drive passed to the existing RestoreBackup action, not a
                // suggested drive that may disappear during refresh.
                let reviewed_path = reviewed.map(|target| {
                    if cfg!(windows) {
                        PathBuf::from(format!(r"{}:\FaddaRestored", target.to_ascii_uppercase()))
                    } else {
                        storage.join("restored")
                    }
                });
                let destination_display = reviewed_path
                    .as_ref()
                    .map(|path| path_display(&path.to_string_lossy()));
                for bk in &state.backups {
                    let source_display = path_display(&bk.archive_path.to_string_lossy());
                    let size = format!("حجم ملف النسخة: {}", format_bytes_human(bk.archive_bytes));
                    let entry_count = format!("{} ملف مُسجّل", bk.entry_count);
                    let rows = [
                        SafetyText {
                            role: CardTitle,
                            text: &bk.label,
                        },
                        SafetyText {
                            role: RestoreArchiveSize,
                            text: &size,
                        },
                        SafetyText {
                            role: RestoreEntryCount,
                            text: &entry_count,
                        },
                        SafetyText {
                            role: RestoreNoReplacementWarning,
                            text: "لو ملف موجود في الوجهة، مش هيتستبدل.",
                        },
                        SafetyText {
                            role: RestoreSpaceWarning,
                            text: "المساحة المطلوبة للاستعادة مش مقاسة",
                        },
                        SafetyText {
                            role: RestoreSourceLabel,
                            text: "ملف النسخة اللي هنستعيد منه:",
                        },
                        SafetyText {
                            role: RestoreSourcePath,
                            text: &source_display,
                        },
                        SafetyText {
                            role: RestoreTargetLabel,
                            text: "وجهة الاستعادة المعتمدة:",
                        },
                        SafetyText {
                            role: if destination_display.is_some() {
                                RestoreTargetPath
                            } else {
                                Body
                            },
                            text: destination_display.as_deref().unwrap_or("مفيش وجهة معتمدة"),
                        },
                    ];
                    let identity = UiAction::RestoreBackup(
                        bk.archive_path.clone(),
                        reviewed.unwrap_or_default().to_owned(),
                    );
                    let action = SafetyAction {
                        label: "استعادة النسخة",
                        action: &identity,
                        enabled: !state.transfer_busy && reviewed.is_some() && restore_readout_ok,
                    };
                    y = b.transfer_safety_card(x, y, w, &rows, action, p.success_btn);
                }
            } else {
                let row_h = 74.0;
                let heading_h = if count == 0 { 108.0 } else { 130.0 };
                let card = Rect::new(x, y, w, heading_h + count as f32 * row_h);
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
                    if state.archive_refresh_pending() {
                        "جارٍ تحديث الأقراص وقائمة النسخ..."
                    } else if !state.transfer_loaded && state.transfer_busy {
                        "جارٍ تحميل قائمة النسخ..."
                    } else if count == 0 {
                        "مفيش نسخ ظاهرة في القائمة. دي بتدور في المجلد ده بس."
                    } else if reviewed.is_none() {
                        "اعتمد قرص الأرشيف الأول. الملفات الموجودة مش هتتبدّل."
                    } else {
                        "اختار نسخة من القائمة. لو ملف موجود في الوجهة، مش هيتستبدل."
                    },
                    right_line(38.0, 36.0),
                    13.0,
                    TextWeight::Regular,
                    p.muted,
                    true,
                    TextAlign::Right,
                    VAlign::Top,
                    true,
                );
                if count == 0 {
                    b.text(
                        list_dir.to_string_lossy(),
                        right_line(78.0, 20.0),
                        12.0,
                        TextWeight::Regular,
                        p.ink,
                        false,
                        TextAlign::Right,
                        VAlign::Center,
                        false,
                    );
                } else {
                    b.text(
                        preview_dirs.as_ref().map_or_else(
                            || "مفيش وجهة محددة".into(),
                            |(_, restore_dir)| restore_dir.to_string_lossy(),
                        ),
                        right_line(78.0, 20.0),
                        12.0,
                        TextWeight::Regular,
                        p.ink,
                        preview_dirs.is_none(),
                        TextAlign::Right,
                        VAlign::Center,
                        false,
                    );
                    b.text(
                        "المساحة المطلوبة للاستعادة مش مقاسة",
                        right_line(100.0, 18.0),
                        11.5,
                        TextWeight::Regular,
                        p.muted,
                        true,
                        TextAlign::Right,
                        VAlign::Center,
                        false,
                    );
                    let mut ry = card.y + heading_h;
                    for bk in &state.backups {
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
                            &bk.label,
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
                            bk.archive_path.to_string_lossy().as_ref(),
                            Rect::new(nx, ry + 34.0, nw, 18.0),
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
                }
                y += card.h + 12.0;
            }
        }
        TransferSubTab::LanTransfer => {
            if b.transfer_measure.is_some() {
                use TransferTextRole::*;
                let (next, ok) = b.transfer_readout_card(
                    x,
                    y,
                    w,
                    &[
                        SafetyText {
                            role: TransferStatusNotice,
                            text: LAN_RECEIVE_PAUSED_AR,
                        },
                        SafetyText {
                            role: Body,
                            text: "تقدر تعمل نسخة من ملفاتك أو تستعيدها من تبويب النسخ والاستعادة.",
                        },
                    ],
                );
                y = next;
                b.transfer_scope_ok &= ok;
            } else {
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
        }
        TransferSubTab::DataRescue => {
            if b.transfer_measure.is_some() {
                if let Some(target) = state.displayed_rescue_destination() {
                    let display = path_display(&target.to_string_lossy());
                    let rows = [
                        SafetyText {
                            role: TransferTextRole::RescuePathLabel,
                            text: "مجلد النسخة الأخيرة:",
                        },
                        SafetyText {
                            role: TransferTextRole::RescueTargetPath,
                            text: &display,
                        },
                    ];
                    let (next, ok) = b.transfer_readout_card(x, y, w, &rows);
                    y = next;
                    b.transfer_scope_ok &= ok;
                }
            } else {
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
            }
            let destination_visible = state.rescue_destination_visible();
            let source_is_destination = state.rescue_source_drive.eq_ignore_ascii_case("G");
            if b.transfer_measure.is_some() {
                use TransferTextRole::*;
                let source_listed = state.drives.iter().any(|drive| {
                    drive
                        .letter
                        .eq_ignore_ascii_case(&state.rescue_source_drive)
                });
                let source_text = format!("{}:", state.rescue_source_drive);
                let destination_message = if !destination_visible {
                    "قرص الحفظ G: غير متاح."
                } else if source_is_destination {
                    "اختار مصدر غير G: للحفظ."
                } else {
                    "الحفظ في مجلد جديد:"
                };
                let rows = [
                    SafetyText {
                        role: CardTitle,
                        text: "اختار قرص موصّل وافحصه",
                    },
                    SafetyText {
                        role: RescueSourceChoice,
                        text: "القرص المختار للفحص",
                    },
                    SafetyText {
                        role: if source_listed {
                            RescueScanSource
                        } else {
                            Body
                        },
                        text: if source_listed {
                            &source_text
                        } else {
                            "اختار قرص مصدر موجود قبل الفحص."
                        },
                    },
                    SafetyText {
                        role: RescueDestinationWarning,
                        text: destination_message,
                    },
                    SafetyText {
                        role: RescueDestinationRoot,
                        text: fadda_mover::RESCUE_DESTINATION_ROOT,
                    },
                ];
                let (next, ok) = b.transfer_readout_card(x, y, w, &rows);
                y = next;
                b.transfer_scope_ok &= ok;
                for drive in &state.drives {
                    let active = state
                        .rescue_source_drive
                        .eq_ignore_ascii_case(&drive.letter);
                    let identity = UiAction::SelectRescueSourceDrive(drive.letter.clone());
                    let label = format!("{}:", drive.letter);
                    let rows = [SafetyText {
                        role: RescueSourceChoice,
                        text: if active {
                            "القرص المختار حاليًا"
                        } else {
                            "اختار قرص المصدر"
                        },
                    }];
                    y = b.transfer_safety_card(
                        x,
                        y,
                        w,
                        &rows,
                        SafetyAction {
                            label: &label,
                            action: &identity,
                            enabled: !state.transfer_busy,
                        },
                        if active { p.accent } else { p.accent_fill },
                    );
                }
                let identity = UiAction::ScanOfflineDrive;
                // Re-show exact source and destination readouts adjacent to
                // Scan, rather than relying on a scrolled-away readout.
                let rows = [
                    SafetyText {
                        role: RescueSourceChoice,
                        text: "القرص المختار للفحص",
                    },
                    SafetyText {
                        role: if source_listed {
                            RescueScanSource
                        } else {
                            Body
                        },
                        text: if source_listed {
                            &source_text
                        } else {
                            "اختار قرص مصدر موجود قبل الفحص."
                        },
                    },
                    SafetyText {
                        role: RescueDestinationWarning,
                        text: destination_message,
                    },
                    SafetyText {
                        role: RescueDestinationRoot,
                        text: fadda_mover::RESCUE_DESTINATION_ROOT,
                    },
                ];
                y = b.transfer_safety_card(
                    x,
                    y,
                    w,
                    &rows,
                    SafetyAction {
                        label: if state.transfer_busy {
                            "العملية جارية…"
                        } else {
                            "فحص القرص"
                        },
                        action: &identity,
                        enabled: !state.transfer_busy && source_listed && ok,
                    },
                    p.accent,
                );
            } else {
                let scan_rect = Rect::new(x + 14.0, y + 14.0, 136.0, 36.0);
                let chip_w = 46.0;
                let chip_gap = 6.0;
                let chip_pitch = chip_w + chip_gap;
                let chip_right = x + w - 16.0;
                let drive_count = state.drives.len();
                // Keep the one-row arrangement only when every source target clears Scan.
                let inline_sources =
                    chip_right - drive_count as f32 * chip_pitch >= scan_rect.right();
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
            }

            let count = state.offline_profiles.len();
            let row_h = 62.0;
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
            if b.transfer_measure.is_some() && count == 0 {
                let (next, _) = b.transfer_readout_card(
                    x,
                    y,
                    w,
                    &[SafetyText {
                        role: TransferTextRole::Body,
                        text:
                            "وصّل قرص الجهاز المعطّل عبر SATA أو USB ثم اختر حرفه واضغط «فحص القرص»",
                    }],
                );
                y = next;
            } else if b.transfer_measure.is_some() {
                use TransferTextRole::*;
                let destination_message = if !destination_visible {
                    "قرص الحفظ G: غير متاح."
                } else if source_is_destination {
                    "اختار مصدر غير G: للحفظ."
                } else {
                    "الحفظ في مجلد جديد:"
                };
                for (i, entry) in state.offline_profiles.iter().enumerate() {
                    let source = entry.source_path.to_string_lossy();
                    let summary = format!(
                        "{} ({} ملف)",
                        format_bytes_human(entry.size_bytes),
                        entry.file_count
                    );
                    let mut rows = vec![
                        SafetyText {
                            role: RescueDestinationWarning,
                            text: destination_message,
                        },
                        SafetyText {
                            role: RescueDestinationRoot,
                            text: fadda_mover::RESCUE_DESTINATION_ROOT,
                        },
                        SafetyText {
                            role: Body,
                            text: &entry.folder_label_ar,
                        },
                        SafetyText {
                            role: Body,
                            text: &summary,
                        },
                        SafetyText {
                            role: RescueSourcePath,
                            text: &source,
                        },
                    ];
                    let target = previews[i].as_ref().map(|target| target.to_string_lossy());
                    if let Some(target) = target.as_deref() {
                        rows.push(SafetyText {
                            role: RescuePathLabel,
                            text: "مسار الحفظ المقصود:",
                        });
                        rows.push(SafetyText {
                            role: RescueTargetPath,
                            text: target,
                        });
                    }
                    let identity = UiAction::RescueOfflineProfile(i);
                    let action = SafetyAction {
                        label: "نسخ إلى G:",
                        action: &identity,
                        enabled: state.rescue_copy_target(entry).is_some(),
                    };
                    y = b.transfer_safety_card(x, y, w, &rows, action, p.success_btn);
                }
            } else {
                let preview_count = previews.iter().filter(|target| target.is_some()).count();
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
                            Rect::new(card.x + 140.0, ry, 140.0, row_h),
                            12.0,
                            TextWeight::SemiBold,
                            p.ink,
                            true,
                            TextAlign::Left,
                            VAlign::Center,
                            false,
                        );
                        let nx = card.x + 288.0;
                        let nw = (card.right() - 16.0 - nx).max(100.0);
                        b.text(
                            &entry.folder_label_ar,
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
                            entry.source_path.to_string_lossy().as_ref(),
                            Rect::new(nx, ry + 34.0, nw, 18.0),
                            11.0,
                            TextWeight::Regular,
                            p.muted,
                            false,
                            TextAlign::Right,
                            VAlign::Center,
                            false,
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
        }
        TransferSubTab::ProductKeys => {
            if b.transfer_measure.is_some() {
                use TransferTextRole::*;
                let (next, _) = b.transfer_readout_card(x,y,w,&[
                    SafetyText { role: CardTitle, text: "عرض مفاتيح التفعيل الموجودة، من غير نقل التفعيل." },
                    SafetyText { role: TransferStatusNotice, text: "إظهار أو تصدير المفاتيح غير متاح في عرض النص المكبّر حاليًا. قيم المفاتيح مخفية." },
                ]);
                y = next;
                if state.product_keys.is_empty() {
                    let (next, _) = b.transfer_readout_card(
                        x,
                        y,
                        w,
                        &[SafetyText {
                            role: Body,
                            text: "لم يُعثر على مفاتيح مخزّنة في السجل أو BIOS على هذا النظام",
                        }],
                    );
                    y = next;
                } else {
                    for key in &state.product_keys {
                        // In the enlarged pilot do not pass any key value,
                        // masked key, or reveal action to the measured renderer.
                        let rows = [
                            SafetyText {
                                role: ProductName,
                                text: &key.product_name,
                            },
                            SafetyText {
                                role: Body,
                                text: &key.source_ar,
                            },
                            SafetyText {
                                role: TransferStatusNotice,
                                text: "قيمة المفتاح مخفية.",
                            },
                        ];
                        let (next, _) = b.transfer_readout_card(x, y, w, &rows);
                        y = next;
                    }
                }
            } else {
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
    }

    y
}

const CARVED_SAVE_CAUTION_ROW_H: f32 = 40.0;

fn recovery_status_card(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    status: &StatusBanner,
) -> (f32, bool) {
    let Some((style, height)) =
        cleaner_measure(b, TransferTextRole::RecoveryStatus, &status.text, w - 28.0)
    else {
        return (cleaner_unavailable(b, x, y, w), false);
    };
    let rect = Rect::new(x, y, w, height + 12.0);
    let (bg, fg) = b.p.tone_colors(status.tone);
    b.fill_rounded(rect, 10.0, bg);
    b.stroke_rounded(rect, 10.0, 1.0, Color { a: 0.35, ..fg });
    cleaner_run(
        b,
        &status.text,
        Rect::new(x + 14.0, y + 6.0, w - 28.0, height),
        style,
        fg,
    );
    (rect.bottom() + 12.0, true)
}

fn recovery_action(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    role: TransferTextRole,
    label: &str,
    action: UiAction,
    enabled: bool,
    accent: bool,
) -> (f32, bool) {
    let p = b.p;
    let Some((style, height)) = cleaner_measure(b, role, label, w - 24.0) else {
        return (cleaner_unavailable(b, x, y, w), false);
    };
    let rect = Rect::new(x, y, w, (height + 12.0).max(40.0));
    if b.clip_rect
        .is_some_and(|clip| rect.h > clip.h || rect.w > clip.w)
    {
        return (cleaner_unavailable(b, x, y, w), false);
    }
    let fill = if !enabled {
        p.track
    } else if accent && (b.is_hovered(&action) || b.is_pressed(&action)) {
        p.accent_fill_hover
    } else if accent {
        p.accent_fill
    } else if b.is_hovered(&action) || b.is_pressed(&action) {
        p.ghost_hover
    } else {
        p.ghost_bg
    };
    b.fill_rounded(rect, 9.0, fill);
    if !accent {
        b.stroke_rounded(rect, 9.0, 1.0, p.border);
    }
    cleaner_run(
        b,
        label,
        Rect::new(x + 12.0, y + (rect.h - height) / 2.0, w - 24.0, height),
        style,
        if !enabled {
            p.muted
        } else if accent {
            Color::WHITE
        } else {
            p.ink
        },
    );
    cleaner_action_hit(b, rect, action, enabled);
    (rect.bottom() + 8.0, true)
}

fn recovery_path_rows(
    label: &str,
    raw: &str,
    p: Palette,
) -> Vec<(TransferTextRole, String, Color)> {
    use TransferTextRole::*;
    let mut rows = vec![
        (RecoveryHeading, label.into(), p.ink),
        (RecoveryPath, path_display(raw), p.ink),
    ];
    if let Some(order) = ordered_path_display(raw).filter(|v| v.contains('\n')) {
        rows.push((
            RecoveryEvidence,
            "مكونات المسار بالترتيب من الجذر، كل سطر جزء متتابع:".into(),
            p.muted,
        ));
        rows.push((RecoveryOrderedPath, order, p.muted));
    }
    rows
}

fn recovery_readout(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    value: &str,
    path: bool,
) -> f32 {
    let p = b.p;
    if value.is_empty() {
        return cleaner_heading(
            b,
            x,
            y,
            w,
            TransferTextRole::RecoveryStatus,
            "التفاصيل غير متاحة.",
            p.warning_fg,
        )
        .0;
    }
    let rows = if path {
        recovery_path_rows(label, value, p)
    } else {
        vec![
            (TransferTextRole::RecoveryHeading, label.into(), p.ink),
            (
                TransferTextRole::RecoveryEvidence,
                path_display(value),
                p.ink,
            ),
        ]
    };
    cleaner_stacked_card(b, x, y, w, &rows, false).0
}

fn build_measured_recovery_preview(
    b: &mut Builder<'_>,
    entry: &fadda_undelete::DeletedFileEntry,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    use fadda_undelete::PayloadLocation;
    use TransferTextRole::*;
    let p = b.p;
    let start = y;
    let (next, title_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        RecoveryHeading,
        "معاينة دليل الفحص (من النتيجة فقط)",
        p.ink,
    );
    y = next;
    let (next, name_ok) =
        cleaner_heading(b, x, y, w, RecoveryName, &path_display(&entry.name), p.ink);
    y = next;
    if title_ok && name_ok {
        b.recovery_preview = Some((entry.id.clone(), Rect::new(x, start, w, y - start)));
    }
    y = cleaner_heading(
        b,
        x,
        y,
        w,
        RecoveryEvidence,
        "دليل مخزّن في نتيجة الفحص؛ لا نفتح الملف ولا نقارن بالأصل.",
        p.muted,
    )
    .0;
    match &entry.payload {
        PayloadLocation::Resident(bytes) => {
            if bytes.is_empty() {
                y = cleaner_heading(
                    b,
                    x,
                    y,
                    w,
                    RecoveryEvidence,
                    "مفيش عيّنة بايتات للعرض.",
                    p.muted,
                )
                .0;
            } else {
                let (n, ok) = cleaner_heading(
                    b,
                    x,
                    y,
                    w,
                    RecoveryEvidence,
                    &format!(
                        "عيّنة ضمن النتيجة: {} من {} بايت. حد المعاينة 160 بايت.",
                        bytes.len().min(160),
                        bytes.len()
                    ),
                    p.muted,
                );
                y = n;
                if ok {
                    // Exact existing byte cap; one measured line at a time.
                    // No filesystem/reader or new source access.
                    for line in fadda_undelete::format_hex_preview(bytes, 160).lines() {
                        y = cleaner_heading(b, x, y, w, RecoverySampleLine, line, p.ink).0;
                    }
                }
            }
        }
        PayloadLocation::DataRuns(runs) => {
            y = cleaner_heading(
                b,
                x,
                y,
                w,
                RecoveryEvidence,
                &format!(
                    "امتدادات بيانات مبلّغ عنها: {}. لا توجد هنا عيّنة من محتواها.",
                    runs.len()
                ),
                p.muted,
            )
            .0;
        }
        PayloadLocation::CarvedSpan { byte_length, .. } => {
            y = cleaner_heading(
                b,
                x,
                y,
                w,
                RecoveryEvidence,
                "دليل توقيع محتمل؛ طول المقطع المقدّر فقط. حجم واسم ومسار الملف الأصلي غير معروفة.",
                p.muted,
            )
            .0;
            y = cleaner_heading(
                b,
                x,
                y,
                w,
                RecoveryExactBytes,
                &format!("{byte_length} B"),
                p.ink,
            )
            .0;
        }
        PayloadLocation::Missing => {
            y = cleaner_heading(
                b,
                x,
                y,
                w,
                RecoveryEvidence,
                "لا تتوفر بيانات قابلة للمعاينة.",
                p.muted,
            )
            .0;
        }
    }
    y
}

fn build_measured_recovery_tab(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    use fadda_undelete::PayloadLocation;
    use TransferTextRole::*;
    let p = b.p;
    let fresh = b
        .transfer_measure
        .as_ref()
        .is_some_and(|ctx| ctx.allow_safety_actions);
    let (next, title_ok) = cleaner_heading(b, x, y, w, RecoveryPageTitle, "استعادة المحذوف", p.ink);
    y = next;
    let (next, scope_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        RecoveryScope,
        if state.undelete_subtab == UndeleteSubTab::Recovery {
            "مراجعة بيانات نتيجة الفحص فقط في عرض النص المكبّر. لا يبدأ فحص ولا حفظ ولا طلب صلاحيات من هنا."
        } else {
            "مراجعة معلومات الحماية وصحة الأقراص فقط في عرض النص المكبّر. لا يبدأ فحص ولا حفظ ولا طلب صلاحيات من هنا."
        },
        p.muted,
    );
    y = next;
    let common = fresh && title_ok && scope_ok && b.recovery_scope_ok;
    if !fresh {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            RecoveryStatus,
            "حجم النص غير مؤكّد. الاختيار والتحكم غير متاحين مؤقتًا.",
            p.warning_fg,
        )
        .0;
    }
    for sub in UndeleteSubTab::ALL {
        let label = if sub == UndeleteSubTab::Recovery {
            "استعادة الملفات"
        } else {
            sub.label_ar()
        };
        let active = state.undelete_subtab == sub;
        let caption = if active {
            format!("{label} • التبويب الحالي")
        } else {
            label.to_owned()
        };
        y = recovery_action(
            b,
            x,
            y,
            w,
            RecoveryAction,
            &caption,
            UiAction::SetUndeleteSubTab(sub),
            common,
            active,
        )
        .0;
    }
    if state.undelete_subtab == UndeleteSubTab::Protection {
        return build_measured_protection(b, state, x, y, w);
    }
    if state.undelete_subtab == UndeleteSubTab::DiskHealth {
        return build_measured_disk_health(b, state, x, y, w);
    }
    let (next, source_ok) =
        cleaner_heading(b, x, y, w, RecoveryHeading, "١. المصدر ونطاق الفحص", p.ink);
    y = next;
    let(next,choice_ok)=cleaner_heading(b,x,y,w,RecoveryScope,
        "اختيار حرف مصدر مختلف يمسح المراجعة السابقة، وقد يغيّر اقتراح وجهة الحفظ. الحرف وحده مش دليل على هوية القرص.",p.muted);
    y = next;
    let selected_label = format!("{}:", state.undelete_source_drive);
    let (next, selected_ok) =
        cleaner_heading(b, x, y, w, RecoverySourceLetter, &selected_label, p.ink);
    y = next;
    let loaded = state.drives_loaded && !state.drives_busy;
    let valid_letter =
        |letter: &str| letter.len() == 1 && letter.as_bytes()[0].is_ascii_alphabetic();
    let mut seen = std::collections::BTreeSet::new();
    let selected_listed = state.drives.iter().any(|d| {
        valid_letter(&d.letter) && d.letter.eq_ignore_ascii_case(&state.undelete_source_drive)
    });
    let source_message = if !loaded {
        "قائمة حروف الأقراص الحالية غير مؤكدة. لا تختار من قائمة افتراضية."
    } else if !selected_listed {
        "الحرف المحدد غير موجود في آخر قائمة وصلت لنا. مفيش دليل على مصدر متصل."
    } else {
        "الحروف من آخر قائمة أقراص وصلت لنا؛ لا تثبت هوية القرص."
    };
    let (next, list_ok) = cleaner_heading(b, x, y, w, RecoveryStatus, source_message, p.muted);
    y = next;
    for drive in &state.drives {
        if !valid_letter(&drive.letter) || !seen.insert(drive.letter.to_ascii_uppercase()) {
            continue;
        }
        let active = drive
            .letter
            .eq_ignore_ascii_case(&state.undelete_source_drive);
        let marker_ok = if active {
            let (next, ok) = cleaner_heading(
                b,
                x,
                y,
                w,
                RecoveryEvidence,
                "حرف المصدر المحدد في القائمة",
                p.ink,
            );
            y = next;
            ok
        } else {
            true
        };
        y = recovery_action(
            b,
            x,
            y,
            w,
            RecoverySourceLetter,
            &format!("{}:", drive.letter),
            UiAction::SelectUndeleteSource(drive.letter.clone()),
            common
                && source_ok
                && choice_ok
                && selected_ok
                && list_ok
                && marker_ok
                && loaded
                && !state.undelete_busy(),
            active,
        )
        .0;
    }
    y = cleaner_heading(
        b,
        x,
        y,
        w,
        RecoveryScope,
        "فحص سريع: يبحث عن آثار الملفات في سجلات نظام الملفات؛ البيانات قد تكون ناقصة أو غير مؤكدة.",
        p.ink,
    )
    .0;
    y=cleaner_heading(b,x,y,w,RecoveryScope,"فحص أعمق: يبحث عن تواقيع ومقاطع محتملة؛ الاسم والمسار الأصلي والحجم الأصلي غير معروفة. استعادة بعد الفورمات غير مدعومة.",p.ink).0;
    y = cleaner_heading(
        b,
        x,
        y,
        w,
        RecoveryStatus,
        "بدء الفحص السريع والأعمق وقراءة القرص الخام غير متاحين في عرض النص المكبّر.",
        p.warning_fg,
    )
    .0;
    if state.undelete_busy() {
        let (label, frozen) = match state.undelete_activity.as_ref() {
            Some(UndeleteActivity::Scan { source_drive }) => (
                "طلب فحص القرص للقراءة فقط قيد المعالجة",
                Some((format!("{source_drive}:"), false)),
            ),
            Some(UndeleteActivity::Save { destination }) => (
                "طلب حفظ الملفات المختارة قيد المعالجة",
                destination.to_str().map(|s| (s.to_owned(), true)),
            ),
            Some(UndeleteActivity::ByteBackup { source_drive }) => (
                "طلب إنشاء صورة خام قيد المعالجة",
                Some((format!("{source_drive}:"), false)),
            ),
            Some(UndeleteActivity::DiskHealth) => ("طلب قراءة مؤشرات القرص قيد المعالجة", None),
            Some(UndeleteActivity::VaultSnapshot) => ("طلب نسخ للخزنة قيد المعالجة", None),
            _ => ("عملية أخرى قيد المعالجة", None),
        };
        y = cleaner_heading(b, x, y, w, RecoveryStatus, label, p.ink).0;
        if let Some((value, path)) = frozen {
            if path {
                y = recovery_readout(b, x, y, w, "النطاق الثابت للطلب الجاري", &value, true);
            } else {
                y = cleaner_heading(
                    b,
                    x,
                    y,
                    w,
                    RecoveryHeading,
                    "النطاق الثابت للطلب الجاري",
                    p.ink,
                )
                .0;
                y = cleaner_heading(b, x, y, w, RecoverySourceLetter, &value, p.ink).0;
            }
        } else if matches!(state.undelete_activity, Some(UndeleteActivity::Save { .. })) {
            y = cleaner_heading(
                b,
                x,
                y,
                w,
                RecoveryStatus,
                "تعذّر عرض وجهة الطلب بدقة.",
                p.warning_fg,
            )
            .0;
        }
        return cleaner_heading(
            b,
            x,
            y,
            w,
            RecoveryScope,
            "النتائج السابقة والاختيارات مخفية لحد انتهاء العملية.",
            p.muted,
        )
        .0;
    }
    let mut status_ok = true;
    if let Some(status) = state
        .undelete_status
        .as_ref()
        .filter(|_| state.undelete_report.is_none() || state.scoped_undelete_report().is_some())
    {
        let (next, ok) = recovery_status_card(b, x, y, w, status);
        y = next;
        status_ok &= ok;
        if let Some(details) = state.visible_recovery_save_details() {
            if let Some(error) = &details.first_error {
                y = recovery_readout(b, x, y, w, "سبب تعذّر الحفظ", error, false);
            }
            if let Some(name) = &details.single_saved_name {
                y = cleaner_heading(
                    b,
                    x,
                    y,
                    w,
                    RecoveryHeading,
                    "اسم النسخة المحفوظة كما سُجّل",
                    p.ink,
                )
                .0;
                y = cleaner_heading(b, x, y, w, RecoveryName, &path_display(name), p.ink).0;
            }
            if let Some(destination) = &details.destination {
                if let Some(raw) = destination.to_str() {
                    y = recovery_readout(
                        b,
                        x,
                        y,
                        w,
                        "المجلد الذي اخترته للطلب السابق (ليس إثباتًا لمحتوى النسخة)",
                        raw,
                        true,
                    );
                } else {
                    y = cleaner_heading(
                        b,
                        x,
                        y,
                        w,
                        RecoveryStatus,
                        "تعذّر عرض وجهة الطلب السابق بدقة.",
                        p.warning_fg,
                    )
                    .0;
                }
            }
        }
    }
    let (next, results_ok) =
        cleaner_heading(b, x, y, w, RecoveryHeading, "٢. مراجعة نتائج الفحص", p.ink);
    y = next;
    let Some(report) = state.scoped_undelete_report() else {
        let text = if state.undelete_report.is_some() {
            "نتيجة متاحة لحرف مصدر مختلف؛ لم تُعرض."
        } else if state
            .undelete_status
            .as_ref()
            .is_some_and(|s| s.tone == StatusTone::Error)
        {
            "نتائج الفحص مش متاحة للعرض."
        } else {
            "لسه مفيش نتيجة فحص لحرف المصدر الحالي."
        };
        return cleaner_heading(b, x, y, w, RecoveryStatus, text, p.muted).0;
    };
    let (next, method_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        RecoveryScope,
        match report.scan_source {
            ScanSource::QuickMft => {
                "نوع النتيجة: فحص سريع. آثار الاسم والمسار والحجم المبلّغ عنها مش إثباتًا للأصل."
            }
            ScanSource::DeepCarve => {
                "نوع النتيجة: فحص أعمق (مقاطع محتملة). الحجم والاسم والمسار الأصلي غير معروفة."
            }
        },
        p.muted,
    );
    y = next;
    let (note, coverage_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        RecoveryEvidence,
        if report.scope_note_ar.is_empty() {
            "حدود الفحص غير مسجّلة."
        } else {
            &report.scope_note_ar
        },
        p.muted,
    );
    y = note;
    let(next,counts_ok)=cleaner_heading(b,x,y,w,RecoveryStatus,
        &format!("وحدات الفحص المبلّغ عنها: {} • محتملة: {} • جزئية أو غير مؤكّدة: {} • غير متاحة: {}. اكتمال الفحص وأصالة المحتوى غير مؤكّدين.",
            report.records_or_clusters_scanned,report.recoverable_count,report.partial_count,report.unrecoverable_count),p.muted);
    y = next;
    let enabled = common && status_ok && results_ok && method_ok && coverage_ok && counts_ok;
    for filter in UndeleteCategoryFilter::ALL {
        let active = state.undelete_filter == filter;
        let label = if active {
            format!("{} • التصنيف الحالي", filter.label_ar())
        } else {
            filter.label_ar().to_owned()
        };
        y = recovery_action(
            b,
            x,
            y,
            w,
            RecoveryAction,
            &label,
            UiAction::SetUndeleteFilter(filter),
            enabled,
            active,
        )
        .0;
    }
    let visible = state.visible_undelete_entries().collect::<Vec<_>>();
    let selected = visible
        .iter()
        .filter(|file| state.selected_undelete_ids.contains(&file.id))
        .count();
    let cap = crate::state::UNDELETE_VISIBLE_CAP;
    let (next, count_ok) = cleaner_heading(
        b,
        x,
        y,
        w,
        RecoveryStatus,
        &format!(
            "للمراجعة: {} مرشّح{} • المختار من المعروض: {selected}",
            visible.len(),
            if visible.len() == cap {
                " (حد العرض)"
            } else {
                ""
            }
        ),
        p.ink,
    );
    y = next;
    y=cleaner_heading(b,x,y,w,RecoveryScope,"الاختيار للمراجعة فقط. اختيار وجهة الحفظ والحفظ غير متاحين في عرض النص المكبّر؛ لا يُثبت الحرف أن الوجهة على قرص آخر.",p.warning_fg).0;
    y = recovery_readout(
        b,
        x,
        y,
        w,
        "مجلد الحفظ المقترح حاليًا (غير معتمد في هذا العرض)",
        &state.undelete_dest_dir,
        true,
    );
    if let Some(notice) = state.undelete_picker_notice {
        y = cleaner_heading(b, x, y, w, RecoveryStatus, notice, p.warning_fg).0;
    }
    if visible.is_empty() {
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
            "الفحص لقى نتائج، بس مفيش عناصر متاحة للمراجعة."
        } else {
            "مفيش نتائج معروضة. اكتمال الفحص مش مؤكّد."
        };
        return cleaner_heading(b, x, y, w, RecoveryStatus, message, p.muted).0;
    }
    let mut ids = visible
        .iter()
        .map(|file| (file.id.as_str(), 0usize))
        .collect::<std::collections::BTreeMap<_, _>>();
    for entry in &report.files {
        if entry
            .source_drive
            .eq_ignore_ascii_case(&state.undelete_source_drive)
        {
            if let Some(count) = ids.get_mut(entry.id.as_str()) {
                *count = (*count + 1).min(2);
            }
        }
    }
    let mut all_ok = enabled && count_ok;
    for file in visible.iter().copied() {
        if file.scan_source != report.scan_source {
            y = cleaner_heading(
                b,
                x,
                y,
                w,
                RecoveryStatus,
                "مرشّح من نوع فحص مختلف؛ لم تُعرض بياناته أو اختيارُه.",
                p.warning_fg,
            )
            .0;
            all_ok = false;
            continue;
        }
        let deep = file.scan_source == ScanSource::DeepCarve;
        let checked = state.selected_undelete_ids.contains(&file.id);
        let id_ok = !file.id.is_empty()
            && ids.get(file.id.as_str()) == Some(&1)
            && !file.name.trim().is_empty()
            && (!deep || file.original_path.is_none());
        let name = path_display(&file.name);
        let mut rows = vec![
            (
                RecoveryEvidence,
                if deep {
                    "اسم تحليلي للمقطع؛ الاسم الأصلي غير معروف."
                } else {
                    "اسم مرصود من آثار الفحص السريع؛ الاسم الأصلي غير مؤكّد."
                }
                .into(),
                p.muted,
            ),
            (RecoveryName, name.clone(), p.ink),
        ];
        if !deep {
            if let Some(path) = file.original_path.as_deref().filter(|v| !v.is_empty()) {
                rows.extend(recovery_path_rows(
                    "مسار مرصود أو معاد بناؤه؛ المسار الأصلي غير مؤكّد",
                    path,
                    p,
                ));
            } else {
                rows.push((RecoveryEvidence, "المسار الأصلي غير معروف.".into(), p.muted));
            }
        } else {
            rows.push((
                RecoveryEvidence,
                "المسار الأصلي غير معروف؛ لا نعرض المقطع كملف أصلي.".into(),
                p.muted,
            ));
        }
        rows.extend([
            (
                RecoveryEvidence,
                if deep {
                    "طول المقطع المبلّغ عنه (تقديري؛ الحجم الأصلي غير معروف)"
                } else {
                    "الحجم المنطقي المبلّغ عنه (مش عدد بايتات محفوظة)"
                }
                .into(),
                p.muted,
            ),
            (
                RecoveryExactBytes,
                format!(
                    "{} B • {}",
                    file.size_bytes,
                    format_bytes_human(file.size_bytes)
                ),
                p.ink,
            ),
            (
                RecoveryEvidence,
                match file.recoverability {
                    Recoverability::Recoverable if deep => {
                        "مقطع غير مؤكّد؛ مش دليل على الملف الأصلي."
                    }
                    Recoverability::Recoverable => "استرجاع محتمل؛ بلا ضمان لسلامة المحتوى.",
                    Recoverability::PartiallyOverwritten => "جزئي أو غير مؤكّد؛ لا نثبت مقدار التلف.",
                    Recoverability::Unrecoverable => "غير متاح للحفظ من نتائج الفحص.",
                }
                .into(),
                p.warning_fg,
            ),
            (
                RecoveryEvidence,
                match &file.payload {
                    PayloadLocation::Resident(bytes) if !bytes.is_empty() => {
                        "عيّنة بايتات موجودة ضمن النتيجة، مش إثبات لمحتوى الملف الأصلي."
                    }
                    PayloadLocation::Resident(_) => "مفيش عيّنة بايتات للعرض.",
                    PayloadLocation::DataRuns(_) => {
                        "معلومات مواقع بيانات فقط، من غير قراءة المحتوى هنا."
                    }
                    PayloadLocation::CarvedSpan { .. } => {
                        "معلومات عن مقطع محتمل، مش إثبات لمحتوى الملف الأصلي."
                    }
                    PayloadLocation::Missing => "لا تتوفر بيانات قابلة للمعاينة.",
                }
                .into(),
                p.muted,
            ),
            (
                RecoveryEvidence,
                if file.note_ar.is_empty() {
                    "مفيش تفاصيل إضافية مسجّلة.".into()
                } else {
                    file.note_ar.clone()
                },
                p.muted,
            ),
            (
                RecoveryStatus,
                if checked {
                    "مختار للمراجعة فقط"
                } else {
                    "مش مختار للمراجعة"
                }
                .into(),
                if checked { p.accent_ink } else { p.muted },
            ),
        ]);
        if !id_ok {
            rows.push((
                RecoveryStatus,
                "هوية المرشّح أو مساره غير متّسقين. الاختيار والمعاينة غير متاحين.".into(),
                p.warning_fg,
            ));
        }
        let (next, rect) = cleaner_stacked_card(b, x, y, w, &rows, checked);
        y = next;
        let usable = enabled && count_ok && rect.is_some() && id_ok;
        if rect.is_none() {
            all_ok = false;
            continue;
        }
        let (next, choose_ok) = recovery_action(
            b,
            x,
            y,
            w,
            RecoveryAction,
            &format!(
                "{}: {name}",
                if checked {
                    "ألغِ اختيار المرشّح"
                } else {
                    "اختار المرشّح للمراجعة"
                }
            ),
            UiAction::ToggleUndeleteSelect(file.id.clone()),
            usable,
            checked,
        );
        y = next;
        let open = state.undelete_preview_id.as_deref() == Some(file.id.as_str());
        let (next, preview_ok) = recovery_action(
            b,
            x,
            y,
            w,
            RecoveryAction,
            &format!(
                "{}: {name}",
                if open {
                    "إغلاق دليل الفحص"
                } else {
                    "معاينة دليل الفحص"
                }
            ),
            UiAction::ToggleUndeletePreview(file.id.clone()),
            usable,
            false,
        );
        y = next;
        all_ok &= usable && choose_ok && preview_ok;
        if open && rect.is_some() && id_ok && preview_ok {
            y = build_measured_recovery_preview(b, file, x, y, w);
        }
    }
    y = recovery_action(
        b,
        x,
        y,
        w,
        RecoveryAction,
        if selected == visible.len() {
            "إلغاء تحديد المعروض"
        } else {
            "حدد المعروض للمراجعة"
        },
        UiAction::ToggleUndeleteSelectAll,
        all_ok,
        false,
    )
    .0;
    y
}

fn build_undelete_tab(b: &mut Builder<'_>, state: &AppState, x: f32, mut y: f32, w: f32) -> f32 {
    if b.transfer_measure.is_some() {
        return build_measured_recovery_tab(b, state, x, y, w);
    }
    let p = b.p;
    y = build_page_header(
        b,
        x,
        y,
        w,
        "استعادة المحذوف",
        "افحص القرص، اختار من النتائج، واحفظ نسخة على قرص تاني.",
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
            "فحص الملفات المحذوفة يحتاج صلاحية المسؤول لقراءة سجل NTFS مباشرة",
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

    let visible_files: Vec<_> = state.visible_undelete_entries().collect();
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
    if let Some(ref status) = state.undelete_status {
        if let Some(details) = state.visible_recovery_save_details() {
            let summary_h = (status.text.lines().count() as f32 * 18.0 + 8.0).max(42.0);
            b.status_banner(Rect::new(x, y, w, summary_h), status);
            y += summary_h + 10.0;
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
        } else {
            b.status_banner(Rect::new(x, y, w, 42.0), status);
            y += 54.0;
        }
    }

    let scoped_report = state.scoped_undelete_report();
    // Category filter bar (Images / Documents / Video / Audio / Archives)
    if scoped_report.is_some() {
        let fbar = Rect::new(x, y, w, 44.0);
        b.card(fbar);
        let mut fx = fbar.right() - 12.0;
        let fw =
            ((fbar.w - 24.0 - 6.0 * (UndeleteCategoryFilter::ALL.len().saturating_sub(1)) as f32)
                / UndeleteCategoryFilter::ALL.len() as f32)
                .min(86.0);
        for fcat in UndeleteCategoryFilter::ALL {
            fx -= fw;
            let active = state.undelete_filter == fcat;
            b.button(
                Rect::new(fx, fbar.y + 7.0, fw, 30.0),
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
        y += 54.0;
    }

    // Show evidence already carried in the scan result, never open the source file.
    if let Some(pid) = &state.undelete_preview_id {
        if let Some(entry) = visible_files.iter().find(|file| &file.id == pid) {
            let pcard = Rect::new(x, y, w, 158.0);
            b.card(pcard);
            b.text(
                "معاينة دليل الفحص",
                Rect::new(
                    pcard.x + 96.0,
                    pcard.y + 8.0,
                    (pcard.w - 112.0).max(120.0),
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
            b.button(
                Rect::new(pcard.x + 12.0, pcard.y + 6.0, 74.0, 26.0),
                "إغلاق",
                p.ghost_bg,
                p.ghost_hover,
                p.ink,
                Some(p.border),
                true,
                UiAction::ToggleUndeletePreview(entry.id.clone()),
            );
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
            let mut body = Rect::new(pcard.x + 14.0, pcard.y + 58.0, pcard.w - 28.0, 92.0);
            let (preview_text, rtl) = match &entry.payload {
                fadda_undelete::PayloadLocation::Resident(bytes) if bytes.is_empty() => {
                    ("مفيش عيّنة بايتات للعرض.".into(), true)
                }
                fadda_undelete::PayloadLocation::Resident(bytes) => {
                    let caption = Rect::new(body.x, body.y, body.w, 24.0);
                    b.text(
                        "عيّنة بايتات بس، من غير مقارنة بالأصل.",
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
                    (fadda_undelete::format_hex_preview(bytes, 160), false)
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
            y += pcard.h + 12.0;
        }
    }

    // Results card
    let header_h = 58.0;
    let save_h = if scoped_report.is_some() {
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
    let recovery_pending = match state.undelete_activity.as_ref() {
        Some(UndeleteActivity::Scan { source_drive }) => Some((
            "طلب فحص القرص للقراءة فقط قيد المعالجة",
            format!("{source_drive}:"),
        )),
        Some(UndeleteActivity::Save { destination }) => Some((
            "طلب حفظ الملفات المختارة قيد المعالجة",
            path_display(&destination.to_string_lossy()),
        )),
        _ => None,
    };
    let compact_pending = w < 480.0 && recovery_pending.is_some();
    let body_h = if compact_pending {
        // Separate wrapping runs keep the queued operation and its frozen scope legible.
        152.0
    } else if recovery_pending.is_some() || files_count == 0 {
        118.0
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
    if let Some(rep) = scoped_report {
        b.text(
            format!("المعروض: {files_count} من {} نتيجة", rep.files.len()),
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
    if files_count > 0 {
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
    if let Some((label, scope)) = recovery_pending {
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

                // Preview button on far left
                b.button(
                    Rect::new(row_rect.x + 12.0, ry + 15.0, 58.0, 28.0),
                    "معاينة",
                    p.ghost_bg,
                    p.ghost_hover,
                    p.accent,
                    Some(p.border),
                    true,
                    UiAction::ToggleUndeletePreview(file.id.clone()),
                );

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
                let orig = file.original_path.as_deref().unwrap_or(&file.note_ar);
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

    y + res_rect.h + 12.0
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
            "٤. حدّد ملفات عشان تقدر تحفظ"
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

fn readout_status_card(
    b: &mut Builder<'_>,
    x: f32,
    y: f32,
    w: f32,
    status: &StatusBanner,
) -> (f32, bool) {
    let Some((style, height)) =
        cleaner_measure(b, TransferTextRole::ReadoutStatus, &status.text, w - 28.0)
    else {
        return (cleaner_unavailable(b, x, y, w), false);
    };
    let rect = Rect::new(x, y, w, height + 12.0);
    let (bg, fg) = b.p.tone_colors(status.tone);
    b.fill_rounded(rect, 10.0, bg);
    b.stroke_rounded(rect, 10.0, 1.0, Color { a: 0.35, ..fg });
    cleaner_run(
        b,
        &status.text,
        Rect::new(x + 14.0, y + 6.0, w - 28.0, height),
        style,
        fg,
    );
    (rect.bottom() + 12.0, true)
}

fn readout_path_rows(
    label: &str,
    path: Option<&str>,
    p: Palette,
) -> Vec<(TransferTextRole, String, Color)> {
    use TransferTextRole::*;
    let mut rows = vec![(ReadoutHeading, label.into(), p.ink)];
    if let Some(raw) = path.filter(|v| !v.is_empty()) {
        rows.push((ReadoutPath, path_display(raw), p.ink));
        if let Some(order) = ordered_path_display(raw).filter(|v| v.contains('\n')) {
            rows.push((
                ReadoutNarrative,
                "مكونات المسار بالترتيب من الجذر:".into(),
                p.muted,
            ));
            rows.push((ReadoutOrderedPath, order, p.muted));
        }
    } else {
        rows.push((
            ReadoutStatus,
            "المسار غير متاح للعرض بدقة.".into(),
            p.warning_fg,
        ));
    }
    rows
}

fn build_measured_settings_tab(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    let fresh = b
        .transfer_measure
        .as_ref()
        .is_some_and(|ctx| ctx.allow_safety_actions);
    y = cleaner_heading(b, x, y, w, ReadoutTitle, "الإعدادات", p.ink).0;
    y=cleaner_heading(b,x,y,w,ReadoutNarrative,"مراجعة القيم الحالية فقط. لا نغيّر المظهر أو الخصوصية أو مدة الحجر ولا نطلب صلاحيات في عرض النص المكبّر.",p.muted).0;
    y = cleaner_heading(
        b,
        x,
        y,
        w,
        ReadoutNarrative,
        "هذا العرض لا يثبت دعم حجم النص على مستوى ويندوز، ولا يغيّر إعدادًا للنظام.",
        p.muted,
    )
    .0;
    if !fresh {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            ReadoutStatus,
            "حجم النص غير مؤكّد؛ القراءة فقط، والتحكم غير متاح.",
            p.warning_fg,
        )
        .0;
    }
    y = cleaner_stacked_card(
        b,
        x,
        y,
        w,
        &[
            (ReadoutHeading, "المظهر".into(), p.ink),
            (
                ReadoutStatus,
                if state.theme.is_dark() {
                    "المظهر الحالي: داكن"
                } else {
                    "المظهر الحالي: فاتح"
                }
                .into(),
                p.ink,
            ),
            (
                ReadoutNarrative,
                "عرض الحالة فقط؛ لا نبدّل المظهر ولا نغيّر إعداد ويندوز.".into(),
                p.muted,
            ),
        ],
        false,
    )
    .0;
    y = cleaner_stacked_card(
        b,
        x,
        y,
        w,
        &[
            (ReadoutHeading, "مرجع التصنيف المحلي".into(), p.ink),
            (
                ReadoutStatus,
                if state.refpack_enabled {
                    "المرجع المحلي: مفعّل في الحالة الحالية"
                } else {
                    "المرجع المحلي: غير مفعّل في الحالة الحالية"
                }
                .into(),
                p.ink,
            ),
            (
                ReadoutNarrative,
                "مطابقة أسماء المجلدات بقواعد ونتائج محفوظة على الجهاز.".into(),
                p.muted,
            ),
            (ReadoutHeading, "الاستعلام عبر الإنترنت".into(), p.ink),
            (
                ReadoutStatus,
                "غير متاح في النسخة الحالية.".into(),
                p.warning_fg,
            ),
            (
                ReadoutNarrative,
                if state.live_query_opt_in {
                    "قيمة الإذن القديمة المعروضة: مفعّلة؛ ليست إثباتًا لاستعلام أو إرسال بيانات."
                } else {
                    "قيمة الإذن القديمة المعروضة: غير مفعّلة؛ ليست قياسًا لاتصال الشبكة."
                }
                .into(),
                p.muted,
            ),
            (
                ReadoutNarrative,
                "لا يُغيّر هذا العرض قيمة الإذن ولا يبدأ أي استعلام.".into(),
                p.muted,
            ),
        ],
        false,
    )
    .0;
    let retention_note = if [7, 14, 30, 60].contains(&state.quarantine_days) {
        "المدة المذكورة من الحالة الحالية؛ هذه ليست شهادة بأن ملفًا بعينه سيظل قابلًا للاسترجاع."
    } else {
        "القيمة الحالية ليست من خيارات المدة المعتادة (7، 14، 30، 60 يومًا). لم نغيّرها."
    };
    y = cleaner_stacked_card(
        b,
        x,
        y,
        w,
        &[
            (ReadoutHeading, "مدة الاحتفاظ بالحجر المؤقت".into(), p.ink),
            (
                ReadoutValue,
                format!("{} يوم", state.quarantine_days),
                p.ink,
            ),
            (ReadoutNarrative, retention_note.into(), p.muted),
            (
                ReadoutStatus,
                "تغيير مدة الاحتفاظ غير متاح في هذا العرض.".into(),
                p.warning_fg,
            ),
        ],
        false,
    )
    .0;
    let mut root_rows = readout_path_rows(
        "مسار تخزين فضّي المبلّغ عنه",
        Some(&state.storage_root_display),
        p,
    );
    root_rows.push((
        ReadoutNarrative,
        "سياسة التخزين الحالية G: فقط؛ المسار المعروض لا يثبت هوية القرص أو توفر المجلد للكتابة."
            .into(),
        p.muted,
    ));
    y = cleaner_stacked_card(b, x, y, w, &root_rows, false).0;
    y = cleaner_stacked_card(
        b,
        x,
        y,
        w,
        &[
            (ReadoutHeading, "مستوى الصلاحيات".into(), p.ink),
            (
                ReadoutStatus,
                if state.is_elevated {
                    "حالة الصلاحيات: مسؤول النظام (Administrator)"
                } else {
                    "حالة الصلاحيات: مستخدم قياسي (Standard)"
                }
                .into(),
                p.ink,
            ),
            (
                ReadoutNarrative,
                "لا نطلب صلاحيات جديدة في هذا العرض.".into(),
                p.muted,
            ),
            (ReadoutHeading, "البنية التقنية".into(), p.ink),
            (
                ReadoutValue,
                "Rust • Win32 + Direct2D + DirectWrite".into(),
                p.ink,
            ),
            (
                ReadoutNarrative,
                "واجهة أصلية بدون WebView؛ هذا الوصف لا يثبت التوافق مع كل إعدادات إمكانية الوصول."
                    .into(),
                p.muted,
            ),
        ],
        false,
    )
    .0;
    y
}

fn build_measured_protection(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    use crate::state::ProtectionNoticeDetail;
    use TransferTextRole::*;
    let p = b.p;
    y = cleaner_heading(b, x, y, w, ReadoutTitle, "خزنة الحماية ونسخ القرص", p.ink).0;
    y=cleaner_heading(b,x,y,w,ReadoutNarrative,"مراجعة النطاق والرسائل السابقة فقط. لا نبدأ نسخًا للخزنة أو صورة خام ولا نقرأ القرص من هذا العرض.",p.muted).0;
    if state.undelete_busy() {
        match state.undelete_activity.as_ref() {
            Some(UndeleteActivity::VaultSnapshot) => {
                y = cleaner_heading(
                    b,
                    x,
                    y,
                    w,
                    ReadoutStatus,
                    "طلب نسخ للخزنة قيد المعالجة.",
                    p.ink,
                )
                .0;
                y = cleaner_heading(
                    b,
                    x,
                    y,
                    w,
                    ReadoutNarrative,
                    "مسارات المجلدات التي اختارها المحرك فعليًا مش محفوظة في حالة الطلب دي.",
                    p.muted,
                )
                .0;
            }
            Some(UndeleteActivity::ByteBackup { source_drive }) => {
                y = cleaner_heading(
                    b,
                    x,
                    y,
                    w,
                    ReadoutStatus,
                    "طلب إنشاء صورة خام جزئية قيد المعالجة.",
                    p.ink,
                )
                .0;
                y = cleaner_heading(
                    b,
                    x,
                    y,
                    w,
                    ReadoutHeading,
                    "حرف المصدر الثابت للطلب الجاري",
                    p.ink,
                )
                .0;
                y = cleaner_heading(b, x, y, w, ReadoutDrive, &format!("{source_drive}:"), p.ink).0;
                y = cleaner_heading(
                    b,
                    x,
                    y,
                    w,
                    ReadoutNarrative,
                    "حرف الوجهة المرسَل مع الطلب غير محفوظ هنا؛ لا نستنتجه من الاختيار الحالي.",
                    p.muted,
                )
                .0;
            }
            _ => {
                y = cleaner_heading(
                    b,
                    x,
                    y,
                    w,
                    ReadoutStatus,
                    "طلب آخر قيد المعالجة؛ لا نعتبره نسخًا للخزنة أو إنشاء صورة خام.",
                    p.muted,
                )
                .0;
            }
        }
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            ReadoutNarrative,
            "الرسائل والاختيارات السابقة للحماية مخفية حتى نتيجة الطلب.",
            p.muted,
        )
        .0;
        return y;
    }
    if let Some(notice) = &state.protection_notice {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            ReadoutHeading,
            "آخر رسالة للحماية كما وصلت من المحرك",
            p.ink,
        )
        .0;
        y = readout_status_card(b, x, y, w, &notice.status).0;
        match &notice.detail {
            Some(ProtectionNoticeDetail::ImageOutput(path)) => {
                let mut rows =
                    readout_path_rows("مسار ملف الصورة الذي أبلغه المحرك", path.to_str(), p);
                rows.push((
                    ReadoutNarrative,
                    "المسار المبلّغ عنه ليس دليلًا على اكتمال الصورة أو عدد البايتات المكتوبة.".into(),
                    p.muted,
                ));
                y = cleaner_stacked_card(b, x, y, w, &rows, false).0;
            }
            Some(ProtectionNoticeDetail::ImageError(detail)) => {
                y = cleaner_stacked_card(
                    b,
                    x,
                    y,
                    w,
                    &[
                        (
                            ReadoutHeading,
                            "سبب تعذّر إنشاء الصورة كما وصل".into(),
                            p.ink,
                        ),
                        (ReadoutNarrative, path_display(detail), p.warning_fg),
                    ],
                    false,
                )
                .0;
            }
            None => {}
        }
    } else {
        y = cleaner_heading(
            b,
            x,
            y,
            w,
            ReadoutStatus,
            "لسه مفيش رسالة حماية معروضة.",
            p.muted,
        )
        .0;
    }
    y=cleaner_stacked_card(b,x,y,w,&[
        (ReadoutHeading,"الخزنة: نسخة محدودة".into(),p.ink),
        (ReadoutNarrative,"المستندات وسطح المكتب والصور بتحديد تلقائي من المحرك؛ لا يشمل كل الملفات أو البرامج.".into(),p.muted),
        (ReadoutValue,"16 MiB / file".into(),p.ink),
        (ReadoutNarrative,"حد الحجم لكل ملف؛ قد يتخطّى المحرك عنصرًا موجودًا بنفس الحجم من غير مقارنة المحتوى. مش ضمان للاستعادة.".into(),p.muted),
        (ReadoutStatus,"النسخ للخزنة غير متاح في عرض النص المكبّر.".into(),p.warning_fg),
    ],false).0;
    let mut roots = readout_path_rows(
        "جذر التخزين المبلّغ عنه للحماية",
        Some(&state.storage_root_display),
        p,
    );
    roots.push((
        ReadoutNarrative,
        "المجلد الفرعي المعتاد للخزنة: recovery_vault. ليس إثباتًا لمكان نسخة سابقة أو لوجود ملفات."
            .into(),
        p.muted,
    ));
    if appmove_literal_drive(&state.storage_root_display)
        .is_some_and(|d| d.eq_ignore_ascii_case("G"))
        && !state.storage_root_display.ends_with(['\\', '/'])
    {
        let proposed = format!(r"{}\recovery_vault", state.storage_root_display);
        roots.extend(readout_path_rows(
            "مسار الخزنة الاسمي حسب الجذر الحالي (غير متحقّق)",
            Some(&proposed),
            p,
        ));
    }
    y = cleaner_stacked_card(b, x, y, w, &roots, false).0;
    y=cleaner_stacked_card(b,x,y,w,&[
        (ReadoutHeading,"صورة خام جزئية".into(),p.ink),
        (ReadoutValue,"512 MiB (536870912 B)".into(),p.ink),
        (ReadoutNarrative,"أول جزء من المصدر حتى الحد المذكور فقط؛ لا نعتبرها صورة كاملة للقرص ولا نسخة مضمونة للاستعادة.".into(),p.muted),
        (ReadoutHeading,"حرف المصدر المختار حاليًا (ليس نطاق طلب سابق)".into(),p.ink),
        (ReadoutDrive,format!("{}:",state.undelete_source_drive),p.ink),
        (ReadoutHeading,"حرف الوجهة المقترح حاليًا (ليس وجهة طلب سابق)".into(),p.ink),
        (ReadoutDrive,format!("{}:",state.appmove_target_drive),p.ink),
        (ReadoutNarrative,"الحروف المختلفة مش دليلًا على قرصين مختلفين. لا نختبر المصدر أو الوجهة ولا نؤكد صلاحية الحفظ.".into(),p.muted),
        (ReadoutStatus,"إنشاء صورة خام غير متاح في عرض النص المكبّر.".into(),p.warning_fg),
    ],false).0;
    y
}

fn build_measured_disk_health(
    b: &mut Builder<'_>,
    state: &AppState,
    x: f32,
    mut y: f32,
    w: f32,
) -> f32 {
    use TransferTextRole::*;
    let p = b.p;
    y = cleaner_heading(b, x, y, w, ReadoutTitle, "صحة الأقراص (S.M.A.R.T.)", p.ink).0;
    y=cleaner_heading(b,x,y,w,ReadoutNarrative,"مراجعة القراءات التي وصلت فقط. غياب التحذير في قراءة لا يثبت سلامة القرص. تحديث S.M.A.R.T. غير متاح في عرض النص المكبّر.",p.muted).0;
    if state.undelete_busy() {
        return cleaner_heading(
            b,
            x,
            y,
            w,
            ReadoutStatus,
            if matches!(state.undelete_activity, Some(UndeleteActivity::DiskHealth)) {
                "طلب قراءة مؤشرات الأقراص قيد المعالجة؛ القراءات القديمة مخفية."
            } else {
                "طلب آخر قيد المعالجة؛ لا نعتبره قراءة جديدة لصحة الأقراص."
            },
            p.muted,
        )
        .0;
    }
    if !state.disk_health_loaded {
        return cleaner_heading(
            b,
            x,
            y,
            w,
            ReadoutStatus,
            "لسه مفيش قراءة أقراص مؤكدة وصلت للعرض.",
            p.muted,
        )
        .0;
    }
    if let Some(status) = &state.disk_health_status {
        y = readout_status_card(b, x, y, w, status).0;
    }
    if state.disk_health.is_empty() {
        return cleaner_heading(
            b,
            x,
            y,
            w,
            ReadoutStatus,
            "مفيش قراءات أقراص للعرض؛ صحة الأقراص مش مؤكّدة.",
            p.muted,
        )
        .0;
    }
    for disk in &state.disk_health {
        let mut rows = vec![
            (
                ReadoutHeading,
                "رقم الوحدة في القراءة المبلّغ عنها".into(),
                p.ink,
            ),
            (ReadoutValue, disk.index.to_string(), p.ink),
            (ReadoutNarrative, "اسم الموديل المبلّغ عنه".into(), p.muted),
            (
                ReadoutValue,
                if disk.model.is_empty() {
                    "غير متاح".into()
                } else {
                    path_display(&disk.model)
                },
                p.ink,
            ),
        ];
        rows.extend(readout_path_rows(
            "معرّف الوحدة كما ظهر في القراءة (لا يثبت هويتها الحالية)",
            Some(&disk.device_path),
            p,
        ));
        if disk.size_bytes == 0 {
            rows.push((
                ReadoutStatus,
                "سعة الوحدة غير متاحة (مش صفرًا معروفًا).".into(),
                p.muted,
            ));
        } else {
            rows.push((
                ReadoutNarrative,
                "سعة الوحدة المبلّغ عنها في القراءة".into(),
                p.muted,
            ));
            rows.push((
                ReadoutValue,
                format!(
                    "{} B • {}",
                    disk.size_bytes,
                    format_bytes_human(disk.size_bytes)
                ),
                p.ink,
            ));
        }
        rows.push((
            ReadoutStatus,
            match disk.status {
                DiskHealthStatus::Unavailable => "القراءة مش متاحة؛ صحة القرص غير مؤكّدة.",
                DiskHealthStatus::NoWarning => "مفيش تحذير ظاهر في القراءة دي فقط؛ مش ضمان للسلامة.",
                DiskHealthStatus::Warning => "ظهر تحذير S.M.A.R.T.؛ احفظ نسخة من بياناتك المهمة.",
            }
            .into(),
            if disk.status == DiskHealthStatus::Warning {
                p.danger_fg
            } else {
                p.muted
            },
        ));
        y = cleaner_stacked_card(b, x, y, w, &rows, false).0;
    }
    y
}

fn build_settings_tab(b: &mut Builder<'_>, state: &AppState, x: f32, mut y: f32, w: f32) -> f32 {
    if b.transfer_measure.is_some() {
        return build_measured_settings_tab(b, state, x, y, w);
    }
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
        "حزمة القواعد المحلية (RefPack)",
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
        "مطابقة أسماء مجلدات الكاش المعروفة محلياً بسرعة فائقة وبدون اتصال بالإنترنت",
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
        "الاستعلام السحابي الاختياري",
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
        "التحقق من اسم المجلد فقط دون إرسال أي مسار كامل أو ملفات (مغلق افتراضياً)",
        Rect::new(c2.x + 90.0, c2.y + 114.0, c2.w - 110.0, 22.0),
        12.0,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.toggle_switch(
        Rect::new(c2.x + 22.0, c2.y + 98.0, 48.0, 28.0),
        state.live_query_opt_in,
        UiAction::ToggleLiveQuery,
    );
    y += 166.0;

    // Card 2b: Quarantine retention duration selector (persisted in settings.json outside C:)
    let cq = Rect::new(x, y, w, 74.0);
    b.card(cq);
    b.text(
        "مدة الاحتفاظ بالحجر الآمن قبل الحذف التلقائي",
        Rect::new(cq.x + 280.0, cq.y + 12.0, (cq.w - 300.0).max(120.0), 24.0),
        13.5,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    b.text(
        "يُحفظ تلقائياً في settings.json على القرص غير C:",
        Rect::new(cq.x + 280.0, cq.y + 38.0, (cq.w - 300.0).max(120.0), 20.0),
        11.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
        VAlign::Center,
        false,
    );
    let mut qx = cq.x + 18.0;
    for days in [7u32, 14, 30, 60] {
        let active = state.quarantine_days == days;
        b.button(
            Rect::new(qx, cq.y + 21.0, 58.0, 32.0),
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
    y += 88.0;

    // Card 3: System & Storage info
    let c3 = Rect::new(x, y, w, 212.0);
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
                "احتفاظ آمن لمدة {} يوماً خارج C: مع استرجاع بضغطة واحدة",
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
        let rh = 53.0;
        b.text(
            *label,
            Rect::new(c3.right() - 250.0, ry, 230.0, rh),
            13.0,
            TextWeight::SemiBold,
            p.ink,
            true,
            TextAlign::Right,
            VAlign::Center,
            false,
        );
        if idx == 2 && !state.is_elevated {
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

    y + c3.h + 12.0
}

#[cfg(test)]
mod tests {
    use super::*;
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

        let wider = build_scene(&st, 641.0, 460.0, None, None);
        assert!(wider.cmds.iter().any(|cmd| matches!(cmd,
            DrawCmd::Text { text, .. } if text == "ملخص الفحص"
        )));
        assert!(!wider.cmds.iter().any(|cmd| matches!(cmd,
            DrawCmd::Text { text, .. } if text == "قرص الفحص:"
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
        assert!(!has_text(&starting, "آمن للتنظيف (0)"));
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
        assert!(!has_text(&discovered, "آمن للتنظيف (0)"));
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
            assert!(has_text(&result, "ما ظهرش عناصر آمنة للحجر في النتائج دي."));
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
        let new_drive = run_rect(&pending, "القرص الوجهة", true);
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
    fn compact_archive_stop_shows_only_the_completed_write_prefix() {
        use crate::state::WorkerEvent;
        use fadda_mover::{ArchiveRestoreError, ArchiveRestoreWritePrefix};

        const CONFLICT: &str = "الاستعادة وقفت: ملف موجود ما اتبدّلش.";
        const UNKNOWN: &str = "الاستعادة وقفت: ملف موجود ما اتبدّلش.\nممكن تلاقي ملفات اتحفظت قبله.";
        let synthetic_path = format!("Selected/{}fixture.txt", "Sample folder/".repeat(20));
        let exact_detail = format!("توقفت الاستعادة: المسار {synthetic_path} موجود بالفعل.");
        const FILES: &str = "ملفات اتكتبت قبل التوقف";
        const BYTES: &str = "حجمها المنطقي";
        const UNREAD: &str = "الناتج ما اتقراش تاني.";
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
        for (files_written, logical_bytes) in [(0, 0), (2, 0), (2, 37)] {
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
            assert_eq!(state.displayed_archive_logical_bytes(), None);
            assert!(state.displayed_archive_restore().is_none());
        }

        state.transfer_subtab = TransferSubTab::LanTransfer;
        assert!(run(&build(&state), FILES, true).is_none());
        state.transfer_subtab = TransferSubTab::BackupRestore;
        state.transfer_busy = true;
        assert!(run(&build(&state), FILES, true).is_none());

        // Older backends and public worker events have an unknown prefix, not zero.
        state.apply_event(event());
        let unknown = build(&state);
        assert!(run(&unknown, FILES, true).is_none());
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
        for unsupported in [BEFORE, UNREAD, "اتحفظ 0 ملف.", "مجلد الحفظ", DEST] {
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
    fn compact_archive_explains_file_fidelity_before_create() {
        const NOTE: &str =
            "المحتوى الأساسي للملفات العادية بس. من غير تدفقات بيانات NTFS إضافية، أو تواريخ تعديل، أو مجلدات فاضية.";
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
        state.confirm_archive_destination("G");
        let build = |state: &AppState| build_scene(state, 640.0, 460.0, None, None);
        let caveat = |scene: &Scene| {
            scene.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text {
                    text,
                    rect,
                    rtl: true,
                    wrap: true,
                    ..
                } if text == NOTE => Some(*rect),
                _ => None,
            })
        };
        let archive = build(&state);
        let note = caveat(&archive).expect("compact archive's file fidelity note");
        let warning = archive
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
            .expect("unencrypted archive warning remains visible before creation");
        let create = archive
            .hits
            .iter()
            .find(|hit| hit.action == UiAction::CreatePersonalBackup("G".into()))
            .expect("creation remains available")
            .rect;
        assert_eq!(archive.content_viewport.intersect(note), Some(note));
        assert_eq!(archive.content_viewport.intersect(warning), Some(warning));
        assert!(note.bottom() <= warning.y && warning.bottom() <= create.y);
        assert_eq!(archive.hit_test(note.right() - 10.0, note.y + 8.0), None);
        assert_eq!(
            archive.hit_test(create.x + 4.0, create.y + 4.0),
            Some(&UiAction::CreatePersonalBackup("G".into()))
        );
        state.transfer_subtab = TransferSubTab::DataRescue;
        assert!(caveat(&build(&state)).is_none());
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
        let loading = build(&state);
        text_rect(&loading, "جارٍ تحميل قائمة النسخ", true);
        assert!(pointer_target(&loading, &UiAction::CreatePersonalBackup("H".into())).is_none());
        assert!(pointer_target(&loading, &UiAction::RefreshTransferHub).is_none());

        state.transfer_loaded = true;
        state.transfer_busy = false;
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
        let button = pointer_target(&ready, &restore_action)
            .expect("exact listed archive")
            .rect;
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
    fn cleaner_tree_manual_quarantine_uses_neutral_copy() {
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
        let target = b.hits.iter().find(|hit| hit.action == action).unwrap();
        assert!(b.cmds.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::Text { text, rect, .. }
                if text == "نقل للحجر" && rect.intersect(target.rect) == Some(*rect)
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
    fn cleaner_tree_explains_indexed_sizes_without_claiming_disk_usage() {
        use fadda_core::DriveInventoryReport;

        let mut st = AppState::new(r"G:\FaddaData".into(), true, false, false);
        st.cleaner_drive = "G".into();
        st.inventory = Some(DriveInventoryReport {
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
                    } if text == "الحجم الظاهر للملفات المفهرسة، مش استخدام القرص" => {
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
        assert_eq!(b.hits.len(), 2);
        assert!(b.hits.iter().all(|h| matches!(
            h.action,
            UiAction::PickDuplicateFiles | UiAction::VerifyDuplicateFiles
        )));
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
    fn smart_observation_only_result_explains_why_there_is_no_quarantine_action() {
        let mut state = AppState::demo_preview(r"G:\Fixture".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Smart;
        let observation =
            smart_layout_finding("kept-for-review", SmartFileCategory::ObservationOnly, 9);
        let row = UiAction::ToggleSmartFinding(observation.id.clone());
        state.selected_smart_ids.insert(observation.id.clone());
        state.inventory = Some(fadda_core::DriveInventoryReport {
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
        let mut state = AppState::demo_preview(r"G:\Fixture".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Smart;
        let eligible = smart_layout_finding("eligible", SmartFileCategory::OldInstaller, 2);
        let observation =
            smart_layout_finding("observation", SmartFileCategory::ObservationOnly, 9);
        let eligible_action = UiAction::ToggleSmartFinding(eligible.id.clone());
        let observation_action = UiAction::ToggleSmartFinding(observation.id.clone());
        state
            .selected_smart_ids
            .extend([eligible.id.clone(), observation.id.clone()]);
        state.inventory = Some(fadda_core::DriveInventoryReport {
            smart_findings: vec![eligible, observation],
            ..Default::default()
        });

        let ready = build_scene(&state, 820.0, 720.0, None, None);
        let has_target = |action: &UiAction| ready.hits.iter().any(|hit| &hit.action == action);
        assert!(has_target(&eligible_action));
        assert!(has_target(&UiAction::QuarantineSelectedSmart));
        assert!(has_target(&UiAction::ToggleSmartSelectAll));
        assert!(!has_target(&observation_action));
        assert!(ready.cmds.iter().any(|cmd| matches!(
            cmd, DrawCmd::Text { text, .. } if text == "حجر المختار (1 • 2.0 MB)"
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
        let mut state = AppState::demo_preview(r"G:\Fixture".into(), false);
        state.tab = ActiveTab::Cleaner;
        state.cleaner_subtab = CleanerSubTab::Smart;
        let finding = smart_layout_finding(OLD_NAME, SmartFileCategory::OldInstaller, 1);
        state.selected_smart_ids.insert(finding.id.clone());
        state.inventory = Some(fadda_core::DriveInventoryReport {
            smart_findings: vec![finding],
            ..Default::default()
        });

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

        state.inventory = Some(fadda_core::DriveInventoryReport::default());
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
        const SAMPLE: &str = "عيّنة بايتات بس، من غير مقارنة بالأصل.";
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
        let cases = [
            (PayloadLocation::Resident(bytes), "0090:", false),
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

            if expected == "0090:" {
                let sample = run(&shown, SAMPLE, true, true).expect("neutral sample caption");
                assert!(recorded_name.bottom() <= sample.y && sample.bottom() <= body.y);
                assert!(run(&shown, "0000:", false, true).is_some());
                assert!(run(&shown, "00A0:", false, true).is_none());
                assert!(run(&shown, "DONT_SHOW", false, true).is_none());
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
        });
        let save = build_scene(&st, 1060.0, 720.0, None, None);
        assert!(draws(&save, "طلب الحفظ قيد المعالجة"));
        assert!(draws(&save, "طلب حفظ الملفات المختارة"));
        assert!(save.cmds.iter().any(
            |cmd| matches!(cmd, DrawCmd::Text { text, rtl: false, .. } if text == r"G:\Submitted"),
        ));
        assert!(!draws(&save, "طلب فحص القرص للقراءة فقط"));
        assert!(!save
            .hits
            .iter()
            .any(|hit| hit.action == UiAction::RunUndeleteRecover));

        st.undelete_subtab = UndeleteSubTab::Protection;
        let protection = build_scene(&st, 1060.0, 720.0, None, None);
        assert!(!draws(&protection, "جارٍ التأمين"));
        assert!(!draws(&protection, "جارٍ النسخ"));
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
}
