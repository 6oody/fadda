//! Test-only state and render projection for a future read-only WinGet review
//! pane. No native picker, worker, file access, command, network or install.
//! The existing Transfer action dispatcher is intentionally not changed.
use crate::layout::UiAction;
use crate::state::TransferSubTab;
use fadda_mover::{
    review_winget_export_bytes, WinGetDeclaredChannel, WinGetDeclaredScope, WinGetDeclaredVersion,
    WinGetNextReview, WinGetPackageReview, WinGetReviewError, WinGetReviewEvidence,
    WinGetReviewPlan, WinGetWarningDeclaration, MAX_WINGET_EXPORT_REVIEW_BYTES,
};
use std::sync::Arc;

const PAGE_SIZE: usize = 20;
const MAX_ROWS: usize = 1024;
type Ticket = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Location {
    Elsewhere,
    LegacyTransfer,
    WinGetReview,
}

// Proposed seam, not connected to the native dispatcher: legacy behavior
// remains unchanged; review entry and refresh must not load the Transfer hub.
fn legacy_hub_allowed(location: Location) -> bool {
    location == Location::LegacyTransfer
}

fn legacy_action_allowed(location: Location, action: &UiAction) -> bool {
    if location != Location::WinGetReview {
        return true;
    }
    !matches!(
        action,
        UiAction::RefreshTransferHub
            | UiAction::ConfirmArchiveTarget(_)
            | UiAction::CreatePersonalBackup(_)
            | UiAction::RestoreBackup(..)
            | UiAction::StartLanReceive
            | UiAction::SelectRescueSourceDrive(_)
            | UiAction::ScanOfflineDrive
            | UiAction::RescueOfflineProfile(_)
            | UiAction::ToggleRevealKey(_)
            | UiAction::ExportProductKeys
            | UiAction::ElevateAdmin
    )
}

#[derive(Debug, Clone)]
struct Ready {
    ticket: Ticket,
    plan: Arc<WinGetReviewPlan>,
    page: usize,
    detail: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Failure {
    TooLarge,
    InvalidOrUnsupported,
    Contract,
}

#[derive(Debug, Clone)]
enum Phase {
    Empty,
    Choosing {
        ticket: Ticket,
        prior: Option<Ready>,
    },
    Pending {
        ticket: Ticket,
        warnings: WinGetWarningDeclaration,
    },
    Ready(Ready),
    Failed(Failure),
    Exhausted,
}

#[derive(Debug, Clone)]
struct Pane {
    location: Location,
    serial: Ticket,
    phase: Phase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReviewRequest {
    ticket: Ticket,
    warnings: WinGetWarningDeclaration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReviewAction {
    Clear(Ticket),
    Previous(Ticket),
    Next(Ticket),
    Row(Ticket, usize),
}

impl Pane {
    fn new() -> Self {
        Self {
            location: Location::Elsewhere,
            serial: 0,
            phase: Phase::Empty,
        }
    }

    fn navigate(&mut self, location: Location) {
        if self.location == Location::WinGetReview && location != self.location {
            self.phase = Phase::Empty;
        }
        self.location = location;
    }

    fn next_ticket(&mut self) -> Option<Ticket> {
        let Some(next) = self.serial.checked_add(1) else {
            self.phase = Phase::Exhausted;
            return None;
        };
        self.serial = next;
        Some(next)
    }

    // Called ONLY by synthetic tests; no actual selector or IO implemented.
    fn begin_selection(&mut self) -> Option<Ticket> {
        if self.location != Location::WinGetReview
            || matches!(
                self.phase,
                Phase::Choosing { .. } | Phase::Pending { .. } | Phase::Exhausted
            )
        {
            return None;
        }
        let ticket = self.next_ticket()?;
        let prior = match &self.phase {
            Phase::Ready(ready) => Some(ready.clone()),
            _ => None,
        };
        self.phase = Phase::Choosing { ticket, prior };
        Some(ticket)
    }

    fn cancel_selection(&mut self, ticket: Ticket) {
        if self.location != Location::WinGetReview {
            return;
        }
        let Phase::Choosing {
            ticket: expected,
            prior,
        } = &self.phase
        else {
            return;
        };
        if *expected != ticket {
            return;
        }
        // Rebind the restored snapshot; old queued row/page actions are stale
        // even though the same plan/page/detail becomes visible again.
        self.phase = match prior {
            Some(ready) => Phase::Ready(Ready {
                ticket,
                ..ready.clone()
            }),
            None => Phase::Empty,
        };
    }

    fn accept_length(
        &mut self,
        ticket: Ticket,
        length: usize,
        warnings: WinGetWarningDeclaration,
    ) -> Option<ReviewRequest> {
        if self.location != Location::WinGetReview
            || !matches!(self.phase, Phase::Choosing { ticket: expected, .. } if expected == ticket)
        {
            return None;
        }
        if length > MAX_WINGET_EXPORT_REVIEW_BYTES {
            self.phase = Phase::Failed(Failure::TooLarge);
            return None;
        }
        self.phase = Phase::Pending { ticket, warnings };
        Some(ReviewRequest { ticket, warnings })
    }

    // Inject a plan from the actual pure parser, never a native worker result.
    fn complete(
        &mut self,
        request: ReviewRequest,
        result: Result<WinGetReviewPlan, WinGetReviewError>,
    ) {
        if self.location != Location::WinGetReview
            || !matches!(self.phase, Phase::Pending { ticket, warnings }
                if ticket == request.ticket && warnings == request.warnings)
        {
            return;
        }
        self.phase = match result {
            Ok(plan)
                if plan.rows().len() <= MAX_ROWS
                    && plan.warning_declaration() == request.warnings
                    && plan.export_coverage() == WinGetReviewEvidence::ExportOnlyNotComplete
                    && plan.manifest_authentication() == WinGetReviewEvidence::NotVerified =>
            {
                Phase::Ready(Ready {
                    ticket: request.ticket,
                    plan: Arc::new(plan),
                    page: 0,
                    detail: None,
                })
            }
            Ok(_) => Phase::Failed(Failure::Contract),
            Err(WinGetReviewError::InputTooLarge) => Phase::Failed(Failure::TooLarge),
            Err(_) => Phase::Failed(Failure::InvalidOrUnsupported),
        };
    }

    fn current_ticket(&self) -> Ticket {
        match &self.phase {
            Phase::Choosing { ticket, .. } | Phase::Pending { ticket, .. } => *ticket,
            Phase::Ready(ready) => ready.ticket,
            _ => self.serial,
        }
    }

    // One gate for both pointer and keyboard projections. The enum itself
    // offers only review-local, read-only controls.
    fn allowed(&self, action: ReviewAction) -> bool {
        if self.location != Location::WinGetReview {
            return false;
        }
        match action {
            ReviewAction::Clear(ticket) => {
                ticket == self.current_ticket() && !matches!(self.phase, Phase::Empty)
            }
            ReviewAction::Previous(ticket) => {
                matches!(&self.phase, Phase::Ready(ready) if ready.ticket == ticket && ready.page > 0)
            }
            ReviewAction::Next(ticket) => {
                matches!(&self.phase, Phase::Ready(ready) if ready.ticket == ticket
                    && ready.page + 1 < ready.plan.rows().len().div_ceil(PAGE_SIZE))
            }
            ReviewAction::Row(ticket, index) => {
                matches!(&self.phase, Phase::Ready(ready) if ready.ticket == ticket
                    && index >= ready.page * PAGE_SIZE
                    && index < ((ready.page + 1) * PAGE_SIZE).min(ready.plan.rows().len()))
            }
        }
    }

    fn act(&mut self, action: ReviewAction) -> bool {
        if !self.allowed(action) {
            return false;
        }
        if matches!(action, ReviewAction::Clear(_)) {
            self.phase = Phase::Empty;
            return true;
        }
        let Phase::Ready(ready) = &mut self.phase else {
            return false;
        };
        match action {
            ReviewAction::Previous(_) => {
                ready.page -= 1;
                ready.detail = None;
            }
            ReviewAction::Next(_) => {
                ready.page += 1;
                ready.detail = None;
            }
            ReviewAction::Row(_, index) => {
                ready.detail = (ready.detail != Some(index)).then_some(index);
            }
            ReviewAction::Clear(_) => unreachable!(),
        }
        true
    }

    fn projection(&self) -> Option<Projection<'_>> {
        if self.location != Location::WinGetReview {
            return None;
        }
        let mut view = Projection {
            title: "خطة البرامج",
            scope: "خطة مراجعة فقط؛ لم يتم نقل أو تثبيت أي برنامج.",
            coverage: "القائمة مش كل البرامج المثبتة.",
            picker: "اختيار ملف WinGet غير متاح في النسخة الحالية",
            headline: "",
            count: None,
            warnings: None,
            page: None,
            rows: Vec::new(),
            detail: None,
            controls: Vec::new(),
        };
        let ticket = self.current_ticket();
        if self.allowed(ReviewAction::Clear(ticket)) {
            view.controls.push(ReviewAction::Clear(ticket));
        }
        view.headline = match &self.phase {
            Phase::Empty => "لسه مفيش خطة للمراجعة.",
            Phase::Choosing { .. } => "اختيار ملف جديد؛ الخطة السابقة مخفية.",
            Phase::Pending { .. } => "جاري مراجعة البيانات؛ الخطة السابقة مخفية.",
            Phase::Failed(Failure::TooLarge) => "حجم الملف أكبر من حد المراجعة.",
            Phase::Failed(Failure::InvalidOrUnsupported) => "الملف غير صالح أو غير مدعوم للمراجعة.",
            Phase::Failed(Failure::Contract) => "نتيجة المراجعة غير متطابقة؛ مفيش خطة معروضة.",
            Phase::Exhausted => "مراجعة جديدة غير متاحة في الجلسة دي.",
            Phase::Ready(ready) => {
                let count = ready.plan.rows().len();
                let pages = count.div_ceil(PAGE_SIZE);
                view.count = Some(count);
                view.warnings = Some(WarningProjection::from(ready.plan.warning_declaration()));
                let start = ready.page * PAGE_SIZE;
                let end = (start + PAGE_SIZE).min(count);
                for (offset, row) in ready.plan.rows()[start..end].iter().enumerate() {
                    let index = start + offset;
                    view.rows.push(RowProjection { index, row });
                    view.controls.push(ReviewAction::Row(ticket, index));
                }
                view.detail = ready
                    .detail
                    .filter(|&i| (start..end).contains(&i))
                    .map(|i| RowProjection {
                        index: i,
                        row: &ready.plan.rows()[i],
                    });
                for action in [ReviewAction::Previous(ticket), ReviewAction::Next(ticket)] {
                    if self.allowed(action) {
                        view.controls.push(action);
                    }
                }
                if count == 0 {
                    "مفيش عناصر مُعلنة في الملف؛ ده مش دليل إن الجهاز مفيهوش برامج."
                } else {
                    view.page = Some((ready.page + 1, pages));
                    "العناصر المُعلنة للمراجعة فقط."
                }
            }
        };
        Some(view)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WarningProjection {
    NotProvided,
    CallerDeclared {
        warnings: Option<u64>,
        unmatched: Option<u64>,
    },
}
impl From<WinGetWarningDeclaration> for WarningProjection {
    fn from(value: WinGetWarningDeclaration) -> Self {
        match value {
            WinGetWarningDeclaration::NotProvided => Self::NotProvided,
            WinGetWarningDeclaration::CallerDeclared {
                warning_count,
                unmatched_application_count,
            } => Self::CallerDeclared {
                warnings: warning_count,
                unmatched: unmatched_application_count,
            },
        }
    }
}

impl WarningProjection {
    fn text(self) -> String {
        let count =
            |value: Option<u64>| value.map_or_else(|| "غير معروف".to_owned(), |n| n.to_string());
        match self {
            Self::NotProvided => "عدد التحذيرات والبرامج غير المطابقة: غير معروف.".into(),
            Self::CallerDeclared {
                warnings,
                unmatched,
            } => format!(
                "حسب ما أدخلته: التحذيرات {}، البرامج غير المطابقة {}. القائمة مش حصر كامل.",
                count(warnings),
                count(unmatched)
            ),
        }
    }
}

// All technical strings remain exact borrowed values, not interpolated into
// mixed-direction Arabic labels. Actual native wrapping/geometry is untested.
struct Projection<'a> {
    title: &'static str,
    scope: &'static str,
    coverage: &'static str,
    picker: &'static str,
    headline: &'static str,
    count: Option<usize>,
    warnings: Option<WarningProjection>,
    page: Option<(usize, usize)>,
    rows: Vec<RowProjection<'a>>,
    detail: Option<RowProjection<'a>>,
    controls: Vec<ReviewAction>,
}

struct RowProjection<'a> {
    index: usize,
    row: &'a WinGetPackageReview,
}

impl<'a> RowProjection<'a> {
    fn identifier(&self) -> &'a str {
        self.row.package_identifier()
    }

    fn version(&self) -> (&'static str, Option<&'a str>) {
        match self.row.declared_version() {
            WinGetDeclaredVersion::Missing => ("الإصدار غير مُعلن", None),
            WinGetDeclaredVersion::EmptyDeclared => ("الإصدار مُعلن كقيمة فارغة", Some("")),
            WinGetDeclaredVersion::UnknownOrUnpinnedDeclared(value) => {
                ("إصدار غير مُثبّت أو غير معروف", Some(value))
            }
            WinGetDeclaredVersion::ExactDeclaredString(value) => ("الإصدار المُعلن فقط", Some(value)),
        }
    }

    fn channel(&self) -> (&'static str, Option<&'a str>) {
        match self.row.declared_channel() {
            WinGetDeclaredChannel::Missing => ("القناة غير مُعلنة", None),
            WinGetDeclaredChannel::EmptyDeclared => ("القناة مُعلنة كقيمة فارغة", Some("")),
            WinGetDeclaredChannel::Named(value) => ("القناة المُعلنة فقط", Some(value)),
        }
    }

    fn scope(&self) -> &'static str {
        match self.row.declared_scope() {
            WinGetDeclaredScope::NotDeclared => "نطاق التثبيت غير مُعلن",
            WinGetDeclaredScope::User => "نطاق مُعلن: المستخدم",
            WinGetDeclaredScope::Machine => "نطاق مُعلن: الجهاز",
        }
    }

    fn declared_source(&self) -> (&'a str, &'a str, &'a str) {
        let source = self.row.source();
        (source.name(), source.identifier(), source.source_type())
    }

    fn flags(&self) -> [bool; 4] {
        [
            self.row.same_id_across_sources_ambiguous(),
            self.row.unicode_identity_review_required(),
            self.row.initial_override_arguments_present(),
            self.row.initial_custom_switches_present(),
        ]
    }

    fn next_review(&self) -> &'static str {
        match self.row.next_review() {
            WinGetNextReview::ResolveSameIdAcrossSources => "راجع المعرّف المتكرر بين المصادر.",
            WinGetNextReview::ReviewUnicodeIdentityBeforeReinstall => {
                "راجع هوية الاسم قبل أي إعادة تثبيت."
            }
            WinGetNextReview::ReviewRedactedInstallArguments => {
                "راجع وجود خيارات تثبيت غير معروضة؛ لم تُشغّل."
            }
            WinGetNextReview::PinVersionAndReviewSource => "حدّد الإصدار وراجع المصدر.",
            WinGetNextReview::VerifySourceVersionAndLocalOfflinePackageBeforeUserReinstall => {
                "راجع المصدر والإصدار ووجود حزمة محلية قبل أي إعادة تثبيت يدوية."
            }
        }
    }

    fn evidence(&self) -> [(WinGetReviewEvidence, &'static str); 10] {
        [
            (self.row.source_trust(), "المصدر غير متحقق منه"),
            (self.row.version_availability(), "توفر الإصدار لم يُفحص"),
            (
                self.row.target_installation(),
                "حالة البرنامج على الجهاز الهدف لم تُفحص",
            ),
            (self.row.offline_package(), "وجود حزمة بدون إنترنت لم يُفحص"),
            (
                self.row.installer_digest(),
                "بصمة حزمة التثبيت غير متحقق منها",
            ),
            (
                self.row.license_or_activation(),
                "الترخيص والتفعيل غير متحقق منهما",
            ),
            (self.row.actual_installation(), "لم يتم تثبيت برنامج"),
            (self.row.binary_transfer(), "لم يتم نقل ملفات البرامج"),
            (self.row.settings_transfer(), "لم يتم نقل إعدادات البرامج"),
            (self.row.command_generated(), "لم يتم إنشاء أمر تثبيت"),
        ]
    }
}

fn entered() -> Pane {
    let mut pane = Pane::new();
    pane.navigate(Location::WinGetReview);
    pane
}

const WARN: WinGetWarningDeclaration = WinGetWarningDeclaration::NotProvided;

fn export(groups: &str) -> String {
    format!(
        r#"{{"$schema":"https://aka.ms/winget-packages.schema.2.0.json","Sources":[{groups}]}}"#
    )
}
fn source(id: &str, rows: &str) -> String {
    format!(
        r#"{{"SourceDetails":{{"Name":"مصدر مُعلن","Identifier":"{id}","Argument":"PRIVATE_SOURCE_SENTINEL","Type":"Microsoft.PreIndexed.Package"}},"Packages":[{rows}]}}"#
    )
}
fn packages(count: usize) -> String {
    if count == 0 {
        return export("");
    }
    let rows = (0..count)
        .map(|i| format!(r#"{{"PackageIdentifier":"Example.App{i}","Version":"1.0"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    export(&source("Example.Source", &rows))
}
fn start(pane: &mut Pane, bytes: &[u8], warnings: WinGetWarningDeclaration) -> ReviewRequest {
    let ticket = pane.begin_selection().unwrap();
    pane.accept_length(ticket, bytes.len(), warnings).unwrap()
}
fn review(pane: &mut Pane, payload: &str, warnings: WinGetWarningDeclaration) -> Ticket {
    let bytes = payload.as_bytes();
    let request = start(pane, bytes, warnings);
    let original = bytes.to_vec();
    pane.complete(request, review_winget_export_bytes(bytes, warnings));
    assert_eq!(bytes, original);
    request.ticket
}

#[test]
fn review_scope_no_hub_and_legacy_guard_contract() {
    assert!(!legacy_hub_allowed(Location::Elsewhere));
    assert!(!legacy_hub_allowed(Location::WinGetReview));
    assert!(legacy_hub_allowed(Location::LegacyTransfer));
    let stale = [
        UiAction::RefreshTransferHub,
        UiAction::ConfirmArchiveTarget("synthetic".into()),
        UiAction::CreatePersonalBackup("synthetic".into()),
        UiAction::RestoreBackup("synthetic".into(), "synthetic".into()),
        UiAction::StartLanReceive,
        UiAction::SelectRescueSourceDrive("synthetic".into()),
        UiAction::ScanOfflineDrive,
        UiAction::RescueOfflineProfile(0),
        UiAction::ToggleRevealKey("synthetic".into()),
        UiAction::ExportProductKeys,
        UiAction::ElevateAdmin,
    ];
    for action in stale {
        assert!(!legacy_action_allowed(Location::WinGetReview, &action));
        assert!(legacy_action_allowed(Location::LegacyTransfer, &action));
    }
    assert!(legacy_action_allowed(
        Location::WinGetReview,
        &UiAction::SetTransferSubTab(TransferSubTab::BackupRestore),
    ));
}

#[test]
fn no_selection_outside_review_and_initial_projection_is_read_only() {
    let mut pane = Pane::new();
    assert!(pane.begin_selection().is_none());
    assert!(pane.projection().is_none());
    pane.navigate(Location::LegacyTransfer);
    assert!(pane.begin_selection().is_none());
    pane.navigate(Location::WinGetReview);
    let view = pane.projection().unwrap();
    assert_eq!(view.title, "خطة البرامج");
    assert!(view.scope.contains("لم يتم نقل أو تثبيت"));
    assert!(view.coverage.contains("مش كل البرامج"));
    assert!(view.picker.contains("غير متاح"));
    assert!(view.rows.is_empty() && view.controls.is_empty() && view.count.is_none());
}

#[test]
fn choosing_pending_hide_old_plan_and_cancel_restores_new_generation() {
    let mut pane = entered();
    let old = review(&mut pane, &packages(25), WARN);
    assert!(pane.act(ReviewAction::Next(old)));
    assert!(pane.act(ReviewAction::Row(old, 20)));
    let fresh = pane.begin_selection().unwrap();
    assert_ne!(old, fresh);
    assert!(pane.begin_selection().is_none());
    let view = pane.projection().unwrap();
    assert!(view.rows.is_empty() && view.count.is_none() && view.detail.is_none());
    assert!(!pane.act(ReviewAction::Clear(old)));
    pane.cancel_selection(old);
    assert!(pane.projection().unwrap().rows.is_empty());
    pane.cancel_selection(fresh);
    let view = pane.projection().unwrap();
    assert_eq!(view.page, Some((2, 2)));
    assert_eq!(view.detail.unwrap().index, 20);
    assert!(!pane.allowed(ReviewAction::Row(old, 20)));
    assert!(pane.allowed(ReviewAction::Row(fresh, 20)));
    assert!(pane.act(ReviewAction::Row(fresh, 20)));
    assert!(pane.projection().unwrap().detail.is_none());
}

#[test]
fn first_selection_cancel_keeps_empty() {
    let mut pane = entered();
    let ticket = pane.begin_selection().unwrap();
    pane.cancel_selection(ticket);
    assert!(matches!(pane.phase, Phase::Empty));
    assert_eq!(pane.projection().unwrap().count, None);
}

#[test]
fn bounded_selection_rejects_oversize_and_retires_prior() {
    let mut pane = entered();
    review(&mut pane, &packages(1), WARN);
    let ticket = pane.begin_selection().unwrap();
    assert!(pane
        .accept_length(ticket, MAX_WINGET_EXPORT_REVIEW_BYTES + 1, WARN)
        .is_none());
    let view = pane.projection().unwrap();
    assert!(view.headline.contains("حد المراجعة"));
    assert!(view.rows.is_empty() && view.count.is_none());
    let next = pane.begin_selection().unwrap();
    assert!(pane
        .accept_length(next, MAX_WINGET_EXPORT_REVIEW_BYTES, WARN)
        .is_some());
    assert!(pane.begin_selection().is_none());
}

#[test]
fn pending_wrong_ticket_or_warning_and_stale_completion_are_ignored() {
    let mut pane = entered();
    let payload = packages(1);
    let request = start(&mut pane, payload.as_bytes(), WARN);
    let wrong = ReviewRequest {
        ticket: request.ticket + 1,
        ..request
    };
    pane.complete(wrong, review_winget_export_bytes(payload.as_bytes(), WARN));
    let wrong = ReviewRequest {
        warnings: WinGetWarningDeclaration::CallerDeclared {
            warning_count: Some(0),
            unmatched_application_count: None,
        },
        ..request
    };
    pane.complete(wrong, review_winget_export_bytes(payload.as_bytes(), WARN));
    assert!(matches!(pane.phase, Phase::Pending { .. }));
    pane.complete(
        request,
        review_winget_export_bytes(payload.as_bytes(), WARN),
    );
    assert_eq!(pane.projection().unwrap().count, Some(1));
    pane.complete(request, Err(WinGetReviewError::JsonSyntax));
    assert_eq!(pane.projection().unwrap().count, Some(1));
}

#[test]
fn mismatched_parser_warning_result_fails_closed_without_old_plan() {
    let mut pane = entered();
    review(&mut pane, &packages(1), WARN);
    let payload = packages(2);
    let request = start(&mut pane, payload.as_bytes(), WARN);
    let other = WinGetWarningDeclaration::CallerDeclared {
        warning_count: Some(0),
        unmatched_application_count: Some(0),
    };
    pane.complete(
        request,
        review_winget_export_bytes(payload.as_bytes(), other),
    );
    assert!(matches!(pane.phase, Phase::Failed(Failure::Contract)));
    assert!(pane.projection().unwrap().rows.is_empty());
}

#[test]
fn parser_error_does_not_display_prior_plan_or_input() {
    let mut pane = entered();
    review(&mut pane, &packages(1), WARN);
    let payload = "SYNTHETIC_INVALID_PRIVATE_MARKER";
    review(&mut pane, payload, WARN);
    let view = pane.projection().unwrap();
    assert!(view.headline.contains("غير صالح"));
    assert!(!view.headline.contains(payload));
    assert!(view.rows.is_empty() && view.count.is_none() && view.warnings.is_none());
}

#[test]
fn leaving_and_reentering_drops_pending_and_disallows_old_controls() {
    let mut pane = entered();
    let payload = packages(1);
    let request = start(&mut pane, payload.as_bytes(), WARN);
    pane.navigate(Location::LegacyTransfer);
    assert!(pane.projection().is_none());
    pane.complete(
        request,
        review_winget_export_bytes(payload.as_bytes(), WARN),
    );
    pane.navigate(Location::WinGetReview);
    pane.complete(
        request,
        review_winget_export_bytes(payload.as_bytes(), WARN),
    );
    assert!(matches!(pane.phase, Phase::Empty));
    assert!(!pane.act(ReviewAction::Row(request.ticket, 0)));
}

#[test]
fn clear_pending_then_new_review_ignores_old_completion() {
    let mut pane = entered();
    let old = packages(1);
    let old_request = start(&mut pane, old.as_bytes(), WARN);
    assert!(pane.act(ReviewAction::Clear(old_request.ticket)));
    let fresh = packages(2);
    let fresh_request = start(&mut pane, fresh.as_bytes(), WARN);
    pane.complete(
        old_request,
        review_winget_export_bytes(old.as_bytes(), WARN),
    );
    assert!(pane.projection().unwrap().count.is_none());
    pane.complete(
        fresh_request,
        review_winget_export_bytes(fresh.as_bytes(), WARN),
    );
    assert_eq!(pane.projection().unwrap().count, Some(2));
    assert!(!pane.act(ReviewAction::Clear(old_request.ticket)));
}

#[test]
fn zero_declared_rows_is_not_empty_installed_inventory() {
    let mut pane = entered();
    let ticket = review(&mut pane, &packages(0), WARN);
    let view = pane.projection().unwrap();
    assert_eq!(view.count, Some(0));
    assert_eq!(view.page, None);
    assert!(view.headline.contains("مش دليل"));
    assert_eq!(view.controls, [ReviewAction::Clear(ticket)]);
    assert!(view.rows.is_empty());
    assert!(view.warnings.unwrap().text().contains("غير معروف"));
}

#[test]
fn warning_counts_unknown_zero_and_nonzero_distinct() {
    let mut pane = entered();
    for (warning, unmatched) in [
        (None, None),
        (Some(0), None),
        (Some(0), Some(0)),
        (Some(5), Some(2)),
    ] {
        let declared = WinGetWarningDeclaration::CallerDeclared {
            warning_count: warning,
            unmatched_application_count: unmatched,
        };
        review(&mut pane, &packages(1), declared);
        let projection = pane.projection().unwrap();
        let evidence = projection.warnings.unwrap();
        assert_eq!(
            evidence,
            WarningProjection::CallerDeclared {
                warnings: warning,
                unmatched
            }
        );
        let text = evidence.text();
        assert!(text.contains("حسب ما أدخلته") && text.contains("مش حصر كامل"));
        assert!(projection.coverage.contains("مش كل البرامج"));
    }
}

#[test]
fn every_declared_row_reachable_at_maximum_without_wrap() {
    let mut pane = entered();
    let ticket = review(&mut pane, &packages(MAX_ROWS), WARN);
    let mut visited = Vec::new();
    for page in 1..=MAX_ROWS.div_ceil(PAGE_SIZE) {
        let projection = pane.projection().unwrap();
        assert_eq!(projection.page, Some((page, MAX_ROWS.div_ceil(PAGE_SIZE))));
        assert_eq!(projection.count, Some(MAX_ROWS));
        assert!(projection.rows.len() <= PAGE_SIZE);
        for row in &projection.rows {
            assert!(projection
                .controls
                .contains(&ReviewAction::Row(ticket, row.index)));
            visited.push(row.index);
        }
        assert_eq!(
            pane.act(ReviewAction::Next(ticket)),
            page < MAX_ROWS.div_ceil(PAGE_SIZE)
        );
    }
    assert_eq!(visited, (0..MAX_ROWS).collect::<Vec<_>>());
    assert!(pane.act(ReviewAction::Previous(ticket)));
}

#[test]
fn page_change_and_offpage_detail_actions_are_guarded() {
    let mut pane = entered();
    let ticket = review(&mut pane, &packages(23), WARN);
    assert!(!pane.act(ReviewAction::Previous(ticket)));
    assert!(!pane.act(ReviewAction::Row(ticket, 20)));
    assert!(pane.act(ReviewAction::Row(ticket, 19)));
    assert_eq!(pane.projection().unwrap().detail.unwrap().index, 19);
    assert!(pane.act(ReviewAction::Next(ticket)));
    assert!(pane.projection().unwrap().detail.is_none());
    assert!(!pane.act(ReviewAction::Row(ticket, 19)));
    assert!(pane.act(ReviewAction::Row(ticket, 22)));
    assert!(!pane.act(ReviewAction::Row(ticket + 1, 22)));
    assert!(!pane.act(ReviewAction::Next(ticket)));
    assert!(pane.act(ReviewAction::Previous(ticket)));
    assert!(pane.projection().unwrap().detail.is_none());
}

#[test]
fn exact_declared_unicode_values_and_evidence_not_implicit_install() {
    let mut pane = entered();
    let payload = export(&source(
        "Example.Source",
        r#"{"PackageIdentifier":"مثال.برنامج","Version":"إصدار ١","Channel":"قناة تجريبية","Scope":"user","InitialOverrideArguments":"PRIVATE_OVERRIDE_SENTINEL","InitialCustomSwitches":""}"#,
    ));
    let ticket = review(&mut pane, &payload, WARN);
    assert!(pane.act(ReviewAction::Row(ticket, 0)));
    let view = pane.projection().unwrap();
    let row = view.detail.unwrap();
    assert_eq!(row.identifier(), "مثال.برنامج");
    assert_eq!(row.version(), ("الإصدار المُعلن فقط", Some("إصدار ١")));
    assert_eq!(row.channel(), ("القناة المُعلنة فقط", Some("قناة تجريبية")));
    assert_eq!(row.scope(), "نطاق مُعلن: المستخدم");
    assert_eq!(
        row.declared_source(),
        (
            "مصدر مُعلن",
            "Example.Source",
            "Microsoft.PreIndexed.Package"
        )
    );
    assert_eq!(row.flags(), [false, true, true, true]);
    assert!(row.next_review().contains("هوية الاسم"));
    let evidence = row.evidence();
    assert_eq!(
        evidence.map(|(state, _)| state),
        [
            WinGetReviewEvidence::NotVerified,
            WinGetReviewEvidence::NotAssessed,
            WinGetReviewEvidence::NotAssessed,
            WinGetReviewEvidence::NotAssessed,
            WinGetReviewEvidence::NotVerified,
            WinGetReviewEvidence::NotVerified,
            WinGetReviewEvidence::NotPerformed,
            WinGetReviewEvidence::NotPerformed,
            WinGetReviewEvidence::NotPerformed,
            WinGetReviewEvidence::NotPerformed,
        ]
    );
    assert!(evidence
        .iter()
        .all(|(_, label)| label.contains("غير متحقق") || label.contains("لم ")));
    for marker in ["PRIVATE_OVERRIDE_SENTINEL", "PRIVATE_SOURCE_SENTINEL"] {
        assert!(!format!("{pane:?}").contains(marker));
    }
}

#[test]
fn version_channel_scope_absence_and_unknown_are_not_inferred() {
    let mut pane = entered();
    let rows = r#"{"PackageIdentifier":"Example.Missing"},{"PackageIdentifier":"Example.Empty","Version":"","Channel":"","Scope":"machine"},{"PackageIdentifier":"Example.Unpinned","Version":"latest"},{"PackageIdentifier":"Example.Exact","Version":"alpha 1","Channel":"preview"}"#;
    review(&mut pane, &export(&source("Example.Source", rows)), WARN);
    let view = pane.projection().unwrap();
    let rows = &view.rows;
    assert_eq!(rows[0].version(), ("الإصدار غير مُعلن", None));
    assert_eq!(rows[0].channel(), ("القناة غير مُعلنة", None));
    assert_eq!(rows[0].scope(), "نطاق التثبيت غير مُعلن");
    assert_eq!(rows[1].version().1, Some(""));
    assert_eq!(rows[1].channel().1, Some(""));
    assert_eq!(rows[1].scope(), "نطاق مُعلن: الجهاز");
    assert_eq!(
        rows[2].version(),
        ("إصدار غير مُثبّت أو غير معروف", Some("latest"))
    );
    assert_eq!(rows[3].version(), ("الإصدار المُعلن فقط", Some("alpha 1")));
    assert_eq!(rows[3].channel(), ("القناة المُعلنة فقط", Some("preview")));
    assert!(rows[0].next_review().contains("حدّد الإصدار"));
    assert!(rows[3].next_review().contains("حزمة محلية"));
}

#[test]
fn ambiguity_and_redacted_flags_remain_distinct() {
    let mut pane = entered();
    let shared = r#"{"PackageIdentifier":"Example.App","Version":"1","InitialCustomSwitches":""}"#;
    let payload = export(&format!(
        "{},{}",
        source("One", shared),
        source("Two", shared)
    ));
    review(&mut pane, &payload, WARN);
    let view = pane.projection().unwrap();
    assert_eq!(view.count, Some(2));
    for row in &view.rows {
        assert_eq!(row.flags(), [true, false, false, true]);
        assert!(row.next_review().contains("المتكرر"));
    }
    assert_ne!(
        view.rows[0].declared_source().1,
        view.rows[1].declared_source().1
    );
}

#[test]
fn serial_exhaustion_fails_closed_no_reuse() {
    let mut pane = entered();
    pane.serial = u64::MAX - 1;
    let ticket = pane.begin_selection().unwrap();
    assert_eq!(ticket, u64::MAX);
    pane.cancel_selection(ticket);
    assert!(pane.begin_selection().is_none());
    assert!(matches!(pane.phase, Phase::Exhausted));
    assert!(pane.act(ReviewAction::Clear(ticket)));
    assert!(pane.begin_selection().is_none());
    pane.navigate(Location::Elsewhere);
    pane.navigate(Location::WinGetReview);
    assert!(pane.begin_selection().is_none());
}
