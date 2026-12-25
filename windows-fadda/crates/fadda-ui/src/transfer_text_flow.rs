//! Held, pure measured reflow for Transfer safety readouts.
//!
//! This is a geometry/measurement seam, not the native renderer or a Windows
//! text-size provider. Nothing here issues actions or changes app settings.
//! A future scene builder must supply the same shaping/format measurement
//! used for drawing, and retain existing command authorization and focus.

use crate::layout::{Rect, TextAlign, TextWeight, UiAction};

const PAD: f32 = 16.0;
const GAP: f32 = 8.0;
const BUTTON_PAD: f32 = 8.0;
const MAX_FLOW_DIP: f32 = 1_000_000.0;

/// OS text-only size, independent from monitor DPI. This candidate supports
/// 100..=225%; unknown or unsupported observations are not silently 100%.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextScale(f32);

impl TextScale {
    pub fn from_percent(percent: f32) -> Option<Self> {
        (percent.is_finite() && (100.0..=225.0).contains(&percent)).then_some(Self(percent))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferTextRole {
    PageTitle,
    CardTitle,
    Body,
    TransferScopeNotice,
    TransferNavMarker,
    TransferStatusNotice,
    RescueSourceChoice,
    RescueScanSource,
    ProductName,
    SidebarBrand,
    SidebarSubtitle,
    SidebarNav,
    SidebarActiveNav,
    SidebarActiveMarker,
    SidebarUtility,
    SidebarStatus,
    SidebarVersion,
    SidebarUnavailable,
    HomePageTitle,
    HomeScopeNotice,
    HomeGroupHeading,
    HomeTaskTitle,
    HomeTaskDetail,
    HomeDisclosureTitle,
    HomeDisclosureDetail,
    HomeDisclosureState,
    HomeStatusNotice,
    OverviewTitle,
    OverviewScope,
    OverviewStatus,
    OverviewLetter,
    OverviewVolumeLabel,
    OverviewVolumeStatus,
    OverviewAction,
    OverviewAdvisoryTitle,
    OverviewAdvisoryScope,
    OverviewPath,
    OverviewResultReason,
    OverviewLogicalLabel,
    OverviewLogicalValue,
    CleanerPageTitle,
    CleanerScope,
    CleanerCardTitle,
    CleanerStatus,
    CleanerDriveLetter,
    CleanerDriveLabel,
    CleanerDriveType,
    CleanerLogicalValue,
    CleanerCapacityValue,
    CleanerItemTitle,
    CleanerItemReason,
    CleanerPath,
    CleanerSelectionState,
    CleanerAction,
    SmartReviewTitle,
    SmartCategoryLabel,
    SmartReviewReason,
    SmartReviewName,
    SmartReviewStatus,
    SmartReviewPath,
    TreeReviewTitle,
    TreeReviewName,
    TreeReviewPath,
    TreeOrderedPath,
    TreeShareKnown,
    TreeShareUnknown,
    DuplicateTitle,
    DuplicateScope,
    DuplicateStatus,
    DuplicateInputOrdinal,
    DuplicatePath,
    DuplicateOrderedPath,
    DuplicateGroupTitle,
    DuplicateLogicalBytes,
    DuplicateAction,
    RecoveryPageTitle,
    RecoveryHeading,
    RecoveryScope,
    RecoveryStatus,
    RecoverySourceLetter,
    RecoveryName,
    RecoveryPath,
    RecoveryOrderedPath,
    RecoveryExactBytes,
    RecoveryEvidence,
    RecoverySampleLine,
    RecoveryAction,
    AppMovePageTitle,
    AppMoveHeading,
    AppMoveScope,
    AppMoveStatus,
    AppMoveName,
    AppMovePath,
    AppMoveOrderedPath,
    AppMoveDrive,
    AppMoveExactBytes,
    AppMoveEvidence,
    AppMoveAction,
    ReadoutTitle,
    ReadoutHeading,
    ReadoutNarrative,
    ReadoutStatus,
    ReadoutPath,
    ReadoutOrderedPath,
    ReadoutValue,
    ReadoutDrive,
    ArchiveFidelityNote,
    ArchivePrivacyWarning,
    ArchivePathLabel,
    ArchivePath,
    RestoreNoReplacementWarning,
    RestoreSpaceWarning,
    RestoreSourceLabel,
    RestoreSourcePath,
    RestoreTargetLabel,
    RestoreTargetPath,
    RestoreArchiveSize,
    RestoreEntryCount,
    RestoreReceiptProof,
    RestoreReceiptUnread,
    RestoreNotice,
    RestoreReceiptPath,
    RestoreListPath,
    RescueDestinationWarning,
    RescueDestinationRoot,
    RescueSourcePath,
    RescuePathLabel,
    RescueTargetPath,
    ActionLabel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferTextStyle {
    /// Use the same tenth-DIP font size as the native TextFormatKey.
    pub size_tenths: u32,
    pub weight: TextWeight,
    pub rtl: bool,
    pub align: TextAlign,
    /// Full text must wrap/reflow (including a long unbroken path component),
    /// never trim, ellipsize, shrink, or drop content.
    pub full_wrap: bool,
}

impl TransferTextStyle {
    pub fn size_dip(self) -> f32 {
        self.size_tenths as f32 / 10.0
    }
}

impl TransferTextRole {
    pub fn style(self, scale: TextScale) -> TransferTextStyle {
        use TransferTextRole::*;
        let factor = f64::from(scale.0) / 100.0;
        // Held hierarchy policy, not a claim of Windows/WinUI's exact scaling.
        // Titles grow less; body, warnings, paths and action labels scale fully.
        let (base, growth, weight, rtl, align) = match self {
            PageTitle => (22.0, 0.5, TextWeight::SemiBold, true, TextAlign::Right),
            CardTitle => (16.0, 0.8, TextWeight::SemiBold, true, TextAlign::Right),
            Body => (13.0, 1.0, TextWeight::Regular, true, TextAlign::Right),
            TransferScopeNotice | RescueSourceChoice => {
                (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            TransferNavMarker | TransferStatusNotice => {
                (12.0, 1.0, TextWeight::SemiBold, true, TextAlign::Right)
            }
            RescueScanSource => (12.0, 1.0, TextWeight::SemiBold, false, TextAlign::Left),
            ProductName => (13.0, 1.0, TextWeight::SemiBold, false, TextAlign::Left),
            SidebarBrand => (20.0, 0.5, TextWeight::Bold, true, TextAlign::Right),
            SidebarSubtitle => (11.5, 1.0, TextWeight::Regular, true, TextAlign::Right),
            SidebarNav => (13.5, 1.0, TextWeight::Regular, true, TextAlign::Right),
            SidebarActiveNav => (13.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            SidebarActiveMarker => (10.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            SidebarUtility => (12.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            SidebarStatus | SidebarUnavailable => {
                (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            SidebarVersion => (10.5, 1.0, TextWeight::Regular, false, TextAlign::Center),
            HomePageTitle => (24.0, 0.5, TextWeight::Bold, true, TextAlign::Right),
            HomeScopeNotice => (13.5, 1.0, TextWeight::Regular, true, TextAlign::Right),
            HomeGroupHeading => (12.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            HomeTaskTitle => (15.0, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            HomeTaskDetail | HomeDisclosureDetail => {
                (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            HomeDisclosureTitle => (14.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            HomeDisclosureState => (11.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            HomeStatusNotice => (12.5, 1.0, TextWeight::Regular, true, TextAlign::Right),
            OverviewTitle => (22.0, 0.5, TextWeight::Bold, true, TextAlign::Right),
            OverviewScope | OverviewStatus => {
                (12.5, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            OverviewLetter => (13.0, 1.0, TextWeight::Bold, false, TextAlign::Center),
            OverviewVolumeLabel => (13.0, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            OverviewVolumeStatus => (11.5, 1.0, TextWeight::Regular, true, TextAlign::Right),
            OverviewAction => (13.0, 1.0, TextWeight::SemiBold, true, TextAlign::Center),
            OverviewAdvisoryTitle => (14.5, 0.8, TextWeight::Bold, true, TextAlign::Right),
            OverviewAdvisoryScope => (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right),
            OverviewPath => (11.5, 1.0, TextWeight::Regular, false, TextAlign::Left),
            OverviewResultReason => (12.0, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            OverviewLogicalLabel => (11.0, 1.0, TextWeight::Regular, true, TextAlign::Right),
            OverviewLogicalValue => (11.0, 1.0, TextWeight::Regular, false, TextAlign::Right),
            CleanerPageTitle => (22.0, 0.5, TextWeight::Bold, true, TextAlign::Right),
            CleanerScope | CleanerStatus => {
                (12.5, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            CleanerCardTitle => (16.0, 0.8, TextWeight::Bold, true, TextAlign::Right),
            CleanerDriveLetter => (13.5, 1.0, TextWeight::Bold, false, TextAlign::Center),
            CleanerDriveLabel => (13.0, 1.0, TextWeight::SemiBold, false, TextAlign::Right),
            CleanerDriveType => (11.0, 1.0, TextWeight::Regular, false, TextAlign::Right),
            CleanerLogicalValue | CleanerCapacityValue => {
                (13.0, 1.0, TextWeight::SemiBold, false, TextAlign::Left)
            }
            CleanerItemTitle => (13.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            CleanerItemReason => (11.5, 1.0, TextWeight::Regular, true, TextAlign::Right),
            CleanerPath => (11.0, 1.0, TextWeight::Regular, false, TextAlign::Left),
            CleanerSelectionState => (12.0, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            CleanerAction => (13.0, 1.0, TextWeight::SemiBold, true, TextAlign::Center),
            SmartReviewTitle | TreeReviewTitle => {
                (14.5, 0.8, TextWeight::Bold, true, TextAlign::Right)
            }
            SmartCategoryLabel => (12.0, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            SmartReviewReason | SmartReviewStatus => {
                (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            SmartReviewName | TreeReviewName => {
                (13.0, 1.0, TextWeight::SemiBold, false, TextAlign::Right)
            }
            SmartReviewPath | TreeReviewPath | TreeOrderedPath => {
                (11.5, 1.0, TextWeight::Regular, false, TextAlign::Left)
            }
            TreeShareKnown => (12.0, 1.0, TextWeight::SemiBold, false, TextAlign::Left),
            TreeShareUnknown => (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right),
            DuplicateTitle => (14.5, 0.8, TextWeight::Bold, true, TextAlign::Right),
            DuplicateScope | DuplicateStatus => {
                (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            DuplicateInputOrdinal => (12.5, 1.0, TextWeight::Bold, false, TextAlign::Center),
            DuplicatePath | DuplicateOrderedPath => {
                (11.5, 1.0, TextWeight::Regular, false, TextAlign::Left)
            }
            DuplicateGroupTitle => (13.0, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            DuplicateLogicalBytes => (12.0, 1.0, TextWeight::SemiBold, false, TextAlign::Left),
            DuplicateAction => (13.0, 1.0, TextWeight::SemiBold, true, TextAlign::Center),
            RecoveryPageTitle => (22.0, 0.5, TextWeight::Bold, true, TextAlign::Right),
            RecoveryHeading => (14.0, 0.8, TextWeight::SemiBold, true, TextAlign::Right),
            RecoveryScope | RecoveryEvidence => {
                (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            RecoveryStatus => (12.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            RecoverySourceLetter => (12.5, 1.0, TextWeight::SemiBold, false, TextAlign::Center),
            RecoveryName => (13.0, 1.0, TextWeight::SemiBold, false, TextAlign::Left),
            RecoveryPath | RecoveryOrderedPath => {
                (11.5, 1.0, TextWeight::Regular, false, TextAlign::Left)
            }
            RecoveryExactBytes => (12.5, 1.0, TextWeight::SemiBold, false, TextAlign::Left),
            RecoverySampleLine => (10.5, 1.0, TextWeight::Regular, false, TextAlign::Left),
            RecoveryAction => (13.0, 1.0, TextWeight::SemiBold, true, TextAlign::Center),
            AppMovePageTitle => (22.0, 0.5, TextWeight::Bold, true, TextAlign::Right),
            AppMoveHeading => (14.0, 0.8, TextWeight::SemiBold, true, TextAlign::Right),
            AppMoveScope | AppMoveEvidence => {
                (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            AppMoveStatus => (12.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            AppMoveName => (13.5, 1.0, TextWeight::SemiBold, false, TextAlign::Left),
            AppMovePath | AppMoveOrderedPath => {
                (11.5, 1.0, TextWeight::Regular, false, TextAlign::Left)
            }
            AppMoveDrive => (12.5, 1.0, TextWeight::SemiBold, false, TextAlign::Center),
            AppMoveExactBytes => (12.5, 1.0, TextWeight::SemiBold, false, TextAlign::Left),
            AppMoveAction => (13.0, 1.0, TextWeight::SemiBold, true, TextAlign::Center),
            ReadoutTitle => (22.0, 0.5, TextWeight::Bold, true, TextAlign::Right),
            ReadoutHeading => (14.0, 0.8, TextWeight::SemiBold, true, TextAlign::Right),
            ReadoutNarrative => (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right),
            ReadoutStatus => (12.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            ReadoutPath | ReadoutOrderedPath => {
                (11.5, 1.0, TextWeight::Regular, false, TextAlign::Left)
            }
            ReadoutValue => (12.5, 1.0, TextWeight::SemiBold, false, TextAlign::Left),
            ReadoutDrive => (12.5, 1.0, TextWeight::SemiBold, false, TextAlign::Center),
            ArchiveFidelityNote => (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right),
            ArchivePrivacyWarning | ArchivePathLabel => {
                (12.0, 1.0, TextWeight::SemiBold, true, TextAlign::Right)
            }
            ArchivePath | RestoreSourcePath | RestoreTargetPath | RestoreReceiptPath
            | RestoreListPath => (12.0, 1.0, TextWeight::Regular, false, TextAlign::Left),
            RestoreNoReplacementWarning
            | RestoreSourceLabel
            | RestoreTargetLabel
            | RestoreReceiptProof
            | RestoreReceiptUnread
            | RestoreNotice => (12.0, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            RestoreSpaceWarning | RestoreArchiveSize | RestoreEntryCount => {
                (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            RescueDestinationWarning | RescuePathLabel => {
                (11.0, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            RescueSourcePath => (11.0, 1.0, TextWeight::Regular, false, TextAlign::Left),
            RescueDestinationRoot | RescueTargetPath => {
                (11.0, 1.0, TextWeight::SemiBold, false, TextAlign::Left)
            }
            ActionLabel => (13.0, 1.0, TextWeight::SemiBold, true, TextAlign::Center),
        };
        TransferTextStyle {
            size_tenths: (base * (1.0 + growth * (factor - 1.0)) * 10.0).round() as u32,
            weight,
            rtl,
            align,
            full_wrap: true,
        }
    }
}

/// Measured Tree display-only observed logical share. Producer availability
/// still gates it; exact underlying bytes (not a rounded f32) set endpoints.
/// Neither the label nor ratio is physical utilization or reclaimability.
pub(crate) fn indexed_logical_share_display(
    row_bytes: u64,
    reported_share: Option<f32>,
    indexed_total: Option<u64>,
) -> (String, Option<f64>) {
    let Some(total) = indexed_total.filter(|&total| total != 0 && row_bytes <= total) else {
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
        let tenths = (u128::from(row_bytes) * 1000 + u128::from(total) / 2) / u128::from(total);
        match tenths {
            0 => "<0.1%".into(),
            1000 => ">99.9%".into(),
            _ => format!("{}.{}%", tenths / 10, tenths % 10),
        }
    };
    (label, Some(row_bytes as f64 / total as f64))
}

/// Structural UI projection check against exact current input ordinals.
/// This cannot establish file identity, contents, match authenticity, or
/// any retention/deletion authority. It rejects malformed or mismatched
/// evidence before showing group associations, alongside request-id gating
/// already enforced by DuplicateReviewState.
pub(crate) fn duplicate_result_matches_inputs(
    path_count: usize,
    result: &crate::duplicate_review::DuplicateReview,
) -> bool {
    use crate::duplicate_review::MAX_PICKED_FILES;
    if !(2..=MAX_PICKED_FILES).contains(&path_count) {
        return false;
    }
    if result.accepted_inputs.checked_add(result.rejected.len()) != Some(path_count) {
        return false;
    }
    let Some(excluded) = result.below_minimum.checked_add(result.above_maximum) else {
        return false;
    };
    let Some(eligible) = result.accepted_inputs.checked_sub(excluded) else {
        return false;
    };
    let mut ordinals = std::collections::BTreeSet::new();
    for rejected in &result.rejected {
        if !(1..=path_count).contains(&rejected.input_number)
            || !ordinals.insert(rejected.input_number)
        {
            return false;
        }
    }
    let mut members = 0usize;
    for group in &result.groups {
        // Existing verifier only groups within its documented size bounds;
        // a match needs at least two distinct admissible input ordinals.
        if group.input_numbers.len() < 2
            || !(1_048_576..=fadda_core::DUPLICATE_MAX_FILE_BYTES)
                .contains(&group.logical_bytes_per_file)
        {
            return false;
        }
        for &number in &group.input_numbers {
            if !(1..=path_count).contains(&number) || !ordinals.insert(number) {
                return false;
            }
        }
        let Some(next) = members.checked_add(group.input_numbers.len()) else {
            return false;
        };
        members = next;
    }
    members
        .checked_add(result.unverified)
        .is_some_and(|accounted| accounted <= eligible)
}

/// Display-only drive-root check. No volume identity, authority, metadata
/// access or path normalization; used only to bind known source letters.
pub(crate) fn appmove_literal_drive(path: &str) -> Option<&str> {
    let b = path.as_bytes();
    if b.len() >= 4 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') {
        Some(&path[..1])
    } else {
        None
    }
}

/// Conservative lexical display subset of the existing mover's target
/// naming rule. The backend sanitizes app names: only show a proposed
/// leaf when that sanitizer cannot change it. No path probing or write
/// authorization; G: is the existing policy, not proof of local identity.
pub(crate) fn appmove_literal_proposal(
    name: &str,
    source_drive: &str,
    target: &str,
) -> Option<String> {
    if !target.eq_ignore_ascii_case("G")
        || source_drive.eq_ignore_ascii_case("G")
        || source_drive.len() != 1
        || !source_drive.as_bytes()[0].is_ascii_alphabetic()
        || name.trim() != name
        || fadda_core::storage::write_guard::validate_component(name).is_err()
    {
        return None;
    }
    Some(format!(r"G:\FaddaApps\{name}"))
}

/// Personal-folder mover uses the source path leaf (not the display name).
/// Decline ambiguous trailing separators, dot/device syntax or drive drift.
pub(crate) fn appmove_folder_literal_proposal(
    path: &str,
    source_drive: &str,
    target: &str,
) -> Option<String> {
    if !target.eq_ignore_ascii_case("G")
        || source_drive.eq_ignore_ascii_case("G")
        || !appmove_literal_drive(path).is_some_and(|d| d.eq_ignore_ascii_case(source_drive))
    {
        return None;
    }
    let parts = path.get(3..)?.split(['\\', '/']).collect::<Vec<_>>();
    if parts
        .iter()
        .any(|part| fadda_core::storage::write_guard::validate_component(part).is_err())
    {
        return None;
    }
    Some(format!(r"G:\FaddaUserFolders\{}", parts.last()?))
}

/// Preserve logical path component order visually as separate paragraphs.
/// Split *before* escaping any controls, so raw bidi marks/newlines cannot
/// manufacture a new display component. This is display-only; no path is
/// normalized, parsed for access, or used to construct an action.
pub(crate) fn ordered_path_display(raw: &str) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    Some(
        raw.split_inclusive(|ch| ch == '\\' || ch == '/')
            .map(|part| {
                part.chars()
                    .map(|ch| {
                        if ch.is_control()
                            || matches!(ch,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                        {
                            format!("\\u{{{:x}}}", u32::from(ch))
                        } else {
                            ch.to_string()
                        }
                    })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

#[derive(Debug, Clone, Copy)]
pub struct SafetyText<'a> {
    pub role: TransferTextRole,
    pub text: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct SafetyAction<'a> {
    pub label: &'a str,
    pub action: &'a UiAction,
    /// Supplied from existing state/authorization; geometry never enables it.
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct MeasureRequest<'a> {
    pub role: TransferTextRole,
    pub text: &'a str,
    pub style: TransferTextStyle,
    pub width: f32,
}

/// Provider must measure the entire original text with the supplied style and
/// available width. A native implementation must establish that none of the
/// text is trimmed or clipped; merely counting UTF-16 units is insufficient.
#[derive(Debug, Clone, Copy)]
pub struct TextMeasurement {
    pub used_width: f32,
    pub occupied_height: f32,
    pub complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowError {
    InvalidWidth,
    InvalidText,
    UnsupportedAction,
    MissingRequiredReadout,
    MeasurementUnavailable,
    IncompleteMeasurement,
    InvalidMeasurement,
    FlowTooTall,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlacedText<'a> {
    pub role: TransferTextRole,
    pub text: &'a str,
    pub style: TransferTextStyle,
    /// Logical, unscrolled geometry.
    pub rect: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlacedAction<'a> {
    pub identity: &'a UiAction,
    pub enabled: bool,
    pub rect: Rect,
    pub label: PlacedText<'a>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeasuredSafetyFlow<'a> {
    pub card: Rect,
    pub text: Vec<PlacedText<'a>>,
    pub action: Option<PlacedAction<'a>>,
}

fn required_readouts(action: &UiAction) -> Option<&'static [TransferTextRole]> {
    use TransferTextRole::*;
    match action {
        UiAction::RefreshTransferHub => Some(&[PageTitle, TransferScopeNotice]),
        UiAction::SetTransferSubTab(_) => Some(&[TransferNavMarker]),
        UiAction::SelectRescueSourceDrive(_) => Some(&[RescueSourceChoice]),
        UiAction::ScanOfflineDrive => Some(&[
            RescueSourceChoice,
            RescueScanSource,
            RescueDestinationWarning,
            RescueDestinationRoot,
        ]),
        UiAction::ConfirmArchiveTarget(_) | UiAction::CreatePersonalBackup(_) => Some(&[
            ArchiveFidelityNote,
            ArchivePrivacyWarning,
            ArchivePathLabel,
            ArchivePath,
        ]),
        UiAction::RestoreBackup(_, _) => Some(&[
            RestoreNoReplacementWarning,
            RestoreSpaceWarning,
            RestoreSourceLabel,
            RestoreSourcePath,
            RestoreTargetLabel,
            RestoreTargetPath,
            RestoreArchiveSize,
            RestoreEntryCount,
        ]),
        UiAction::RescueOfflineProfile(_) => Some(&[
            RescueDestinationWarning,
            RescueDestinationRoot,
            RescueSourcePath,
            RescuePathLabel,
            RescueTargetPath,
        ]),
        _ => None,
    }
}

pub(crate) fn measure_text<'a>(
    text: SafetyText<'a>,
    scale: TextScale,
    width: f32,
    x: f32,
    y: f32,
    measure: &mut impl FnMut(MeasureRequest<'_>) -> Option<TextMeasurement>,
) -> Result<PlacedText<'a>, FlowError> {
    if text.text.trim().is_empty() {
        return Err(FlowError::InvalidText);
    }
    let style = text.role.style(scale);
    let result = measure(MeasureRequest {
        role: text.role,
        text: text.text,
        style,
        width,
    })
    .ok_or(FlowError::MeasurementUnavailable)?;
    if !result.complete {
        return Err(FlowError::IncompleteMeasurement);
    }
    if !result.used_width.is_finite()
        || result.used_width <= 0.0
        || result.used_width > width
        || !result.occupied_height.is_finite()
        || result.occupied_height <= 0.0
    {
        return Err(FlowError::InvalidMeasurement);
    }
    let height = result.occupied_height.ceil();
    if height > MAX_FLOW_DIP || y + height > MAX_FLOW_DIP {
        return Err(FlowError::FlowTooTall);
    }
    Ok(PlacedText {
        role: text.role,
        text: text.text,
        style,
        rect: Rect::new(x, y, width, height),
    })
}

/// Measure then lay out full-width readouts in given order before the action.
/// This only checks geometry and required readout roles; callers are still
/// responsible for correct text/path provenance and action eligibility.
/// Any incomplete measure prevents returning an actionable flow.
pub fn measure_safety_flow<'a>(
    rows: &[SafetyText<'a>],
    action: Option<SafetyAction<'a>>,
    scale: TextScale,
    width: f32,
    mut measure: impl FnMut(MeasureRequest<'_>) -> Option<TextMeasurement>,
) -> Result<MeasuredSafetyFlow<'a>, FlowError> {
    if !width.is_finite() || !(96.0..=MAX_FLOW_DIP).contains(&width) {
        return Err(FlowError::InvalidWidth);
    }
    if rows
        .iter()
        .any(|row| row.role == TransferTextRole::ActionLabel)
    {
        return Err(FlowError::InvalidText);
    }
    if let Some(action) = action {
        let required = required_readouts(action.action).ok_or(FlowError::UnsupportedAction)?;
        if action.enabled
            && required
                .iter()
                .any(|role| !rows.iter().any(|row| row.role == *role))
        {
            return Err(FlowError::MissingRequiredReadout);
        }
    }

    let inner = width - PAD * 2.0;
    let mut y = PAD;
    let mut text = Vec::with_capacity(rows.len());
    for row in rows {
        let placed = measure_text(*row, scale, inner, PAD, y, &mut measure)?;
        y = placed.rect.bottom() + GAP;
        text.push(placed);
    }

    let placed_action = if let Some(action) = action {
        let mut label = measure_text(
            SafetyText {
                role: TransferTextRole::ActionLabel,
                text: action.label,
            },
            scale,
            inner - BUTTON_PAD * 2.0,
            PAD + BUTTON_PAD,
            y + BUTTON_PAD,
            &mut measure,
        )?;
        let min_height = if matches!(
            action.action,
            UiAction::RescueOfflineProfile(_) | UiAction::RestoreBackup(_, _)
        ) {
            32.0
        } else {
            36.0
        };
        let button_height = (label.rect.h + BUTTON_PAD * 2.0).max(min_height);
        let rect = Rect::new(PAD, y, inner, button_height);
        label.rect.y = y + (button_height - label.rect.h) * 0.5;
        y = rect.bottom();
        Some(PlacedAction {
            identity: action.action,
            enabled: action.enabled,
            rect,
            label,
        })
    } else {
        None
    };

    let height = y + PAD;
    if height > MAX_FLOW_DIP {
        return Err(FlowError::FlowTooTall);
    }
    Ok(MeasuredSafetyFlow {
        card: Rect::new(0.0, 0.0, width, height),
        text,
        action: placed_action,
    })
}

/// Per-view scroll projection; no pointer hit survives a new view implicitly.
/// A future host must invalidate stale pointer/pressed identities on reflow.
#[derive(Debug)]
pub struct SafetyFlowView<'flow, 'text> {
    flow: &'flow MeasuredSafetyFlow<'text>,
    pub viewport: Rect,
    pub scroll: f32,
    pub max_scroll: f32,
}

impl<'text> MeasuredSafetyFlow<'text> {
    /// Clamp prior scroll after remeasure (including returning to 100%).
    pub fn view(&self, height: f32, requested_scroll: f32) -> Option<SafetyFlowView<'_, 'text>> {
        if !height.is_finite() || height <= 0.0 || !requested_scroll.is_finite() {
            return None;
        }
        let max_scroll = (self.card.h - height).max(0.0);
        Some(SafetyFlowView {
            flow: self,
            viewport: Rect::new(0.0, 0.0, self.card.w, height),
            scroll: requested_scroll.clamp(0.0, max_scroll),
            max_scroll,
        })
    }
}

impl<'text> SafetyFlowView<'_, 'text> {
    fn project(&self, rect: Rect) -> Rect {
        Rect::new(rect.x, rect.y - self.scroll, rect.w, rect.h)
    }

    /// Visible portion only; never converts presentation readouts into hits.
    pub fn visible_text(&self, row: usize) -> Option<Rect> {
        self.viewport
            .intersect(self.project(self.flow.text.get(row)?.rect))
    }

    /// Refuse pointer hits on partially visible actions. Re-measure and
    /// recalculate from the new view; stale previous button bounds are not used.
    pub fn pointer_target(&self) -> Option<(Rect, &'text UiAction)> {
        let action = self.flow.action.as_ref().filter(|action| action.enabled)?;
        let rect = self.project(action.rect);
        (rect.y >= 0.0 && rect.bottom() <= self.viewport.bottom())
            .then_some((rect, action.identity))
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<&'text UiAction> {
        let (rect, identity) = self.pointer_target()?;
        rect.contains(x, y).then_some(identity)
    }

    /// A UI may scroll to reveal a keyboard target, not activate it.
    /// No full reveal exists when the action does not fit the viewport.
    pub fn scroll_to_action(&self) -> Option<f32> {
        let action = self.flow.action.as_ref().filter(|action| action.enabled)?;
        if action.rect.h > self.viewport.h {
            return None;
        }
        let low = (action.rect.bottom() - self.viewport.h).max(0.0);
        let high = action.rect.y.min(self.max_scroll);
        (low <= high).then(|| self.scroll.clamp(low, high))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TransferTextRole::*;

    // Deliberately synthetic measurement. Models complete hard-wrap at the
    // available width. It is NOT glyph metrics, native RTL, or pixel proof.
    fn mock_measure(request: MeasureRequest<'_>) -> Option<TextMeasurement> {
        assert!(request.style.full_wrap);
        assert!(!request.text.is_empty());
        let units = request.text.chars().count() as f32;
        let size = request.style.size_dip();
        let unwrapped = units * size * 0.56;
        let lines = (unwrapped / request.width).ceil().max(1.0);
        Some(TextMeasurement {
            used_width: unwrapped.min(request.width),
            occupied_height: lines * size * 1.35 + 0.25,
            complete: true,
        })
    }

    fn scale(percent: f32) -> TextScale {
        TextScale::from_percent(percent).unwrap()
    }

    const ARCHIVE_FIDELITY: &str =
        "المحتوى الأساسي للملفات العادية بس. من غير تدفقات بيانات NTFS إضافية، أو تواريخ تعديل، أو مجلدات فاضية.";
    const ARCHIVE_PRIVACY: &str = "ملف النسخة غير مشفّر. احفظه في مكان خاص.";
    const ARCHIVE_PATH: &str =
        r"H:\FaddaData\backups\ملفات مشروع عربي\VeryLongSyntheticUnbrokenFolderComponent";
    const RESCUE_SOURCE: &str = r"E:\Users\أحمد\Documents\LongSyntheticSourceFolder";
    const RESCUE_ROOT: &str = r"G:\FaddaRescue";
    const RESCUE_TARGET: &str = r"G:\FaddaRescue\أحمد\Documents\LongSyntheticDestinationFolder";

    fn row(role: TransferTextRole, text: &str) -> SafetyText<'_> {
        SafetyText { role, text }
    }

    fn archive_rows() -> [SafetyText<'static>; 6] {
        [
            row(CardTitle, "اعمل نسخة من ملفاتك"),
            row(Body, "انقل ملف النسخة بنفسك."),
            row(ArchiveFidelityNote, ARCHIVE_FIDELITY),
            row(ArchivePrivacyWarning, ARCHIVE_PRIVACY),
            row(ArchivePathLabel, "مكان حفظ النسخة الجاية"),
            row(ArchivePath, ARCHIVE_PATH),
        ]
    }

    fn rescue_rows() -> [SafetyText<'static>; 6] {
        [
            row(RescueDestinationWarning, "الحفظ في مجلد جديد:"),
            row(RescueDestinationRoot, RESCUE_ROOT),
            row(Body, "أحمد / المستندات"),
            row(RescueSourcePath, RESCUE_SOURCE),
            row(RescuePathLabel, "مسار الحفظ المقصود:"),
            row(RescueTargetPath, RESCUE_TARGET),
        ]
    }

    #[test]
    fn readout_roles_keep_status_and_scope_separate_from_path_and_drive_identity() {
        for (i, percent) in [100.0, 150.0, 225.0, 100.0].into_iter().enumerate() {
            let scale = TextScale::from_percent(percent).unwrap();
            for (role, sizes, rtl, align) in [
                (ReadoutTitle, [220, 275, 358, 220], true, TextAlign::Right),
                (ReadoutHeading, [140, 196, 280, 140], true, TextAlign::Right),
                (
                    ReadoutNarrative,
                    [120, 180, 270, 120],
                    true,
                    TextAlign::Right,
                ),
                (ReadoutStatus, [125, 188, 281, 125], true, TextAlign::Right),
                (ReadoutPath, [115, 173, 259, 115], false, TextAlign::Left),
                (
                    ReadoutOrderedPath,
                    [115, 173, 259, 115],
                    false,
                    TextAlign::Left,
                ),
                (ReadoutValue, [125, 188, 281, 125], false, TextAlign::Left),
                (ReadoutDrive, [125, 188, 281, 125], false, TextAlign::Center),
            ] {
                let style = role.style(scale);
                assert_eq!(
                    (style.size_tenths, style.rtl, style.align, style.full_wrap),
                    (sizes[i], rtl, align, true)
                );
            }
        }
    }

    #[test]
    fn appmove_literal_proposed_paths_keep_g_policy_and_hold_ambiguous_names() {
        for (name, source, target, expected) in [
            ("App Pro", "C", "G", Some(r"G:\FaddaApps\App Pro")),
            ("ليلى 🧪", "D", "g", Some(r"G:\FaddaApps\ليلى 🧪")),
            ("App Pro", "G", "G", None),
            ("App Pro", "C", "D", None),
            ("App Pro", "C", " G ", None),
            ("App Pro", "CC", "G", None),
            ("App Pro", "?", "G", None),
            ("App:Pro", "C", "G", None),
            (" App Pro", "C", "G", None),
            ("App Pro.", "C", "G", None),
            ("CON.txt", "C", "G", None),
            ("", "C", "G", None),
            ("..", "C", "G", None),
        ] {
            assert_eq!(
                appmove_literal_proposal(name, source, target).as_deref(),
                expected
            );
        }
        for (path, source, target, expected) in [
            (
                r"C:\Users\ليلى\Documents",
                "C",
                "G",
                Some(r"G:\FaddaUserFolders\Documents"),
            ),
            (
                r"D:\Synthetic\مشروع",
                "D",
                "G",
                Some(r"G:\FaddaUserFolders\مشروع"),
            ),
            (r"D:\Synthetic\مشروع", "C", "G", None),
            (r"C:\Users\ليلى\Documents\", "C", "G", None),
            (r"C:\Users\..\Documents", "C", "G", None),
            (r"C:\Users\CON", "C", "G", None),
            (r"\\server\share\Documents", "C", "G", None),
            (r"G:\Documents", "G", "G", None),
            (r"C:\Users\Documents", "C", "D", None),
        ] {
            assert_eq!(
                appmove_folder_literal_proposal(path, source, target).as_deref(),
                expected
            );
        }
    }

    #[test]
    fn appmove_roles_separate_path_name_drive_size_and_scope() {
        for (i, percent) in [100.0, 150.0, 225.0, 100.0].into_iter().enumerate() {
            let scale = TextScale::from_percent(percent).unwrap();
            for (role, sizes, rtl, align) in [
                (
                    AppMovePageTitle,
                    [220, 275, 358, 220],
                    true,
                    TextAlign::Right,
                ),
                (AppMoveHeading, [140, 196, 280, 140], true, TextAlign::Right),
                (AppMoveScope, [120, 180, 270, 120], true, TextAlign::Right),
                (AppMoveStatus, [125, 188, 281, 125], true, TextAlign::Right),
                (AppMoveName, [135, 203, 304, 135], false, TextAlign::Left),
                (AppMovePath, [115, 173, 259, 115], false, TextAlign::Left),
                (
                    AppMoveOrderedPath,
                    [115, 173, 259, 115],
                    false,
                    TextAlign::Left,
                ),
                (AppMoveDrive, [125, 188, 281, 125], false, TextAlign::Center),
                (
                    AppMoveExactBytes,
                    [125, 188, 281, 125],
                    false,
                    TextAlign::Left,
                ),
                (
                    AppMoveEvidence,
                    [120, 180, 270, 120],
                    true,
                    TextAlign::Right,
                ),
                (AppMoveAction, [130, 195, 293, 130], true, TextAlign::Center),
            ] {
                let style = role.style(scale);
                assert_eq!(
                    (style.size_tenths, style.rtl, style.align, style.full_wrap),
                    (sizes[i], rtl, align, true)
                );
            }
        }
    }

    #[test]
    fn recovery_roles_preserve_name_path_sample_and_size_direction() {
        for (i, percent) in [100.0, 150.0, 225.0, 100.0].into_iter().enumerate() {
            let scale = TextScale::from_percent(percent).unwrap();
            for (role, sizes, rtl, align) in [
                (
                    RecoveryPageTitle,
                    [220, 275, 358, 220],
                    true,
                    TextAlign::Right,
                ),
                (
                    RecoveryHeading,
                    [140, 196, 280, 140],
                    true,
                    TextAlign::Right,
                ),
                (RecoveryScope, [120, 180, 270, 120], true, TextAlign::Right),
                (RecoveryStatus, [125, 188, 281, 125], true, TextAlign::Right),
                (
                    RecoverySourceLetter,
                    [125, 188, 281, 125],
                    false,
                    TextAlign::Center,
                ),
                (RecoveryName, [130, 195, 293, 130], false, TextAlign::Left),
                (RecoveryPath, [115, 173, 259, 115], false, TextAlign::Left),
                (
                    RecoveryOrderedPath,
                    [115, 173, 259, 115],
                    false,
                    TextAlign::Left,
                ),
                (
                    RecoveryExactBytes,
                    [125, 188, 281, 125],
                    false,
                    TextAlign::Left,
                ),
                (
                    RecoveryEvidence,
                    [120, 180, 270, 120],
                    true,
                    TextAlign::Right,
                ),
                (
                    RecoverySampleLine,
                    [105, 158, 236, 105],
                    false,
                    TextAlign::Left,
                ),
                (
                    RecoveryAction,
                    [130, 195, 293, 130],
                    true,
                    TextAlign::Center,
                ),
            ] {
                let style = role.style(scale);
                assert_eq!(
                    (style.size_tenths, style.rtl, style.align, style.full_wrap),
                    (sizes[i], rtl, align, true)
                );
            }
        }
    }

    #[test]
    fn duplicate_review_ordinals_and_coverage_fail_closed_on_mismatched_result() {
        use crate::duplicate_review::{DuplicateReview, MatchGroup, RejectedInput};
        let valid = DuplicateReview {
            groups: vec![MatchGroup {
                input_numbers: vec![1, 3],
                logical_bytes_per_file: 1_234_567,
            }],
            rejected: vec![RejectedInput {
                input_number: 2,
                reason: "synthetic".into(),
            }],
            accepted_inputs: 3,
            below_minimum: 1,
            above_maximum: 0,
            unverified: 0,
            limit_reached: false,
        };
        assert!(duplicate_result_matches_inputs(4, &valid));
        assert!(!duplicate_result_matches_inputs(3, &valid));
        assert!(!duplicate_result_matches_inputs(17, &valid));
        for ordinals in [
            vec![],
            vec![1],
            vec![1, 1],
            vec![1, 2],
            vec![0, 3],
            vec![1, 5],
        ] {
            let mut bad = valid.clone();
            bad.groups[0].input_numbers = ordinals;
            assert!(!duplicate_result_matches_inputs(4, &bad));
        }
        for bytes in [0, 1_048_575, fadda_core::DUPLICATE_MAX_FILE_BYTES + 1] {
            let mut bad = valid.clone();
            bad.groups[0].logical_bytes_per_file = bytes;
            assert!(!duplicate_result_matches_inputs(4, &bad));
        }
        let mut bad = valid.clone();
        bad.groups.push(MatchGroup {
            input_numbers: vec![3, 4],
            logical_bytes_per_file: 1_234_567,
        });
        assert!(!duplicate_result_matches_inputs(4, &bad));
        let mut bad = valid.clone();
        bad.rejected.push(bad.rejected[0].clone());
        bad.accepted_inputs = 2;
        assert!(!duplicate_result_matches_inputs(4, &bad));
        let mut bad = valid.clone();
        bad.rejected[0].input_number = 5;
        assert!(!duplicate_result_matches_inputs(4, &bad));
        let mut bad = valid.clone();
        bad.below_minimum = usize::MAX;
        bad.above_maximum = 1;
        assert!(!duplicate_result_matches_inputs(4, &bad));
        let mut bad = valid.clone();
        bad.below_minimum = 2;
        assert!(!duplicate_result_matches_inputs(4, &bad));
        let mut bad = valid.clone();
        bad.unverified = 1;
        assert!(!duplicate_result_matches_inputs(4, &bad));
        let none = DuplicateReview {
            accepted_inputs: 3,
            rejected: valid.rejected.clone(),
            below_minimum: 1,
            unverified: 1,
            limit_reached: true,
            ..Default::default()
        };
        assert!(duplicate_result_matches_inputs(4, &none));
        let all = DuplicateReview {
            rejected: (1..=2)
                .map(|input_number| RejectedInput {
                    input_number,
                    reason: "synthetic".into(),
                })
                .collect(),
            ..Default::default()
        };
        assert!(duplicate_result_matches_inputs(2, &all));
    }

    #[test]
    fn duplicate_role_sizes_keep_exact_ordinals_paths_bytes_separate_from_scope() {
        for (i, percent) in [100.0, 150.0, 225.0, 100.0].into_iter().enumerate() {
            let scale = TextScale::from_percent(percent).unwrap();
            for (role, expected, rtl, weight, align) in [
                (
                    DuplicateTitle,
                    [145, 203, 290, 145],
                    true,
                    TextWeight::Bold,
                    TextAlign::Right,
                ),
                (
                    DuplicateScope,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    DuplicateStatus,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    DuplicateInputOrdinal,
                    [125, 188, 281, 125],
                    false,
                    TextWeight::Bold,
                    TextAlign::Center,
                ),
                (
                    DuplicatePath,
                    [115, 173, 259, 115],
                    false,
                    TextWeight::Regular,
                    TextAlign::Left,
                ),
                (
                    DuplicateOrderedPath,
                    [115, 173, 259, 115],
                    false,
                    TextWeight::Regular,
                    TextAlign::Left,
                ),
                (
                    DuplicateGroupTitle,
                    [130, 195, 293, 130],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    DuplicateLogicalBytes,
                    [120, 180, 270, 120],
                    false,
                    TextWeight::SemiBold,
                    TextAlign::Left,
                ),
                (
                    DuplicateAction,
                    [130, 195, 293, 130],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Center,
                ),
            ] {
                let style = role.style(scale);
                assert_eq!(
                    (
                        style.size_tenths,
                        style.rtl,
                        style.weight,
                        style.align,
                        style.full_wrap
                    ),
                    (expected[i], rtl, weight, align, true)
                );
            }
        }
    }

    #[test]
    fn indexed_share_exact_bytes_distinguish_rounding_and_unknown() {
        let mib = 1u64 << 20;
        let tib = 1u64 << 40;
        for (bytes, total, reported, expected) in [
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
        ] {
            let (label, fraction) = indexed_logical_share_display(bytes, reported, total);
            assert_eq!(label, expected);
            assert_eq!(fraction.is_none(), expected == "غير متاح");
            if let Some(fraction) = fraction {
                assert_eq!(fraction, bytes as f64 / total.unwrap() as f64);
                assert!((0.0..=1.0).contains(&fraction));
            }
        }
    }

    #[test]
    fn ordered_path_parts_preserve_raw_windows_separators_and_escape_control_marks() {
        assert_eq!(ordered_path_display("").as_deref(), None);
        assert_eq!(
            ordered_path_display(r"C:\Users\ليلى\مريم\file.txt").as_deref(),
            Some("C:\\\nUsers\\\nليلى\\\nمريم\\\nfile.txt")
        );
        assert_eq!(
            ordered_path_display(r"\\server\share\مجلد\").as_deref(),
            Some("\\\n\\\nserver\\\nshare\\\nمجلد\\")
        );
        assert_eq!(
            ordered_path_display("C:/a\n\u{202e}/ب").as_deref(),
            Some("C:/\na\\u{a}\\u{202e}/\nب")
        );
    }

    #[test]
    fn smart_tree_roles_measure_labels_paths_and_share_direction() {
        for (i, percent) in [100.0, 150.0, 225.0, 100.0].into_iter().enumerate() {
            let scale = TextScale::from_percent(percent).unwrap();
            for (role, expected, rtl, weight, align) in [
                (
                    SmartReviewTitle,
                    [145, 203, 290, 145],
                    true,
                    TextWeight::Bold,
                    TextAlign::Right,
                ),
                (
                    TreeReviewTitle,
                    [145, 203, 290, 145],
                    true,
                    TextWeight::Bold,
                    TextAlign::Right,
                ),
                (
                    SmartCategoryLabel,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    SmartReviewReason,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    SmartReviewStatus,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    SmartReviewName,
                    [130, 195, 293, 130],
                    false,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    TreeReviewName,
                    [130, 195, 293, 130],
                    false,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    SmartReviewPath,
                    [115, 173, 259, 115],
                    false,
                    TextWeight::Regular,
                    TextAlign::Left,
                ),
                (
                    TreeReviewPath,
                    [115, 173, 259, 115],
                    false,
                    TextWeight::Regular,
                    TextAlign::Left,
                ),
                (
                    TreeOrderedPath,
                    [115, 173, 259, 115],
                    false,
                    TextWeight::Regular,
                    TextAlign::Left,
                ),
                (
                    TreeShareKnown,
                    [120, 180, 270, 120],
                    false,
                    TextWeight::SemiBold,
                    TextAlign::Left,
                ),
                (
                    TreeShareUnknown,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
            ] {
                let style = role.style(scale);
                assert_eq!(
                    (
                        style.size_tenths,
                        style.rtl,
                        style.weight,
                        style.align,
                        style.full_wrap
                    ),
                    (expected[i], rtl, weight, align, true)
                );
            }
        }
    }

    #[test]
    fn cleaner_roles_preserve_rtl_scope_and_ltr_drive_path_logical_values() {
        for (i, percent) in [100.0, 150.0, 225.0, 100.0].into_iter().enumerate() {
            let scale = TextScale::from_percent(percent).unwrap();
            for (role, expected, rtl, weight, align) in [
                (
                    CleanerPageTitle,
                    [220, 275, 358, 220],
                    true,
                    TextWeight::Bold,
                    TextAlign::Right,
                ),
                (
                    CleanerScope,
                    [125, 188, 281, 125],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    CleanerCardTitle,
                    [160, 224, 320, 160],
                    true,
                    TextWeight::Bold,
                    TextAlign::Right,
                ),
                (
                    CleanerStatus,
                    [125, 188, 281, 125],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    CleanerDriveLetter,
                    [135, 203, 304, 135],
                    false,
                    TextWeight::Bold,
                    TextAlign::Center,
                ),
                (
                    CleanerDriveLabel,
                    [130, 195, 293, 130],
                    false,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    CleanerDriveType,
                    [110, 165, 248, 110],
                    false,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    CleanerLogicalValue,
                    [130, 195, 293, 130],
                    false,
                    TextWeight::SemiBold,
                    TextAlign::Left,
                ),
                (
                    CleanerCapacityValue,
                    [130, 195, 293, 130],
                    false,
                    TextWeight::SemiBold,
                    TextAlign::Left,
                ),
                (
                    CleanerItemTitle,
                    [135, 203, 304, 135],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    CleanerItemReason,
                    [115, 173, 259, 115],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    CleanerPath,
                    [110, 165, 248, 110],
                    false,
                    TextWeight::Regular,
                    TextAlign::Left,
                ),
                (
                    CleanerSelectionState,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    CleanerAction,
                    [130, 195, 293, 130],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Center,
                ),
            ] {
                let style = role.style(scale);
                assert_eq!(
                    (
                        style.size_tenths,
                        style.rtl,
                        style.weight,
                        style.align,
                        style.full_wrap
                    ),
                    (expected[i], rtl, weight, align, true)
                );
            }
        }
    }

    #[test]
    fn overview_roles_preserve_full_wrap_and_separate_ltr_drive_path_and_logical_value() {
        for (i, percent) in [100.0, 150.0, 225.0, 100.0].into_iter().enumerate() {
            let scale = TextScale::from_percent(percent).unwrap();
            for (role, expected, rtl, weight, align) in [
                (
                    OverviewTitle,
                    [220, 275, 358, 220],
                    true,
                    TextWeight::Bold,
                    TextAlign::Right,
                ),
                (
                    OverviewScope,
                    [125, 188, 281, 125],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    OverviewStatus,
                    [125, 188, 281, 125],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    OverviewLetter,
                    [130, 195, 293, 130],
                    false,
                    TextWeight::Bold,
                    TextAlign::Center,
                ),
                (
                    OverviewVolumeLabel,
                    [130, 195, 293, 130],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    OverviewVolumeStatus,
                    [115, 173, 259, 115],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    OverviewAction,
                    [130, 195, 293, 130],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Center,
                ),
                (
                    OverviewAdvisoryTitle,
                    [145, 203, 290, 145],
                    true,
                    TextWeight::Bold,
                    TextAlign::Right,
                ),
                (
                    OverviewAdvisoryScope,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    OverviewPath,
                    [115, 173, 259, 115],
                    false,
                    TextWeight::Regular,
                    TextAlign::Left,
                ),
                (
                    OverviewResultReason,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    OverviewLogicalLabel,
                    [110, 165, 248, 110],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    OverviewLogicalValue,
                    [110, 165, 248, 110],
                    false,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
            ] {
                let style = role.style(scale);
                assert_eq!(
                    (
                        style.size_tenths,
                        style.rtl,
                        style.weight,
                        style.align,
                        style.full_wrap
                    ),
                    (expected[i], rtl, weight, align, true)
                );
            }
        }
    }

    #[test]
    fn home_content_roles_scale_titles_scope_and_task_readouts_without_losing_rtl() {
        for (index, percent) in [100.0, 150.0, 225.0, 100.0].into_iter().enumerate() {
            let scale = TextScale::from_percent(percent).unwrap();
            for (role, expected, weight) in [
                (HomePageTitle, [240, 300, 390, 240], TextWeight::Bold),
                (HomeScopeNotice, [135, 203, 304, 135], TextWeight::Regular),
                (HomeGroupHeading, [125, 188, 281, 125], TextWeight::SemiBold),
                (HomeTaskTitle, [150, 225, 338, 150], TextWeight::SemiBold),
                (HomeTaskDetail, [120, 180, 270, 120], TextWeight::Regular),
                (
                    HomeDisclosureTitle,
                    [145, 218, 326, 145],
                    TextWeight::SemiBold,
                ),
                (
                    HomeDisclosureDetail,
                    [120, 180, 270, 120],
                    TextWeight::Regular,
                ),
                (
                    HomeDisclosureState,
                    [115, 173, 259, 115],
                    TextWeight::SemiBold,
                ),
                (HomeStatusNotice, [125, 188, 281, 125], TextWeight::Regular),
            ] {
                let style = role.style(scale);
                assert_eq!(
                    (
                        style.size_tenths,
                        style.rtl,
                        style.weight,
                        style.align,
                        style.full_wrap
                    ),
                    (expected[index], true, weight, TextAlign::Right, true)
                );
            }
        }
    }

    #[test]
    fn shared_sidebar_role_sizes_preserve_rtl_hierarchy_and_ltr_version() {
        for (index, percent) in [100.0, 150.0, 225.0, 100.0].into_iter().enumerate() {
            let scale = TextScale::from_percent(percent).unwrap();
            for (role, expected, rtl, weight, align) in [
                (
                    SidebarBrand,
                    [200, 250, 325, 200],
                    true,
                    TextWeight::Bold,
                    TextAlign::Right,
                ),
                (
                    SidebarSubtitle,
                    [115, 173, 259, 115],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    SidebarNav,
                    [135, 203, 304, 135],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    SidebarActiveNav,
                    [135, 203, 304, 135],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    SidebarActiveMarker,
                    [105, 158, 236, 105],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    SidebarUtility,
                    [125, 188, 281, 125],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    SidebarStatus,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    SidebarUnavailable,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    SidebarVersion,
                    [105, 158, 236, 105],
                    false,
                    TextWeight::Regular,
                    TextAlign::Center,
                ),
            ] {
                let style = role.style(scale);
                assert_eq!(
                    (
                        style.size_tenths,
                        style.rtl,
                        style.weight,
                        style.align,
                        style.full_wrap
                    ),
                    (expected[index], rtl, weight, align, true)
                );
            }
        }
    }

    #[test]
    fn transfer_text_roles_scale_100_150_225_100_with_native_tenths() {
        for (index, percent) in [100.0, 150.0, 225.0, 100.0].into_iter().enumerate() {
            for (role, expected, rtl, weight, align) in [
                (
                    PageTitle,
                    [220, 275, 358, 220],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    CardTitle,
                    [160, 224, 320, 160],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    Body,
                    [130, 195, 293, 130],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    ArchiveFidelityNote,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    ArchivePrivacyWarning,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    ArchivePathLabel,
                    [120, 180, 270, 120],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Right,
                ),
                (
                    ArchivePath,
                    [120, 180, 270, 120],
                    false,
                    TextWeight::Regular,
                    TextAlign::Left,
                ),
                (
                    RescueDestinationWarning,
                    [110, 165, 248, 110],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    RescueDestinationRoot,
                    [110, 165, 248, 110],
                    false,
                    TextWeight::SemiBold,
                    TextAlign::Left,
                ),
                (
                    RescueSourcePath,
                    [110, 165, 248, 110],
                    false,
                    TextWeight::Regular,
                    TextAlign::Left,
                ),
                (
                    RescuePathLabel,
                    [110, 165, 248, 110],
                    true,
                    TextWeight::Regular,
                    TextAlign::Right,
                ),
                (
                    RescueTargetPath,
                    [110, 165, 248, 110],
                    false,
                    TextWeight::SemiBold,
                    TextAlign::Left,
                ),
                (
                    ActionLabel,
                    [130, 195, 293, 130],
                    true,
                    TextWeight::SemiBold,
                    TextAlign::Center,
                ),
            ] {
                let style = role.style(scale(percent));
                assert_eq!(style.size_tenths, expected[index], "{role:?}");
                assert_eq!((style.rtl, style.weight, style.align), (rtl, weight, align));
                assert!(style.full_wrap);
            }
        }
        for invalid in [99.0, 226.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(TextScale::from_percent(invalid).is_none());
        }
    }

    fn assert_flow<'a>(
        rows: &[SafetyText<'a>],
        action: SafetyAction<'a>,
        width: f32,
        viewport: f32,
    ) {
        let mut layouts = Vec::new();
        for percent in [100.0, 150.0, 225.0, 100.0] {
            let flow = measure_safety_flow(rows, Some(action), scale(percent), width, mock_measure)
                .unwrap();
            let placed = flow.action.as_ref().unwrap();
            assert_eq!(placed.identity, action.action);
            assert_eq!(placed.label.text, action.label);
            assert!(placed.enabled);
            assert_eq!(flow.text.len(), rows.len());
            let mut bottom = 0.0;
            for (row, placed_text) in rows.iter().zip(&flow.text) {
                assert_eq!((placed_text.role, placed_text.text), (row.role, row.text));
                assert_eq!(placed_text.style, row.role.style(scale(percent)));
                assert!(placed_text.rect.y > bottom);
                assert!(placed_text.rect.right() <= flow.card.right());
                assert!(placed_text.rect.h > 0.0);
                assert!(placed_text.rect.intersect(placed.rect).is_none());
                bottom = placed_text.rect.bottom();
            }
            assert!(placed.rect.y > bottom);
            assert_eq!(
                placed.label.rect.intersect(placed.rect),
                Some(placed.label.rect)
            );

            // Scroll in increments smaller than a viewport. The visible
            // pieces of every readout must be contiguous from its first to
            // last logical DIP; no pointer hit is created by any text row.
            let start = flow.view(viewport, -10.0).unwrap();
            let max = start.max_scroll;
            let mut covered_until: Vec<_> = flow.text.iter().map(|t| t.rect.y).collect();
            let mut offset = 0.0;
            loop {
                let view = flow.view(viewport, offset).unwrap();
                for (i, covered) in covered_until.iter_mut().enumerate() {
                    if let Some(visible) = view.visible_text(i) {
                        let first = visible.y + view.scroll;
                        let last = visible.bottom() + view.scroll;
                        assert!(first <= *covered + 0.01, "gap in row {i}");
                        *covered = covered.max(last);
                        assert_eq!(
                            view.hit_test(visible.x + visible.w * 0.5, visible.y + visible.h * 0.5),
                            None
                        );
                    }
                }
                if offset == max {
                    break;
                }
                offset = (offset + viewport * 0.5).min(max);
            }
            for (placed_text, covered) in flow.text.iter().zip(covered_until) {
                assert!((covered - placed_text.rect.bottom()).abs() < 0.01);
            }

            let revealed_scroll = start.scroll_to_action().unwrap();
            let revealed = flow.view(viewport, revealed_scroll).unwrap();
            let (button, identity) = revealed.pointer_target().unwrap();
            assert_eq!(identity, action.action);
            assert_eq!(
                revealed.hit_test(button.x + button.w / 2.0, button.y + button.h / 2.0),
                Some(action.action)
            );
            assert_eq!(revealed.hit_test(button.x - 1.0, button.y + 2.0), None);

            // If content overflows, choose a viewport where only half the
            // button appears at its bottom. A clipped button is not clickable.
            let partial = placed.rect.y + placed.rect.h * 0.5 - viewport;
            if partial >= 0.0 && partial <= max {
                let view = flow.view(viewport, partial).unwrap();
                assert!(view.pointer_target().is_none());
                assert_eq!(view.hit_test(placed.rect.x + 1.0, viewport - 1.0), None);
            }
            assert_eq!(flow.view(viewport, max + 500.0).unwrap().scroll, max);
            layouts.push(flow);
        }
        assert!(layouts[0].card.h < layouts[1].card.h);
        assert!(layouts[1].card.h < layouts[2].card.h);
        assert_eq!(layouts[0], layouts[3]);
        // A prior large-text scroll offset is clamped to the recalculated range.
        let old_max = layouts[2].view(viewport, f32::MAX).unwrap().max_scroll;
        let restored = layouts[3].view(viewport, old_max).unwrap();
        assert_eq!(restored.scroll, restored.max_scroll);
    }

    #[test]
    fn archive_warning_path_and_action_reflow_100_150_225_100() {
        let create = UiAction::CreatePersonalBackup("H".into());
        let confirm = UiAction::ConfirmArchiveTarget("H".into());
        for (width, viewport) in [(532.0, 560.0), (352.0, 460.0)] {
            for (identity, label) in [
                (&create, "إنشاء نسخة ملفات"),
                (&confirm, "اعتمد قرص الأرشيف"),
            ] {
                assert_flow(
                    &archive_rows(),
                    SafetyAction {
                        label,
                        action: identity,
                        enabled: true,
                    },
                    width,
                    viewport,
                );
            }
        }
    }

    #[test]
    fn rescue_source_destination_and_copy_reflow_100_150_225_100() {
        let copy = UiAction::RescueOfflineProfile(3);
        for (width, viewport) in [(532.0, 560.0), (352.0, 460.0)] {
            assert_flow(
                &rescue_rows(),
                SafetyAction {
                    label: "نسخ إلى G:",
                    action: &copy,
                    enabled: true,
                },
                width,
                viewport,
            );
        }
    }

    #[test]
    fn disabled_or_missing_rescue_destination_never_gains_a_target() {
        let identity = UiAction::RescueOfflineProfile(3);
        for warning in ["قرص الحفظ G: غير متاح.", "اختار مصدر غير G: للحفظ."]
        {
            let rows = [
                row(RescueDestinationWarning, warning),
                row(RescueDestinationRoot, RESCUE_ROOT),
                row(RescueSourcePath, RESCUE_SOURCE),
            ];
            for percent in [100.0, 150.0, 225.0, 100.0] {
                let disabled = SafetyAction {
                    label: "نسخ إلى G:",
                    action: &identity,
                    enabled: false,
                };
                let flow =
                    measure_safety_flow(&rows, Some(disabled), scale(percent), 352.0, mock_measure)
                        .unwrap();
                assert_eq!(flow.text[0].text, warning);
                let view = flow.view(460.0, f32::MAX).unwrap();
                assert!(view.pointer_target().is_none());
                assert!(view.scroll_to_action().is_none());
                assert_eq!(
                    measure_safety_flow(
                        &rows,
                        Some(SafetyAction {
                            enabled: true,
                            ..disabled
                        }),
                        scale(percent),
                        352.0,
                        mock_measure
                    ),
                    Err(FlowError::MissingRequiredReadout)
                );
            }
        }
    }

    #[test]
    fn incomplete_or_invalid_measurement_never_returns_actionable_geometry() {
        let identity = UiAction::CreatePersonalBackup("H".into());
        let action = SafetyAction {
            label: "إنشاء نسخة ملفات",
            action: &identity,
            enabled: true,
        };
        let rows = archive_rows();
        let valid = TextMeasurement {
            used_width: 100.0,
            occupied_height: 20.0,
            complete: true,
        };
        for (measurement, expected) in [
            (None, FlowError::MeasurementUnavailable),
            (
                Some(TextMeasurement {
                    complete: false,
                    ..valid
                }),
                FlowError::IncompleteMeasurement,
            ),
            (
                Some(TextMeasurement {
                    used_width: 900.0,
                    ..valid
                }),
                FlowError::InvalidMeasurement,
            ),
            (
                Some(TextMeasurement {
                    used_width: 0.0,
                    ..valid
                }),
                FlowError::InvalidMeasurement,
            ),
            (
                Some(TextMeasurement {
                    occupied_height: f32::NAN,
                    ..valid
                }),
                FlowError::InvalidMeasurement,
            ),
            (
                Some(TextMeasurement {
                    occupied_height: 0.0,
                    ..valid
                }),
                FlowError::InvalidMeasurement,
            ),
            (
                Some(TextMeasurement {
                    occupied_height: MAX_FLOW_DIP,
                    ..valid
                }),
                FlowError::FlowTooTall,
            ),
        ] {
            assert_eq!(
                measure_safety_flow(&rows, Some(action), scale(225.0), 352.0, |_| measurement),
                Err(expected)
            );
        }
        // Even if only the action text measured incompletely, no action geometry.
        assert_eq!(
            measure_safety_flow(&rows, Some(action), scale(225.0), 352.0, |request| {
                mock_measure(request).map(|mut m| {
                    m.complete = request.role != ActionLabel;
                    m
                })
            }),
            Err(FlowError::IncompleteMeasurement)
        );
        assert_eq!(
            measure_safety_flow(&rows[..5], Some(action), scale(225.0), 352.0, mock_measure),
            Err(FlowError::MissingRequiredReadout)
        );
        let mut empty = archive_rows();
        empty[5].text = "";
        assert_eq!(
            measure_safety_flow(&empty, Some(action), scale(225.0), 352.0, mock_measure),
            Err(FlowError::InvalidText)
        );
        let unrelated = UiAction::ConfirmClean;
        assert_eq!(
            measure_safety_flow(
                &rows,
                Some(SafetyAction {
                    action: &unrelated,
                    ..action
                }),
                scale(225.0),
                352.0,
                mock_measure
            ),
            Err(FlowError::UnsupportedAction)
        );
        assert_eq!(
            measure_safety_flow(&rows, Some(action), scale(225.0), f32::NAN, mock_measure),
            Err(FlowError::InvalidWidth)
        );
    }

    #[test]
    fn long_unbroken_path_and_short_viewport_keep_readout_and_hit_separate() {
        let long_path = format!(r"H:\{}\ملفات", "LongSyntheticComponent".repeat(80));
        let mut rows = archive_rows();
        rows[5].text = &long_path;
        let identity = UiAction::CreatePersonalBackup("H".into());
        let action = SafetyAction {
            label: "إنشاء نسخة ملفات",
            action: &identity,
            enabled: true,
        };
        let flow =
            measure_safety_flow(&rows, Some(action), scale(225.0), 352.0, mock_measure).unwrap();
        assert_eq!(flow.text[5].text, long_path);
        assert!(flow.text[5].rect.h > 460.0);
        assert_flow(&rows, action, 352.0, 460.0);
        let too_short = flow.view(10.0, f32::MAX).unwrap();
        assert!(too_short.pointer_target().is_none());
        assert!(too_short.scroll_to_action().is_none());
        assert!(flow.view(0.0, 0.0).is_none());
        assert!(flow.view(460.0, f32::NAN).is_none());
    }

    #[test]
    fn restore_action_requires_each_safety_readout_and_preserves_identity() {
        use std::path::PathBuf;
        let source = r"G:\FaddaData\backups\أرشيف صناعي\long-candidate.faddabak";
        let target = r"H:\FaddaRestored";
        let rows = [
            row(CardTitle, "نسخة تجريبية"),
            row(
                RestoreNoReplacementWarning,
                "لو ملف موجود في الوجهة، مش هيتستبدل.",
            ),
            row(RestoreSpaceWarning, "المساحة المطلوبة للاستعادة مش مقاسة"),
            row(RestoreArchiveSize, "حجم ملف النسخة: 1234 B"),
            row(RestoreEntryCount, "3 ملف مُسجّل"),
            row(RestoreSourceLabel, "ملف النسخة اللي هنستعيد منه:"),
            row(RestoreSourcePath, source),
            row(RestoreTargetLabel, "وجهة الاستعادة المعتمدة:"),
            row(RestoreTargetPath, target),
        ];
        let identity = UiAction::RestoreBackup(PathBuf::from(source), "H".into());
        let action = SafetyAction {
            label: "استعادة النسخة",
            action: &identity,
            enabled: true,
        };
        for (width, viewport) in [(532.0, 560.0), (352.0, 460.0)] {
            assert_flow(&rows, action, width, viewport);
        }
        for role in required_readouts(&identity).unwrap() {
            let incomplete: Vec<_> = rows.iter().copied().filter(|r| r.role != *role).collect();
            assert_eq!(
                measure_safety_flow(&incomplete, Some(action), scale(225.0), 352.0, |_| panic!(
                    "missing safety role must reject before measuring"
                )),
                Err(FlowError::MissingRequiredReadout)
            );
            let disabled = measure_safety_flow(
                &incomplete,
                Some(SafetyAction {
                    enabled: false,
                    ..action
                }),
                scale(225.0),
                352.0,
                mock_measure,
            )
            .unwrap();
            assert!(disabled
                .view(460.0, f32::MAX)
                .unwrap()
                .pointer_target()
                .is_none());
        }
    }

    #[test]
    fn restore_receipt_readout_stays_non_actionable_at_all_sizes() {
        let rows = [
            row(Body, "اتحفظ 2 ملف."),
            row(
                RestoreReceiptProof,
                "بيانات الملفات طابقت بصماتها في الأرشيف قبل الحفظ.",
            ),
            row(RestoreReceiptUnread, "الناتج ما اتقراش تاني."),
            row(ArchivePathLabel, "مجلد الحفظ"),
            row(
                RestoreReceiptPath,
                r"H:\FaddaRestored\ملفات عربية\مشروع طويل",
            ),
        ];
        let roles = [
            RestoreNoReplacementWarning,
            RestoreSpaceWarning,
            RestoreSourceLabel,
            RestoreSourcePath,
            RestoreTargetLabel,
            RestoreTargetPath,
            RestoreArchiveSize,
            RestoreEntryCount,
            RestoreReceiptProof,
            RestoreReceiptUnread,
            RestoreNotice,
            RestoreReceiptPath,
            RestoreListPath,
        ];
        for (index, percent) in [100.0, 150.0, 225.0, 100.0].into_iter().enumerate() {
            for role in roles {
                let style = role.style(scale(percent));
                assert_eq!(style.size_tenths, [120, 180, 270, 120][index]);
                assert!(style.full_wrap);
                let path = matches!(
                    role,
                    RestoreSourcePath | RestoreTargetPath | RestoreReceiptPath | RestoreListPath
                );
                assert_eq!(style.rtl, !path);
                assert_eq!(
                    style.align,
                    if path {
                        TextAlign::Left
                    } else {
                        TextAlign::Right
                    }
                );
            }
            let flow =
                measure_safety_flow(&rows, None, scale(percent), 352.0, mock_measure).unwrap();
            assert!(flow.action.is_none());
            for (row, placed) in rows.iter().zip(&flow.text) {
                assert_eq!((row.role, row.text), (placed.role, placed.text));
            }
            let view = flow.view(460.0, f32::MAX).unwrap();
            assert!(view.pointer_target().is_none() && view.scroll_to_action().is_none());
        }
    }

    #[test]
    fn transfer_navigation_refresh_and_scan_require_checked_role_readouts() {
        use crate::state::TransferSubTab;
        let refresh = UiAction::RefreshTransferHub;
        let nav = UiAction::SetTransferSubTab(TransferSubTab::LanTransfer);
        let choose = UiAction::SelectRescueSourceDrive("E".into());
        let scan = UiAction::ScanOfflineDrive;
        let refresh_rows = [
            row(PageTitle, "نسخ الملفات واستعادتها"),
            row(
                TransferScopeNotice,
                "مش لنقل ويندوز أو البرامج أو الإعدادات.",
            ),
        ];
        let nav_rows = [row(TransferNavMarker, "انتقل للتبويب")];
        let choose_rows = [row(RescueSourceChoice, "اختار قرص المصدر")];
        let scan_rows = [
            row(RescueSourceChoice, "القرص المختار للفحص"),
            row(RescueScanSource, "E:"),
            row(RescueDestinationWarning, "الحفظ في مجلد جديد:"),
            row(RescueDestinationRoot, r"G:\FaddaRescue"),
        ];
        for (identity, label, rows) in [
            (&refresh, "تحديث الأقراص", refresh_rows.as_slice()),
            (&nav, "استقبال ملفات", nav_rows.as_slice()),
            (&choose, "E:", choose_rows.as_slice()),
            (&scan, "فحص القرص", scan_rows.as_slice()),
        ] {
            for percent in [100.0, 150.0, 225.0, 100.0] {
                let action = SafetyAction {
                    label,
                    action: identity,
                    enabled: true,
                };
                let flow =
                    measure_safety_flow(rows, Some(action), scale(percent), 352.0, mock_measure)
                        .unwrap();
                let view = flow.view(460.0, f32::MAX).unwrap();
                assert_eq!(view.pointer_target().unwrap().1, identity);
                for required in required_readouts(identity).unwrap() {
                    let missing: Vec<_> = rows
                        .iter()
                        .copied()
                        .filter(|r| r.role != *required)
                        .collect();
                    assert_eq!(
                        measure_safety_flow(
                            &missing,
                            Some(action),
                            scale(percent),
                            352.0,
                            mock_measure
                        ),
                        Err(FlowError::MissingRequiredReadout)
                    );
                }
            }
        }
        for blocked in [
            UiAction::StartLanReceive,
            UiAction::ExportProductKeys,
            UiAction::ToggleRevealKey("synthetic".into()),
        ] {
            assert_eq!(
                measure_safety_flow(
                    &nav_rows,
                    Some(SafetyAction {
                        label: "غير متاح",
                        action: &blocked,
                        enabled: true
                    }),
                    scale(225.0),
                    352.0,
                    mock_measure
                ),
                Err(FlowError::UnsupportedAction)
            );
        }
    }
}
