//! Entirely test-only review admission model for a future fixed direct-leaf
//! native selector. No OS/volume/path access, Shell, provider, worker, picker,
//! actual root capability, IO or production activation. Synthetic identities
//! and boolean observations are not real authority.
use fadda_core::crypto::sha256_hex;
use fadda_mover::{
    review_winget_export_bytes, WinGetReviewEvidence, WinGetReviewPlan, WinGetWarningDeclaration,
    MAX_WINGET_EXPORT_REVIEW_BYTES,
};
use std::sync::Arc;

const LEAF: &str = "Fadda-WinGet-Manifest.json";
const INSTRUCTION: &str = "احفظ ملف WinGet بالاسم المحدد في جذر القرص المحلي المُعتمد.";
const REFUSAL: &str = "اختيار الملف مش متاح من غير قرص محلي مُعتمد.";
const SCOPE: &str = "مراجعة فقط؛ مش هننقل أو نثبّت أي برنامج.";
const FORBIDDEN: u32 = 0x10 | 0x40 | 0x400 | 0x1000 | 0x4000 | 0x10000 | 0x40000 | 0x400000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RootIdentity {
    drive: u8,
    guid: [u8; 16],
    serial: u64,
    directory: [u8; 16],
}

#[derive(Clone, Copy)]
struct RootEvidence {
    identity: RootIdentity,
    system_guid: [u8; 16],
    explicitly_chosen: bool,
    standard_local_fixed: bool,
    retained_ordinary_root: bool,
    direct_volume_root: bool,
    no_provider_contract_reviewed: bool,
    fixture_only: bool,
}
struct RootCapability {
    identity: RootIdentity,
}

fn root_capability(chosen: RootIdentity, evidence: RootEvidence) -> Option<RootCapability> {
    // Model only. A future real issuer must obtain and retain native root
    // authority independently. Caller-supplied booleans cannot issue it.
    (chosen == evidence.identity
        && chosen.drive.is_ascii_uppercase()
        && chosen.drive != b'C'
        && chosen.guid != [0; 16]
        && chosen.directory != [0; 16]
        && chosen.serial != 0
        && evidence.system_guid != [0; 16]
        && chosen.guid != evidence.system_guid
        && evidence.explicitly_chosen
        && evidence.standard_local_fixed
        && evidence.retained_ordinary_root
        && evidence.direct_volume_root
        && evidence.no_provider_contract_reviewed
        && evidence.fixture_only)
        .then_some(RootCapability { identity: chosen })
}

#[derive(Clone, Copy)]
struct LeafEvidence<'a> {
    name: &'a str,
    root: RootIdentity,
    length: usize,
    attrs: u32,
    metadata_current: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BoundLeaf {
    root: RootIdentity,
    id: [u8; 16],
    token: u64,
    length: usize,
}

#[derive(Clone, Copy)]
struct HandleEvidence<'a> {
    name: &'a str,
    root: RootIdentity,
    id: [u8; 16],
    token: u64,
    length: usize,
    attrs: u32,
    disk: bool,
    share_exclusive: bool,
    no_follow: bool,
    links: u32,
    delete_pending: bool,
}

fn admit_leaf(
    root: RootIdentity,
    hint: LeafEvidence<'_>,
    handle: HandleEvidence<'_>,
) -> Option<BoundLeaf> {
    // Both a pre-open bounded metadata observation and the admitted
    // already-open read-only synthetic handle evidence are required.
    (hint.name == LEAF
        && hint.root == root
        && hint.metadata_current
        && hint.attrs & FORBIDDEN == 0
        && hint.length <= MAX_WINGET_EXPORT_REVIEW_BYTES
        && handle.name == LEAF
        && handle.root == root
        && handle.length == hint.length
        && handle.attrs == hint.attrs
        && handle.id != [0; 16]
        && handle.token != 0
        && handle.attrs & FORBIDDEN == 0
        && handle.disk
        && handle.share_exclusive
        && handle.no_follow
        && handle.links == 1
        && !handle.delete_pending)
        .then_some(BoundLeaf {
            root,
            id: handle.id,
            token: handle.token,
            length: handle.length,
        })
}

#[derive(Clone)]
struct Ready {
    ticket: u64,
    plan: Arc<WinGetReviewPlan>,
    page: usize,
    detail: Option<usize>,
    scroll: u32,
}
#[derive(Clone)]
struct Selection {
    ticket: u64,
    root: RootIdentity,
    prior: Option<Ready>,
    keyboard_origin: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Admission,
    RootChanged,
    Cancelled,
    Capture,
    Parse,
}

enum Phase {
    Empty,
    Choosing(Selection),
    Candidate {
        selecting: Selection,
        leaf: BoundLeaf,
    },
    Reading {
        ticket: u64,
        leaf: BoundLeaf,
    },
    Ready(Ready),
    Refused {
        ticket: u64,
        reason: Failure,
    },
    Exhausted,
}

// Synthetic evidence produced only in tests below, not a production reply.
// A future read adapter must construct a private consuming result from its
// exact owned bound handle and bytes; never accept externally supplied plan.
struct CaptureEvidence {
    ticket: u64,
    leaf: BoundLeaf,
    bytes: Vec<u8>,
    sha256: String,
    same_handle: bool,
    stable_metadata: bool,
    exact_eof: bool,
    cancelled: bool,
}

#[derive(Default)]
struct ModelCounts {
    admitted_reads: usize,
    attempted_parses: usize,
    retired_handles: usize,
    // These remain zero in the model by construction; not observed OS events.
    shell_or_provider_requests: usize,
    legacy_worker_requests: usize,
}

struct Model {
    active: bool,
    cap: Option<RootCapability>,
    serial: u64,
    phase: Phase,
    counts: ModelCounts,
    // 0 means no focus; another value is a newer focus owner. A real UI
    // restores the current visible enabled target, not an old pointer.
    focus: u64,
}

impl Model {
    fn new() -> Self {
        Self {
            active: false,
            cap: None,
            serial: 0,
            phase: Phase::Empty,
            counts: ModelCounts::default(),
            focus: 0,
        }
    }

    fn available(&self) -> bool {
        self.active && self.cap.is_some()
    }

    fn instruction(&self) -> &'static str {
        if self.available() {
            INSTRUCTION
        } else {
            REFUSAL
        }
    }

    fn scope_copy(&self) -> &'static str {
        SCOPE
    }

    fn leaf_name(&self) -> Option<&'static str> {
        self.available().then_some(LEAF)
    }

    fn retire_phase(&mut self) {
        if matches!(self.phase, Phase::Candidate { .. } | Phase::Reading { .. }) {
            self.counts.retired_handles += 1;
        }
        self.phase = Phase::Empty;
    }

    fn select_root(&mut self, chosen: RootIdentity, evidence: RootEvidence) {
        if !self.active {
            return;
        }
        self.retire_phase();
        self.cap = root_capability(chosen, evidence);
        self.focus = 0;
    }

    fn set_active(&mut self, active: bool) {
        if self.active && !active {
            self.retire_phase();
            self.cap = None;
            self.focus = 0;
        }
        self.active = active;
    }

    fn revoke_root(&mut self) {
        self.retire_phase();
        self.cap = None;
        self.focus = 0;
    }

    fn begin(
        &mut self,
        current_enabled_target: bool,
        explicit: bool,
        keyboard_origin: bool,
    ) -> Option<u64> {
        if !self.available()
            || !current_enabled_target
            || !explicit
            || matches!(
                self.phase,
                Phase::Choosing(_)
                    | Phase::Candidate { .. }
                    | Phase::Reading { .. }
                    | Phase::Exhausted
            )
        {
            return None;
        }
        let Some(ticket) = self.serial.checked_add(1) else {
            self.phase = Phase::Exhausted;
            return None;
        };
        let root = self.cap.as_ref()?.identity;
        self.serial = ticket;
        let prior = match &self.phase {
            Phase::Ready(ready) => Some(ready.clone()),
            _ => None,
        };
        self.phase = Phase::Choosing(Selection {
            ticket,
            root,
            prior,
            keyboard_origin,
        });
        self.focus = 0;
        Some(ticket)
    }

    fn selected(
        &mut self,
        ticket: u64,
        hint: LeafEvidence<'_>,
        handle: HandleEvidence<'_>,
    ) -> bool {
        if !self.available() {
            return false;
        }
        let Phase::Choosing(selecting) = &self.phase else {
            return false;
        };
        if selecting.ticket != ticket
            || self.cap.as_ref().map(|c| c.identity) != Some(selecting.root)
        {
            return false;
        }
        let Some(leaf) = admit_leaf(selecting.root, hint, handle) else {
            self.phase = Phase::Refused {
                ticket,
                reason: Failure::Admission,
            };
            return false;
        };
        self.phase = Phase::Candidate {
            selecting: selecting.clone(),
            leaf,
        };
        true
    }

    fn cancel(&mut self, ticket: u64) -> bool {
        if !self.available() {
            return false;
        }
        let selection = match &self.phase {
            Phase::Choosing(selecting) | Phase::Candidate { selecting, .. }
                if selecting.ticket == ticket =>
            {
                selecting.clone()
            }
            Phase::Reading {
                ticket: expected, ..
            } if *expected == ticket => {
                self.retire_phase();
                self.phase = Phase::Refused {
                    ticket,
                    reason: Failure::Cancelled,
                };
                return true;
            }
            _ => return false,
        };
        self.retire_phase();
        if let Some(prior) = selection.prior {
            self.phase = Phase::Ready(Ready { ticket, ..prior });
        }
        if selection.keyboard_origin && self.focus == 0 {
            self.focus = ticket;
        }
        true
    }

    fn confirm(
        &mut self,
        ticket: u64,
        explicit: bool,
        observed_root: Option<RootIdentity>,
    ) -> bool {
        if !self.available() || !explicit {
            return false;
        }
        let Phase::Candidate { selecting, leaf } = &self.phase else {
            return false;
        };
        if selecting.ticket != ticket {
            return false;
        }
        if observed_root != Some(selecting.root)
            || self.cap.as_ref().map(|c| c.identity) != observed_root
        {
            self.retire_phase();
            self.phase = Phase::Refused {
                ticket,
                reason: Failure::RootChanged,
            };
            return false;
        }
        self.phase = Phase::Reading {
            ticket,
            leaf: *leaf,
        };
        self.counts.admitted_reads += 1;
        self.focus = 0;
        true
    }

    fn complete(&mut self, capture: CaptureEvidence) -> bool {
        if !self.available() {
            return false;
        }
        let Phase::Reading { ticket, leaf } = &self.phase else {
            return false;
        };
        if *ticket != capture.ticket {
            return false;
        }
        let ticket = *ticket;
        let expected = *leaf;
        self.retire_phase();
        if capture.leaf != expected
            || self.cap.as_ref().map(|c| c.identity) != Some(expected.root)
            || capture.bytes.len() != expected.length
            || capture.bytes.len() > MAX_WINGET_EXPORT_REVIEW_BYTES
            || !capture.same_handle
            || !capture.stable_metadata
            || !capture.exact_eof
            || capture.cancelled
            || sha256_hex(&capture.bytes) != capture.sha256
        {
            self.phase = Phase::Refused {
                ticket,
                reason: Failure::Capture,
            };
            return false;
        }
        // Only exact owned synthetic bytes from the modeled current capture
        // reach the real pure parser. No arbitrary preconstructed plan.
        self.counts.attempted_parses += 1;
        match review_winget_export_bytes(&capture.bytes, WinGetWarningDeclaration::NotProvided) {
            Ok(plan)
                if plan.export_coverage() == WinGetReviewEvidence::ExportOnlyNotComplete
                    && plan.manifest_authentication() == WinGetReviewEvidence::NotVerified =>
            {
                self.phase = Phase::Ready(Ready {
                    ticket,
                    plan: Arc::new(plan),
                    page: 0,
                    detail: None,
                    scroll: 0,
                });
                true
            }
            _ => {
                self.phase = Phase::Refused {
                    ticket,
                    reason: Failure::Parse,
                };
                false
            }
        }
    }

    fn clear(&mut self, ticket: u64) -> bool {
        let current = match &self.phase {
            Phase::Choosing(s) | Phase::Candidate { selecting: s, .. } => Some(s.ticket),
            Phase::Reading { ticket, .. } | Phase::Refused { ticket, .. } => Some(*ticket),
            Phase::Ready(ready) => Some(ready.ticket),
            _ => None,
        };
        if !self.available() || current != Some(ticket) {
            return false;
        }
        self.retire_phase();
        self.focus = 0;
        true
    }

    fn ready(&self) -> Option<&Ready> {
        if !self.available() {
            return None;
        }
        match &self.phase {
            Phase::Ready(ready) => Some(ready),
            _ => None,
        }
    }

    fn refused(&self) -> Option<Failure> {
        match &self.phase {
            Phase::Refused { reason, .. } => Some(*reason),
            _ => None,
        }
    }
}

fn root() -> RootIdentity {
    RootIdentity {
        drive: b'G',
        guid: [1; 16],
        serial: 7,
        directory: [2; 16],
    }
}
fn proof() -> RootEvidence {
    RootEvidence {
        identity: root(),
        system_guid: [3; 16],
        explicitly_chosen: true,
        standard_local_fixed: true,
        retained_ordinary_root: true,
        direct_volume_root: true,
        no_provider_contract_reviewed: true,
        fixture_only: true,
    }
}
fn model() -> Model {
    let mut m = Model::new();
    m.set_active(true);
    m.select_root(root(), proof());
    m
}
fn hint(length: usize) -> LeafEvidence<'static> {
    LeafEvidence {
        name: LEAF,
        root: root(),
        length,
        attrs: 0x20,
        metadata_current: true,
    }
}
fn handle(length: usize) -> HandleEvidence<'static> {
    HandleEvidence {
        name: LEAF,
        root: root(),
        id: [4; 16],
        token: 5,
        length,
        attrs: 0x20,
        disk: true,
        share_exclusive: true,
        no_follow: true,
        links: 1,
        delete_pending: false,
    }
}
fn bound(length: usize) -> BoundLeaf {
    admit_leaf(root(), hint(length), handle(length)).unwrap()
}
fn reading(m: &mut Model, bytes: &[u8]) -> u64 {
    let ticket = m.begin(true, true, true).unwrap();
    assert!(m.selected(ticket, hint(bytes.len()), handle(bytes.len())));
    assert!(m.confirm(ticket, true, Some(root())));
    ticket
}
fn capture(ticket: u64, bytes: Vec<u8>) -> CaptureEvidence {
    CaptureEvidence {
        ticket,
        leaf: bound(bytes.len()),
        sha256: sha256_hex(&bytes),
        bytes,
        same_handle: true,
        stable_metadata: true,
        exact_eof: true,
        cancelled: false,
    }
}
fn synthetic() -> Vec<u8> {
    crate::winget_review_pane::fixture_bytes(1)
}

#[test]
fn root_capability_refuses_unissued_system_remote_alias_or_unreviewed() {
    let base = proof();
    assert!(root_capability(root(), base).is_some());
    for bad in [
        RootEvidence {
            explicitly_chosen: false,
            ..base
        },
        RootEvidence {
            standard_local_fixed: false,
            ..base
        },
        RootEvidence {
            retained_ordinary_root: false,
            ..base
        },
        RootEvidence {
            direct_volume_root: false,
            ..base
        },
        RootEvidence {
            no_provider_contract_reviewed: false,
            ..base
        },
        RootEvidence {
            fixture_only: false,
            ..base
        },
        RootEvidence {
            system_guid: root().guid,
            ..base
        },
        RootEvidence {
            system_guid: [0; 16],
            ..base
        },
        RootEvidence {
            identity: RootIdentity {
                guid: [8; 16],
                ..root()
            },
            ..base
        },
        RootEvidence {
            identity: RootIdentity {
                directory: [8; 16],
                ..root()
            },
            ..base
        },
        RootEvidence {
            identity: RootIdentity {
                drive: b'H',
                ..root()
            },
            ..base
        },
    ] {
        assert!(root_capability(root(), bad).is_none());
    }
    let c = RootIdentity {
        drive: b'C',
        ..root()
    };
    assert!(root_capability(
        c,
        RootEvidence {
            identity: c,
            ..base
        }
    )
    .is_none());
    let m = Model::new();
    assert_eq!(m.instruction(), REFUSAL);
    assert_eq!(m.scope_copy(), SCOPE);
    assert!(m.leaf_name().is_none());
    assert_eq!(model().instruction(), INSTRUCTION);
    assert_eq!(model().leaf_name(), Some(LEAF));
}

#[test]
fn current_explicit_enabled_control_and_serial_are_required() {
    let mut m = Model::new();
    m.select_root(root(), proof());
    assert!(!m.available());
    assert!(m.begin(true, true, true).is_none());
    m.set_active(true);
    assert!(m.begin(true, true, true).is_none());
    m.select_root(root(), proof());
    assert!(m.begin(false, true, true).is_none());
    assert!(m.begin(true, false, true).is_none());
    let ticket = m.begin(true, true, true).unwrap();
    assert_eq!(ticket, 1);
    assert!(m.begin(true, true, true).is_none());
    assert_eq!(m.counts.admitted_reads, 0);
    assert_eq!(m.counts.attempted_parses, 0);
}

#[test]
fn fixed_direct_leaf_and_current_metadata_before_handle_acceptance() {
    let good = hint(12);
    for bad in [
        LeafEvidence {
            name: "Other.json",
            ..good
        },
        LeafEvidence {
            name: "folder/Fadda-WinGet-Manifest.json",
            ..good
        },
        LeafEvidence {
            name: r"\\server\share\manifest.json",
            ..good
        },
        LeafEvidence {
            root: RootIdentity {
                guid: [8; 16],
                ..root()
            },
            ..good
        },
        LeafEvidence {
            metadata_current: false,
            ..good
        },
        LeafEvidence {
            length: MAX_WINGET_EXPORT_REVIEW_BYTES + 1,
            ..good
        },
        LeafEvidence {
            attrs: 0x400,
            ..good
        },
        LeafEvidence {
            attrs: 0x1000,
            ..good
        },
        LeafEvidence {
            attrs: 0x40000,
            ..good
        },
        LeafEvidence {
            attrs: 0x400000,
            ..good
        },
        LeafEvidence {
            attrs: 0x10000,
            ..good
        },
    ] {
        let mut m = model();
        let ticket = m.begin(true, true, false).unwrap();
        assert!(!m.selected(ticket, bad, handle(12)));
        assert_eq!(m.refused(), Some(Failure::Admission));
        assert_eq!(m.counts.admitted_reads, 0);
        assert_eq!(m.counts.attempted_parses, 0);
    }
}

#[test]
fn bound_leaf_and_explicit_review_confirmation_required() {
    let good = handle(12);
    for bad in [
        HandleEvidence {
            name: "Other.json",
            ..good
        },
        HandleEvidence {
            root: RootIdentity {
                directory: [8; 16],
                ..root()
            },
            ..good
        },
        HandleEvidence {
            id: [0; 16],
            ..good
        },
        HandleEvidence { token: 0, ..good },
        HandleEvidence { length: 13, ..good },
        HandleEvidence {
            disk: false,
            ..good
        },
        HandleEvidence {
            share_exclusive: false,
            ..good
        },
        HandleEvidence {
            no_follow: false,
            ..good
        },
        HandleEvidence { links: 2, ..good },
        HandleEvidence {
            delete_pending: true,
            ..good
        },
        HandleEvidence {
            attrs: 0x400000,
            ..good
        },
        HandleEvidence {
            attrs: 0x80,
            ..good
        },
    ] {
        assert!(admit_leaf(root(), hint(12), bad).is_none());
    }
    let mut m = model();
    let ticket = m.begin(true, true, false).unwrap();
    assert!(m.selected(ticket, hint(12), good));
    assert!(m.ready().is_none());
    assert!(!m.confirm(ticket, false, Some(root())));
    assert_eq!(m.counts.admitted_reads, 0);
    assert!(!m.confirm(
        ticket,
        true,
        Some(RootIdentity {
            directory: [8; 16],
            ..root()
        })
    ));
    assert_eq!(m.refused(), Some(Failure::RootChanged));
    assert_eq!(m.counts.retired_handles, 1);
    assert_eq!(m.counts.admitted_reads, 0);
}

#[test]
fn candidate_cancel_rebinds_prior_plan_and_preserves_newer_focus() {
    let mut m = model();
    let bytes = crate::winget_review_pane::fixture_bytes(45);
    let old = reading(&mut m, &bytes);
    assert!(m.complete(capture(old, bytes.clone())));
    if let Phase::Ready(ready) = &mut m.phase {
        ready.page = 2;
        ready.detail = Some(42);
        ready.scroll = 85;
    }
    let ticket = m.begin(true, true, true).unwrap();
    assert!(m.ready().is_none());
    assert!(m.selected(ticket, hint(bytes.len()), handle(bytes.len())));
    assert!(!m.cancel(old));
    m.focus = 999;
    assert!(m.cancel(ticket));
    let ready = m.ready().unwrap();
    assert_eq!(ready.ticket, ticket);
    assert_eq!((ready.page, ready.detail, ready.scroll), (2, Some(42), 85));
    assert_eq!(m.focus, 999);
    assert_eq!(m.counts.retired_handles, 2);
}

#[test]
fn clear_leave_revoke_and_read_cancel_refuse_late_capture() {
    let bytes = synthetic();
    for operation in 0..4 {
        let mut m = model();
        let ticket = reading(&mut m, &bytes);
        match operation {
            0 => {
                assert!(m.clear(ticket));
            }
            1 => {
                m.set_active(false);
                m.set_active(true);
                m.select_root(root(), proof());
            }
            2 => m.revoke_root(),
            _ => {
                assert!(m.cancel(ticket));
                assert_eq!(m.refused(), Some(Failure::Cancelled));
            }
        }
        assert!(!m.complete(capture(ticket, bytes.clone())));
        assert!(m.ready().is_none());
        assert_eq!(m.counts.attempted_parses, 0);
        assert_eq!(m.counts.retired_handles, 1);
    }
}

#[test]
fn capture_mismatch_retired_before_real_pure_parser() {
    let bytes = synthetic();
    for mutation in 0..9 {
        let mut m = model();
        let ticket = reading(&mut m, &bytes);
        let mut receipt = capture(ticket, bytes.clone());
        match mutation {
            0 => receipt.leaf.id = [8; 16],
            1 => receipt.leaf.token = 8,
            2 => receipt.leaf.root.directory = [8; 16],
            3 => receipt.bytes.push(0),
            4 => receipt.same_handle = false,
            5 => receipt.stable_metadata = false,
            6 => receipt.exact_eof = false,
            7 => receipt.cancelled = true,
            _ => receipt.bytes[0] = b'[',
        }
        assert!(!m.complete(receipt));
        assert_eq!(m.refused(), Some(Failure::Capture));
        assert_eq!(m.counts.attempted_parses, 0);
        assert!(m.ready().is_none());
    }
}

#[test]
fn exact_current_bound_bytes_only_yield_declarations() {
    let mut m = model();
    let bytes = synthetic();
    let ticket = reading(&mut m, &bytes);
    let old = capture(ticket + 1, bytes.clone());
    assert!(!m.complete(old));
    assert_eq!(m.counts.attempted_parses, 0);
    assert!(m.complete(capture(ticket, bytes.clone())));
    let p = &m.ready().unwrap().plan;
    assert_eq!(p.rows().len(), 1);
    assert_eq!(p.rows()[0].package_identifier(), "Example.App0000");
    assert_eq!(
        p.export_coverage(),
        WinGetReviewEvidence::ExportOnlyNotComplete
    );
    assert_eq!(
        p.rows()[0].actual_installation(),
        WinGetReviewEvidence::NotPerformed
    );
    assert_eq!(
        p.warning_declaration(),
        WinGetWarningDeclaration::NotProvided
    );
    assert_eq!(m.counts.admitted_reads, 1);
    assert_eq!(m.counts.attempted_parses, 1);
    assert!(!m.complete(capture(ticket, bytes)));
}

#[test]
fn malformed_capture_refused_by_real_pure_parser_no_prior_plan() {
    let mut m = model();
    let valid = synthetic();
    let ticket = reading(&mut m, &valid);
    assert!(m.complete(capture(ticket, valid)));
    let malformed = b"not a manifest".to_vec();
    let ticket = reading(&mut m, &malformed);
    assert!(m.ready().is_none());
    assert!(!m.complete(capture(ticket, malformed)));
    assert_eq!(m.refused(), Some(Failure::Parse));
    assert!(m.ready().is_none());
    assert_eq!(m.counts.attempted_parses, 2);
}

#[test]
fn exhaustion_and_no_modeled_provider_or_old_worker_authority() {
    let mut m = model();
    m.serial = u64::MAX;
    assert!(m.begin(true, true, true).is_none());
    assert!(matches!(m.phase, Phase::Exhausted));
    assert!(m.begin(true, true, true).is_none());
    assert_eq!(m.counts.shell_or_provider_requests, 0);
    assert_eq!(m.counts.legacy_worker_requests, 0);
    assert_eq!(m.counts.admitted_reads, 0);
    assert_eq!(m.counts.attempted_parses, 0);
}
