//! Private read-only WinGet review projection. The native route is admitted
//! only by an explicit cfg(test) fixture. There is no actual picker, IO,
//! worker, install, transfer, or source lookup.
#[cfg(test)]
use fadda_mover::{review_winget_export_bytes, WinGetReviewError, MAX_WINGET_EXPORT_REVIEW_BYTES};
use fadda_mover::{
    WinGetDeclaredChannel, WinGetDeclaredScope, WinGetDeclaredVersion, WinGetNextReview,
    WinGetPackageReview, WinGetReviewEvidence, WinGetReviewPlan, WinGetWarningDeclaration,
};
use std::sync::Arc;

const PAGE_SIZE: usize = 20;
#[cfg(test)]
const MAX_ROWS: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewControl {
    Clear(u64),
    Previous(u64, usize),
    Next(u64, usize),
    Row(u64, usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewEffect {
    ResetScroll,
    OpenDetail,
    CloseDetail,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
struct InputBinding {
    length: usize,
    sha256: String,
}

impl std::fmt::Debug for InputBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InputBinding")
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
impl InputBinding {
    fn of(bytes: &[u8]) -> Self {
        Self {
            length: bytes.len(),
            sha256: fadda_core::crypto::sha256_hex(bytes),
        }
    }
}

#[derive(Debug, Clone)]
struct Ready {
    ticket: u64,
    plan: Arc<WinGetReviewPlan>,
    page: usize,
    detail: Option<usize>,
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(test), allow(dead_code))]
enum Failure {
    TooLarge,
    InvalidOrUnsupported,
    Contract,
}

#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
enum Phase {
    Empty,
    Choosing {
        ticket: u64,
        prior: Option<Ready>,
    },
    Pending {
        ticket: u64,
        binding: InputBinding,
        warnings: WinGetWarningDeclaration,
    },
    Ready(Ready),
    Failed(Failure),
    Exhausted,
}

#[derive(Debug, Clone)]
pub(crate) struct WinGetReviewPane {
    serial: u64,
    phase: Phase,
}

impl Default for WinGetReviewPane {
    fn default() -> Self {
        Self {
            serial: 0,
            phase: Phase::Empty,
        }
    }
}

// Both values exist only in synthetic test builds. No Clone/Debug,
// public fields, arbitrary plan constructor, external command or path.
// The only reply constructor consumes the exact private byte buffer.
#[cfg(test)]
pub(crate) struct InjectedRequest {
    ticket: u64,
    warnings: WinGetWarningDeclaration,
    bytes: Vec<u8>,
}

#[cfg(test)]
pub(crate) struct InjectedReply {
    ticket: u64,
    warnings: WinGetWarningDeclaration,
    binding: InputBinding,
    result: Result<WinGetReviewPlan, WinGetReviewError>,
}

#[cfg(test)]
impl InjectedRequest {
    pub(crate) fn parse(self) -> InjectedReply {
        InjectedReply {
            ticket: self.ticket,
            warnings: self.warnings,
            binding: InputBinding::of(&self.bytes),
            result: review_winget_export_bytes(&self.bytes, self.warnings),
        }
    }
}

impl WinGetReviewPane {
    pub(crate) fn retire(&mut self) {
        self.phase = Phase::Empty;
    }

    #[cfg(test)]
    pub(crate) fn begin_injected_selection(&mut self) -> Option<u64> {
        if matches!(
            self.phase,
            Phase::Choosing { .. } | Phase::Pending { .. } | Phase::Exhausted
        ) {
            return None;
        }
        let Some(ticket) = self.serial.checked_add(1) else {
            self.phase = Phase::Exhausted;
            return None;
        };
        self.serial = ticket;
        let prior = match &self.phase {
            Phase::Ready(ready) => Some(ready.clone()),
            _ => None,
        };
        self.phase = Phase::Choosing { ticket, prior };
        Some(ticket)
    }

    #[cfg(test)]
    pub(crate) fn cancel_injected_selection(&mut self, ticket: u64) -> bool {
        let Phase::Choosing {
            ticket: expected,
            prior,
        } = &self.phase
        else {
            return false;
        };
        if *expected == ticket {
            self.phase = match prior {
                Some(ready) => Phase::Ready(Ready {
                    ticket,
                    ..ready.clone()
                }),
                None => Phase::Empty,
            };
            true
        } else {
            false
        }
    }

    #[cfg(test)]
    pub(crate) fn accept_injected_bytes(
        &mut self,
        ticket: u64,
        bytes: Vec<u8>,
        warnings: WinGetWarningDeclaration,
    ) -> Option<InjectedRequest> {
        if !matches!(self.phase, Phase::Choosing { ticket: expected, .. } if expected == ticket) {
            return None;
        }
        if bytes.len() > MAX_WINGET_EXPORT_REVIEW_BYTES {
            self.phase = Phase::Failed(Failure::TooLarge);
            return None;
        }
        self.phase = Phase::Pending {
            ticket,
            binding: InputBinding::of(&bytes),
            warnings,
        };
        Some(InjectedRequest {
            ticket,
            warnings,
            bytes,
        })
    }

    #[cfg(test)]
    pub(crate) fn complete_injected(&mut self, reply: InjectedReply) -> bool {
        let Phase::Pending {
            ticket,
            binding,
            warnings,
        } = &self.phase
        else {
            return false;
        };
        if *ticket != reply.ticket || *warnings != reply.warnings || *binding != reply.binding {
            return false;
        }
        self.phase = match reply.result {
            Ok(plan)
                if plan.rows().len() <= MAX_ROWS
                    && plan.warning_declaration() == reply.warnings
                    && plan.export_coverage() == WinGetReviewEvidence::ExportOnlyNotComplete
                    && plan.manifest_authentication() == WinGetReviewEvidence::NotVerified =>
            {
                Phase::Ready(Ready {
                    ticket: reply.ticket,
                    plan: Arc::new(plan),
                    page: 0,
                    detail: None,
                })
            }
            Ok(_) => Phase::Failed(Failure::Contract),
            Err(WinGetReviewError::InputTooLarge) => Phase::Failed(Failure::TooLarge),
            Err(_) => Phase::Failed(Failure::InvalidOrUnsupported),
        };
        true
    }

    fn ticket(&self) -> u64 {
        match &self.phase {
            Phase::Choosing { ticket, .. } | Phase::Pending { ticket, .. } => *ticket,
            Phase::Ready(ready) => ready.ticket,
            _ => self.serial,
        }
    }

    pub(crate) fn allowed(&self, control: ReviewControl) -> bool {
        match control {
            ReviewControl::Clear(ticket) => {
                ticket == self.ticket() && !matches!(self.phase, Phase::Empty)
            }
            ReviewControl::Previous(ticket, page) => matches!(&self.phase, Phase::Ready(ready)
                if ready.ticket == ticket && ready.page == page && ready.page > 0),
            ReviewControl::Next(ticket, page) => matches!(&self.phase, Phase::Ready(ready)
                if ready.ticket == ticket && ready.page == page
                && ready.page + 1 < ready.plan.rows().len().div_ceil(PAGE_SIZE)),
            ReviewControl::Row(ticket, index) => matches!(&self.phase, Phase::Ready(ready)
                if ready.ticket == ticket && index >= ready.page * PAGE_SIZE
                && index < ((ready.page + 1) * PAGE_SIZE).min(ready.plan.rows().len())),
        }
    }

    pub(crate) fn act(&mut self, control: ReviewControl) -> Option<ReviewEffect> {
        if !self.allowed(control) {
            return None;
        }
        if matches!(control, ReviewControl::Clear(_)) {
            self.retire();
            return Some(ReviewEffect::ResetScroll);
        }
        let Phase::Ready(ready) = &mut self.phase else {
            return None;
        };
        match control {
            ReviewControl::Previous(..) => {
                ready.page -= 1;
                ready.detail = None;
                Some(ReviewEffect::ResetScroll)
            }
            ReviewControl::Next(..) => {
                ready.page += 1;
                ready.detail = None;
                Some(ReviewEffect::ResetScroll)
            }
            ReviewControl::Row(_, index) if ready.detail == Some(index) => {
                ready.detail = None;
                Some(ReviewEffect::CloseDetail)
            }
            ReviewControl::Row(_, index) => {
                ready.detail = Some(index);
                Some(ReviewEffect::OpenDetail)
            }
            ReviewControl::Clear(_) => None,
        }
    }

    pub(crate) fn projection(&self) -> Projection<'_> {
        let ticket = self.ticket();
        let mut view = Projection {
            headline: "",
            count: None,
            warning: None,
            page: None,
            rows: Vec::new(),
            detail: None,
            clear: self
                .allowed(ReviewControl::Clear(ticket))
                .then_some(ReviewControl::Clear(ticket)),
            previous: None,
            next: None,
            ticket,
        };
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
                view.warning = Some(warning_copy(ready.plan.warning_declaration()));
                let start = ready.page * PAGE_SIZE;
                let end = (start + PAGE_SIZE).min(count);
                view.rows = ready.plan.rows()[start..end]
                    .iter()
                    .enumerate()
                    .map(|(offset, row)| RowProjection {
                        index: start + offset,
                        row,
                    })
                    .collect();
                view.detail = ready.detail.filter(|&i| (start..end).contains(&i));
                for control in [
                    ReviewControl::Previous(ticket, ready.page),
                    ReviewControl::Next(ticket, ready.page),
                ] {
                    if self.allowed(control) {
                        match control {
                            ReviewControl::Previous(..) => view.previous = Some(control),
                            ReviewControl::Next(..) => view.next = Some(control),
                            _ => {}
                        }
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
        view
    }
}

fn warning_copy(declaration: WinGetWarningDeclaration) -> String {
    let count =
        |value: Option<u64>| value.map_or_else(|| "غير معروف".to_owned(), |n| n.to_string());
    match declaration {
        WinGetWarningDeclaration::NotProvided => {
            "عدد التحذيرات والبرامج غير المطابقة: غير معروف.".into()
        }
        WinGetWarningDeclaration::CallerDeclared {
            warning_count,
            unmatched_application_count,
        } => format!(
            "حسب ما أدخلته: التحذيرات {}، البرامج غير المطابقة {}. القائمة مش حصر كامل.",
            count(warning_count),
            count(unmatched_application_count)
        ),
    }
}

pub(crate) struct Projection<'a> {
    pub(crate) headline: &'static str,
    pub(crate) count: Option<usize>,
    pub(crate) warning: Option<String>,
    pub(crate) page: Option<(usize, usize)>,
    pub(crate) rows: Vec<RowProjection<'a>>,
    pub(crate) detail: Option<usize>,
    pub(crate) clear: Option<ReviewControl>,
    pub(crate) previous: Option<ReviewControl>,
    pub(crate) next: Option<ReviewControl>,
    pub(crate) ticket: u64,
}

pub(crate) struct RowProjection<'a> {
    pub(crate) index: usize,
    row: &'a WinGetPackageReview,
}

impl<'a> RowProjection<'a> {
    pub(crate) fn identifier(&self) -> &'a str {
        self.row.package_identifier()
    }

    pub(crate) fn version(&self) -> (&'static str, Option<&'a str>) {
        match self.row.declared_version() {
            WinGetDeclaredVersion::Missing => ("الإصدار غير مُعلن", None),
            WinGetDeclaredVersion::EmptyDeclared => ("الإصدار مُعلن كقيمة فارغة", Some("")),
            WinGetDeclaredVersion::UnknownOrUnpinnedDeclared(value) => {
                ("إصدار غير محدّد بدقّة أو غير معروف", Some(value))
            }
            WinGetDeclaredVersion::ExactDeclaredString(value) => ("الإصدار المُعلن فقط", Some(value)),
        }
    }

    pub(crate) fn channel(&self) -> (&'static str, Option<&'a str>) {
        match self.row.declared_channel() {
            WinGetDeclaredChannel::Missing => ("القناة غير مُعلنة", None),
            WinGetDeclaredChannel::EmptyDeclared => ("القناة مُعلنة كقيمة فارغة", Some("")),
            WinGetDeclaredChannel::Named(value) => ("القناة المُعلنة فقط", Some(value)),
        }
    }

    pub(crate) fn scope(&self) -> &'static str {
        match self.row.declared_scope() {
            WinGetDeclaredScope::NotDeclared => "نطاق التثبيت غير مُعلن",
            WinGetDeclaredScope::User => "نطاق مُعلن: المستخدم",
            WinGetDeclaredScope::Machine => "نطاق مُعلن: الجهاز",
        }
    }

    pub(crate) fn declared_source(&self) -> (&'a str, &'a str, &'a str) {
        let source = self.row.source();
        (source.name(), source.identifier(), source.source_type())
    }

    pub(crate) fn flags(&self) -> [bool; 4] {
        [
            self.row.same_id_across_sources_ambiguous(),
            self.row.unicode_identity_review_required(),
            self.row.initial_override_arguments_present(),
            self.row.initial_custom_switches_present(),
        ]
    }

    pub(crate) fn next_review(&self) -> &'static str {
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

    pub(crate) fn evidence(&self) -> [(WinGetReviewEvidence, &'static str); 10] {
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

#[cfg(test)]
pub(crate) fn fixture_bytes(count: usize) -> Vec<u8> {
    let rows = (0..count)
        .map(|i| format!(r#"{{"PackageIdentifier":"Example.App{i:04}","Version":"1.0"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let group = if count == 0 {
        String::new()
    } else {
        format!(
            r#"{{"SourceDetails":{{"Name":"مصدر مُعلن","Identifier":"Example.Source","Argument":"PRIVATE_SYNTHETIC","Type":"Microsoft.PreIndexed.Package"}},"Packages":[{rows}]}}"#
        )
    };
    format!(r#"{{"$schema":"https://aka.ms/winget-packages.schema.2.0.json","Sources":[{group}]}}"#)
        .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    const WARN: WinGetWarningDeclaration = WinGetWarningDeclaration::NotProvided;

    fn begin(pane: &mut WinGetReviewPane, bytes: Vec<u8>) -> InjectedRequest {
        let ticket = pane.begin_injected_selection().unwrap();
        pane.accept_injected_bytes(ticket, bytes, WARN).unwrap()
    }

    #[test]
    fn same_ticket_same_length_different_bytes_reply_refused() {
        let mut first = WinGetReviewPane::default();
        let mut second = WinGetReviewPane::default();
        let bytes = fixture_bytes(1);
        let mut different = bytes.clone();
        let i = different.windows(4).position(|w| w == b"0000").unwrap();
        different[i] = b'9';
        assert_eq!(bytes.len(), different.len());
        let wanted = begin(&mut first, bytes);
        let stale = begin(&mut second, different);
        assert_eq!(wanted.ticket, stale.ticket);
        first.complete_injected(stale.parse());
        assert!(first.projection().count.is_none());
        first.complete_injected(wanted.parse());
        assert_eq!(first.projection().rows[0].identifier(), "Example.App0000");
    }

    #[test]
    fn cancellation_rebinds_prior_and_old_page_control_is_refused() {
        let mut pane = WinGetReviewPane::default();
        let request = begin(&mut pane, fixture_bytes(23));
        let ticket = request.ticket;
        pane.complete_injected(request.parse());
        assert!(pane.act(ReviewControl::Next(ticket, 0)).is_some());
        assert!(pane.act(ReviewControl::Row(ticket, 22)).is_some());
        assert!(pane.act(ReviewControl::Next(ticket, 0)).is_none());
        let fresh = pane.begin_injected_selection().unwrap();
        assert!(pane.projection().rows.is_empty());
        pane.cancel_injected_selection(ticket);
        assert!(pane.projection().rows.is_empty());
        pane.cancel_injected_selection(fresh);
        let view = pane.projection();
        assert_eq!(view.page, Some((2, 2)));
        assert_eq!(view.detail, Some(22));
        assert_eq!(view.ticket, fresh);
        assert!(pane.act(ReviewControl::Row(ticket, 22)).is_none());
        assert_eq!(
            pane.act(ReviewControl::Row(fresh, 22)),
            Some(ReviewEffect::CloseDetail)
        );
    }

    #[test]
    fn retirement_and_clear_drop_late_bound_reply() {
        let mut pane = WinGetReviewPane::default();
        let old = begin(&mut pane, fixture_bytes(1));
        pane.retire();
        let fresh = begin(&mut pane, fixture_bytes(2));
        pane.complete_injected(old.parse());
        assert!(pane.projection().count.is_none());
        let current = fresh.ticket;
        assert!(pane.act(ReviewControl::Clear(current)).is_some());
        pane.complete_injected(fresh.parse());
        assert!(pane.projection().count.is_none());
        assert!(pane.projection().clear.is_none());
    }

    #[test]
    fn oversized_or_invalid_replacement_retires_previous() {
        let mut pane = WinGetReviewPane::default();
        let request = begin(&mut pane, fixture_bytes(1));
        pane.complete_injected(request.parse());
        let ticket = pane.begin_injected_selection().unwrap();
        assert!(pane
            .accept_injected_bytes(ticket, vec![b' '; MAX_WINGET_EXPORT_REVIEW_BYTES + 1], WARN)
            .is_none());
        assert!(pane.projection().rows.is_empty());
        assert!(pane.projection().headline.contains("حد المراجعة"));
        let request = begin(&mut pane, b"INVALID_SYNTHETIC_MARKER".to_vec());
        pane.complete_injected(request.parse());
        assert!(pane.projection().headline.contains("غير صالح"));
        assert!(!pane
            .projection()
            .headline
            .contains("INVALID_SYNTHETIC_MARKER"));
        assert!(pane.projection().count.is_none());
    }

    #[test]
    fn maximum_rows_and_page_bound_controls() {
        let mut pane = WinGetReviewPane::default();
        let request = begin(&mut pane, fixture_bytes(MAX_ROWS));
        pane.complete_injected(request.parse());
        let mut seen = Vec::new();
        loop {
            let view = pane.projection();
            assert_eq!(view.count, Some(MAX_ROWS));
            assert!(view.rows.len() <= PAGE_SIZE);
            seen.extend(view.rows.iter().map(|row| row.index));
            let Some(next) = view.next else { break };
            assert!(pane.act(next).is_some());
            assert!(pane.act(next).is_none());
        }
        assert_eq!(seen, (0..MAX_ROWS).collect::<Vec<_>>());
    }

    #[test]
    fn zero_declared_rows_and_unknown_warning_not_complete() {
        let mut pane = WinGetReviewPane::default();
        let request = begin(&mut pane, fixture_bytes(0));
        pane.complete_injected(request.parse());
        let view = pane.projection();
        assert_eq!(view.count, Some(0));
        assert!(view.page.is_none() && view.rows.is_empty());
        assert!(view.headline.contains("مش دليل"));
        assert!(view.warning.unwrap().contains("غير معروف"));
        assert!(view.next.is_none() && view.previous.is_none());
    }

    #[test]
    fn ticket_exhaustion_never_reuses_generation() {
        let mut pane = WinGetReviewPane {
            serial: u64::MAX - 1,
            phase: Phase::Empty,
        };
        let ticket = pane.begin_injected_selection().unwrap();
        assert_eq!(ticket, u64::MAX);
        pane.cancel_injected_selection(ticket);
        assert!(pane.begin_injected_selection().is_none());
        pane.retire();
        assert!(pane.begin_injected_selection().is_none());
    }
}
