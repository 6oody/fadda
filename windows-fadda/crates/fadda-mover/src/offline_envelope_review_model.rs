//! Private synthetic review model for a future offline migration envelope.
//! Not a wire format, filesystem API, archive parser, device identity, transfer
//! capability, installer, credential reader, or production route.
use crate::profile_handoff::{
    decode_portable_profile_sidecar, encode_portable_profile_sidecar,
    PortableProfileManualReinstall, PortableProfilePackage, PortableProfileSidecarScope,
    ProfileContentEvidence, ProfileImportDisposition, ProfileProvenance, ProgramActivationEvidence,
    ProgramInstallationEvidence, MAX_PORTABLE_PROFILE_BYTES, MAX_PORTABLE_PROFILE_SIDECAR_BYTES,
};
use crate::{
    review_winget_export_bytes, review_winget_offline_availability, WinGetDeclaredChannel,
    WinGetDeclaredScope, WinGetDeclaredVersion, WinGetExportSchema,
    WinGetLocalAvailabilityDeclaration, WinGetOfflineNextReview, WinGetOfflineObservation,
    WinGetReviewEvidence, WinGetReviewPlan, WinGetTargetReviewContext, WinGetWarningDeclaration,
    MAX_WINGET_EXPORT_REVIEW_BYTES,
};
use fadda_core::crypto::sha256_hex;
use std::collections::{BTreeMap, BTreeSet};

const MAX_SELECTIONS: usize = 66;
const MAX_TRANSCRIPT: usize = 1024 * 1024;
type Session = [u8; 16];
const SOURCE: Session = [1; 16];
const TARGET: Session = [2; 16];
const OTHER_TARGET: Session = [3; 16];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    ArchiveFiles,
    PortableProfile(u8),
    WinGetDeclarations,
}
impl Key {
    fn valid(self) -> bool {
        !matches!(self, Self::PortableProfile(slot) if !(1..=64).contains(&slot))
    }
    fn tag(self) -> [u8; 2] {
        match self {
            Self::ArchiveFiles => [1, 0],
            Self::PortableProfile(slot) => [2, slot],
            Self::WinGetDeclarations => [3, 0],
        }
    }
}
const A: Key = Key::ArchiveFiles;
const P: Key = Key::PortableProfile(1);
const W: Key = Key::WinGetDeclarations;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    len: u64,
    sha: String,
}
impl Stamp {
    fn from_bytes(bytes: &[u8]) -> Self {
        Self {
            len: bytes.len() as u64,
            sha: sha256_hex(bytes),
        }
    }
    fn valid(&self, limit: u64) -> bool {
        self.len > 0
            && self.len <= limit
            && self.sha.len() == 64
            && self
                .sha
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    }
    fn matches(&self, bytes: &[u8]) -> bool {
        self.len == bytes.len() as u64 && self.sha == sha256_hex(bytes)
    }
}

// Caller declarations, NOT provenance, member verification, complete capture,
// source snapshot, whole-folder fidelity, target evidence or authentication.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ArchiveDeclaration {
    container: Option<Stamp>,
    header_count: Option<u64>,
    separately_declared_logical: Option<u64>,
}
impl ArchiveDeclaration {
    fn valid(&self) -> bool {
        self.container.as_ref().is_none_or(|s| s.valid(u64::MAX))
            && !(self.header_count == Some(0)
                && self.separately_declared_logical.is_some_and(|v| v != 0))
    }
}

#[derive(Clone)]
struct ProfileReview {
    payload: Stamp,
    sidecar: Stamp,
    provenance: ProfileProvenance,
    import: ProfileImportDisposition,
    reinstall: PortableProfileManualReinstall,
}
impl ProfileReview {
    fn from_pair(payload: &[u8], sidecar: &[u8]) -> Option<Self> {
        let d = decode_portable_profile_sidecar(sidecar, payload).ok()?;
        let m = d.manifest();
        if d.scope() != PortableProfileSidecarScope::OpaqueByteConsistencyOnlyNoOperations
            || m.content_evidence() != ProfileContentEvidence::OpaqueNotInspected
            || !m.requires_content_review()
            || m.program_installation_evidence() != ProgramInstallationEvidence::NotPerformed
            || m.program_activation_evidence() != ProgramActivationEvidence::NotVerified
        {
            return None;
        }
        let p = Self {
            payload: Stamp::from_bytes(payload),
            sidecar: Stamp::from_bytes(sidecar),
            provenance: m.provenance(),
            import: d.manual_import_disposition(),
            reinstall: d.manual_reinstall_disposition(),
        };
        p.valid().then_some(p)
    }
    fn valid(&self) -> bool {
        self.payload.valid(MAX_PORTABLE_PROFILE_BYTES as u64)
            && self.sidecar.valid(MAX_PORTABLE_PROFILE_SIDECAR_BYTES as u64)
            && matches!((self.provenance,self.import,self.reinstall),
                (ProfileProvenance::SyntheticFixture,ProfileImportDisposition::SyntheticOnlyNoImport,PortableProfileManualReinstall::SyntheticNotApplicable)
                | (ProfileProvenance::CallerDeclaredVsCodeLocalExport,ProfileImportDisposition::RequiresUserImportAfterReview,PortableProfileManualReinstall::IfAppAbsentReviewOfflinePackageThenUserReinstallAndRecheck))
    }
    fn matches_pair(&self, payload: &[u8], sidecar: &[u8]) -> bool {
        self.payload.matches(payload)
            && self.sidecar.matches(sidecar)
            && Self::from_pair(payload, sidecar).is_some_and(|p| {
                p.provenance == self.provenance
                    && p.import == self.import
                    && p.reinstall == self.reinstall
            })
    }
}
struct WinGetReview {
    input_fingerprint: Stamp,
    plan: WinGetReviewPlan,
}
impl WinGetReview {
    fn from_bytes(input: &[u8], warnings: WinGetWarningDeclaration) -> Option<Self> {
        let plan = review_winget_export_bytes(input, warnings).ok()?;
        let result = Self {
            input_fingerprint: Stamp::from_bytes(input),
            plan,
        };
        result.valid().then_some(result)
    }
    fn valid(&self) -> bool {
        self.input_fingerprint
            .valid(MAX_WINGET_EXPORT_REVIEW_BYTES as u64)
            && self.plan.rows().len() <= 1024
            && self.plan.export_coverage() == WinGetReviewEvidence::ExportOnlyNotComplete
            && self.plan.manifest_authentication() == WinGetReviewEvidence::NotVerified
            && self.plan.rows().iter().all(|r| {
                r.actual_installation() == WinGetReviewEvidence::NotPerformed
                    && r.binary_transfer() == WinGetReviewEvidence::NotPerformed
                    && r.settings_transfer() == WinGetReviewEvidence::NotPerformed
                    && r.credential_store_access() == WinGetReviewEvidence::NotPerformed
                    && r.command_generated() == WinGetReviewEvidence::NotPerformed
                    && r.license_or_activation() == WinGetReviewEvidence::NotVerified
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Missing {
    NotPrepared,
    CaptureUnknown,
    DeclinedReview,
}
enum Record {
    Missing(Missing),
    Archive(ArchiveDeclaration),
    Profile(ProfileReview),
    WinGet(WinGetReview),
}
impl Record {
    fn valid(&self, key: Key) -> bool {
        key.valid()
            && match (key, self) {
                (_, Self::Missing(_)) => true,
                (Key::ArchiveFiles, Self::Archive(a)) => a.valid(),
                (Key::PortableProfile(_), Self::Profile(p)) => p.valid(),
                (Key::WinGetDeclarations, Self::WinGet(w)) => w.valid(),
                _ => false,
            }
    }
    fn permits(&self, phase: Phase) -> bool {
        match (self, phase) {
            (
                Self::Archive(a),
                Phase::ArtifactReview | Phase::SyntheticArchiveReceiptProjection,
            ) => a.container.is_some(),
            (Self::Profile(_), Phase::ArtifactReview)
            | (Self::WinGet(_), Phase::DeclarationReview | Phase::OfflineDependencyReview) => true,
            _ => false,
        }
    }
}

// A bounded, length-framed MODEL transcript, never external serialized data.
// Raw WinGet source arguments/override switches or profile contents/names are
// not appended. Its hash establishes consistency, not authenticity.
struct Transcript {
    bytes: Vec<u8>,
}
impl Transcript {
    fn new(domain: &[u8]) -> Option<Self> {
        let mut t = Self { bytes: Vec::new() };
        t.field(domain)?;
        Some(t)
    }
    fn raw(&mut self, b: &[u8]) -> Option<()> {
        if self.bytes.len().checked_add(b.len())? > MAX_TRANSCRIPT {
            return None;
        }
        self.bytes.extend_from_slice(b);
        Some(())
    }
    fn u8(&mut self, v: u8) -> Option<()> {
        self.raw(&[v])
    }
    fn u64(&mut self, v: u64) -> Option<()> {
        self.raw(&v.to_le_bytes())
    }
    fn option_number(&mut self, v: Option<u64>) -> Option<()> {
        match v {
            None => self.u8(0),
            Some(n) => {
                self.u8(1)?;
                self.u64(n)
            }
        }
    }
    fn field(&mut self, b: &[u8]) -> Option<()> {
        let n = u32::try_from(b.len()).ok()?;
        self.raw(&n.to_le_bytes())?;
        self.raw(b)
    }
    fn text(&mut self, s: &str) -> Option<()> {
        self.field(s.as_bytes())
    }
    fn flag(&mut self, b: bool) -> Option<()> {
        self.u8(u8::from(b))
    }
    fn stamp(&mut self, s: &Stamp) -> Option<()> {
        self.u64(s.len)?;
        self.text(&s.sha)
    }
    fn opt_stamp(&mut self, s: Option<&Stamp>) -> Option<()> {
        match s {
            None => self.u8(0),
            Some(s) => {
                self.u8(1)?;
                self.stamp(s)
            }
        }
    }
    fn warnings(&mut self, w: WinGetWarningDeclaration) -> Option<()> {
        match w {
            WinGetWarningDeclaration::NotProvided => self.u8(0),
            WinGetWarningDeclaration::CallerDeclared {
                warning_count,
                unmatched_application_count,
            } => {
                self.u8(1)?;
                self.option_number(warning_count)?;
                self.option_number(unmatched_application_count)
            }
        }
    }
    fn version(&mut self, v: &WinGetDeclaredVersion) -> Option<()> {
        match v {
            WinGetDeclaredVersion::Missing => self.u8(0),
            WinGetDeclaredVersion::EmptyDeclared => self.u8(1),
            WinGetDeclaredVersion::UnknownOrUnpinnedDeclared(s) => {
                self.u8(2)?;
                self.text(s)
            }
            WinGetDeclaredVersion::ExactDeclaredString(s) => {
                self.u8(3)?;
                self.text(s)
            }
        }
    }
    fn channel(&mut self, c: &WinGetDeclaredChannel) -> Option<()> {
        match c {
            WinGetDeclaredChannel::Missing => self.u8(0),
            WinGetDeclaredChannel::EmptyDeclared => self.u8(1),
            WinGetDeclaredChannel::Named(s) => {
                self.u8(2)?;
                self.text(s)
            }
        }
    }
    fn plan(&mut self, w: &WinGetReview) -> Option<()> {
        self.stamp(&w.input_fingerprint)?;
        self.u8(match w.plan.schema() {
            WinGetExportSchema::V1 => 1,
            WinGetExportSchema::V2 => 2,
        })?;
        match w.plan.declared_winget_version() {
            None => self.u8(0)?,
            Some(s) => {
                self.u8(1)?;
                self.text(s)?
            }
        }
        self.flag(w.plan.creation_date_declared())?;
        self.u64(w.plan.source_count() as u64)?;
        self.warnings(w.plan.warning_declaration())?;
        self.u64(w.plan.rows().len() as u64)?;
        for r in w.plan.rows() {
            self.text(r.source().binding_sha256())?;
            self.text(r.package_identifier())?;
            self.version(r.declared_version())?;
            self.channel(r.declared_channel())?;
            self.u8(match r.declared_scope() {
                WinGetDeclaredScope::NotDeclared => 0,
                WinGetDeclaredScope::User => 1,
                WinGetDeclaredScope::Machine => 2,
            })?;
            self.flag(r.source().argument_nonempty())?;
            self.flag(r.initial_override_arguments_present())?;
            self.flag(r.initial_custom_switches_present())?;
            self.flag(r.same_id_across_sources_ambiguous())?;
            self.flag(r.unicode_identity_review_required())?;
        }
        Some(())
    }
    fn row(&mut self, key: Key, r: &Record) -> Option<()> {
        self.raw(&key.tag())?;
        match r {
            Record::Missing(m) => {
                self.u8(0)?;
                self.u8(match m {
                    Missing::NotPrepared => 1,
                    Missing::CaptureUnknown => 2,
                    Missing::DeclinedReview => 3,
                })
            }
            Record::Archive(a) => {
                self.u8(1)?;
                self.opt_stamp(a.container.as_ref())?;
                self.option_number(a.header_count)?;
                self.option_number(a.separately_declared_logical)
            }
            Record::Profile(p) => {
                self.u8(2)?;
                self.u8(1)?;
                self.stamp(&p.payload)?;
                self.u8(2)?;
                self.stamp(&p.sidecar)?;
                self.u8(match p.provenance {
                    ProfileProvenance::SyntheticFixture => 1,
                    ProfileProvenance::CallerDeclaredVsCodeLocalExport => 2,
                })?;
                self.u8(match p.import {
                    ProfileImportDisposition::SyntheticOnlyNoImport => 1,
                    ProfileImportDisposition::RequiresUserImportAfterReview => 2,
                })?;
                self.u8(match p.reinstall { PortableProfileManualReinstall::SyntheticNotApplicable=>1,PortableProfileManualReinstall::IfAppAbsentReviewOfflinePackageThenUserReinstallAndRecheck=>2 })
            }
            Record::WinGet(w) => {
                self.u8(3)?;
                self.plan(w)
            }
        }
    }
    fn digest(&self) -> String {
        sha256_hex(&self.bytes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SizeReview {
    known_declared_containers_and_profiles: u64,
    all_carried_artifact_lengths_declared: bool,
    full_envelope_bytes: Option<u64>,
    installer_bytes: Option<u64>,
}
struct Envelope {
    source: Session,
    revision: u64,
    binding: String,
    records: BTreeMap<Key, Record>,
    size: SizeReview,
}
impl Envelope {
    fn new(
        source: Session,
        revision: u64,
        selected: &[Key],
        records: Vec<(Key, Record)>,
    ) -> Option<Self> {
        if source == [0; 16]
            || revision == 0
            || selected.is_empty()
            || selected.len() > MAX_SELECTIONS
            || records.len() != selected.len()
        {
            return None;
        }
        let exact: BTreeSet<_> = selected.iter().copied().collect();
        if exact.len() != selected.len() || !exact.iter().all(|k| k.valid()) {
            return None;
        }
        let mut rows = BTreeMap::new();
        for (k, r) in records {
            if !exact.contains(&k) || !r.valid(k) || rows.insert(k, r).is_some() {
                return None;
            }
        }
        if rows.len() != exact.len() {
            return None;
        }
        let mut t = Transcript::new(b"fadda-offline-envelope-test-only-v1")?;
        t.raw(&source)?;
        t.u64(revision)?;
        t.u64(rows.len() as u64)?;
        let mut known = 0u64;
        let mut complete = true;
        for (k, r) in &rows {
            t.row(*k, r)?;
            match r {
                Record::Archive(a) => match &a.container {
                    Some(s) => known = known.checked_add(s.len)?,
                    None => complete = false,
                },
                Record::Profile(p) => {
                    known = known
                        .checked_add(p.payload.len)?
                        .checked_add(p.sidecar.len)?;
                }
                // Raw WinGet input is not a carried artifact, redacted projection
                // is not encoded. Missing records never imply zero bytes.
                Record::WinGet(_) | Record::Missing(_) => complete = false,
            }
        }
        Some(Self {
            source,
            revision,
            binding: t.digest(),
            records: rows,
            size: SizeReview {
                known_declared_containers_and_profiles: known,
                all_carried_artifact_lengths_declared: complete,
                full_envelope_bytes: None,
                installer_bytes: None,
            },
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Context {
    source: Session,
    revision: u64,
    envelope_binding: String,
    target: Session,
    epoch: u64,
}
impl Context {
    fn from_envelope(e: &Envelope, target: Session, epoch: u64) -> Option<Self> {
        (target != [0; 16] && target != e.source && epoch != 0).then(|| Self {
            source: e.source,
            revision: e.revision,
            envelope_binding: e.binding.clone(),
            target,
            epoch,
        })
    }
    fn offline_keys(&self) -> Option<(String, String)> {
        let hex = self
            .target
            .iter()
            .map(|v| format!("{v:02x}"))
            .collect::<Vec<_>>()
            .join("");
        let mut t = Transcript::new(b"fadda-offline-target-test-only-v1")?;
        t.raw(&self.source)?;
        t.u64(self.revision)?;
        t.text(&self.envelope_binding)?;
        t.raw(&self.target)?;
        t.u64(self.epoch)?;
        Some((hex, t.digest()))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    ArtifactReview,
    DeclarationReview,
    OfflineDependencyReview,
    SyntheticArchiveReceiptProjection,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Ticket {
    context: Context,
    key: Key,
    phase: Phase,
    serial: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StopKind {
    ConflictBeforeLeaf,
    ChecksumBeforeLeaf,
    WriteFailedAfterOpen,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SyntheticStop {
    Unknown,
    NoEntries,
    Prefix {
        kind: StopKind,
        prior_count: u64,
        prior_logical: u64,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CurrentLeaf {
    CreationRefusedConflict,
    NotOpened,
    OutputUnknownMayBePartial,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartialProjection {
    UnknownUnbound,
    NoEntriesNoDestination,
    StoppedBeforeLaterEntries {
        prior_write_calls: u64,
        prior_logical: u64,
        current: CurrentLeaf,
        destination_readback: WinGetReviewEvidence,
    },
}
fn partial(decl: &ArchiveDeclaration, s: SyntheticStop) -> PartialProjection {
    if s == SyntheticStop::NoEntries
        && decl.header_count == Some(0)
        && decl.separately_declared_logical == Some(0)
    {
        return PartialProjection::NoEntriesNoDestination;
    }
    let SyntheticStop::Prefix {
        kind,
        prior_count,
        prior_logical,
    } = s
    else {
        return PartialProjection::UnknownUnbound;
    };
    let (Some(count), Some(logical)) = (decl.header_count, decl.separately_declared_logical) else {
        return PartialProjection::UnknownUnbound;
    };
    if prior_count >= count || prior_logical > logical || (prior_count == 0 && prior_logical != 0) {
        return PartialProjection::UnknownUnbound;
    }
    PartialProjection::StoppedBeforeLaterEntries {
        prior_write_calls: prior_count,
        prior_logical,
        current: match kind {
            StopKind::ConflictBeforeLeaf => CurrentLeaf::CreationRefusedConflict,
            StopKind::ChecksumBeforeLeaf => CurrentLeaf::NotOpened,
            StopKind::WriteFailedAfterOpen => CurrentLeaf::OutputUnknownMayBePartial,
        },
        destination_readback: WinGetReviewEvidence::NotPerformed,
    }
}

enum Observation<'a> {
    ArchiveToken(&'a [u8]),
    ProfilePair {
        payload: &'a [u8],
        sidecar: &'a [u8],
    },
    Declaration,
    Offline {
        index: usize,
        observed: Option<&'a WinGetOfflineObservation>,
    },
    SyntheticArchiveStop(SyntheticStop),
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Status {
    ContainerMatchOnly,
    OpaquePairMatchOnly,
    ArtifactRefused,
    DeclarationsOnly {
        count: usize,
        warnings: WinGetWarningDeclaration,
    },
    Offline(WinGetOfflineNextReview),
    SyntheticPartial(PartialProjection),
}
// Private owned reply. No public constructor, plan injection or action authority.
struct Reply {
    ticket: Ticket,
    status: Status,
}
struct Review {
    envelope: Envelope,
    context: Context,
    active: bool,
    serial: u64,
    pending: BTreeMap<Key, Ticket>,
    statuses: BTreeMap<Key, Status>,
}
impl Review {
    fn new(e: Envelope, target: Session, epoch: u64) -> Option<Self> {
        let context = Context::from_envelope(&e, target, epoch)?;
        Some(Self {
            envelope: e,
            context,
            active: true,
            serial: 0,
            pending: BTreeMap::new(),
            statuses: BTreeMap::new(),
        })
    }
    fn retire(&mut self) {
        self.active = false;
        self.pending.clear();
        self.statuses.clear();
    }
    fn renew(&mut self, e: Envelope, target: Session) -> bool {
        if !self.active {
            return false;
        }
        let Some(epoch) = self.context.epoch.checked_add(1) else {
            self.retire();
            return false;
        };
        let Some(context) = Context::from_envelope(&e, target, epoch) else {
            self.retire();
            return false;
        };
        self.pending.clear();
        self.statuses.clear();
        self.context = context;
        self.envelope = e;
        true
    }
    fn begin(&mut self, key: Key, phase: Phase) -> Option<Ticket> {
        if !self.active
            || !self
                .envelope
                .records
                .get(&key)
                .is_some_and(|r| r.permits(phase))
        {
            return None;
        }
        let Some(serial) = self.serial.checked_add(1) else {
            self.retire();
            return None;
        };
        self.serial = serial;
        let ticket = Ticket {
            context: self.context.clone(),
            key,
            phase,
            serial,
        };
        self.pending.insert(key, ticket.clone());
        self.statuses.remove(&key);
        Some(ticket)
    }
    fn current(&self, t: &Ticket) -> bool {
        self.active && t.context == self.context && self.pending.get(&t.key) == Some(t)
    }
    fn evaluate(&self, t: &Ticket, obs: Observation<'_>) -> Option<Reply> {
        if !self.current(t) {
            return None;
        }
        let r = self.envelope.records.get(&t.key)?;
        let status = match (t.phase, r, obs) {
            (Phase::ArtifactReview, Record::Archive(a), Observation::ArchiveToken(b)) => {
                if a.container.as_ref()?.matches(b) {
                    Status::ContainerMatchOnly
                } else {
                    Status::ArtifactRefused
                }
            }
            (
                Phase::ArtifactReview,
                Record::Profile(p),
                Observation::ProfilePair { payload, sidecar },
            ) => {
                if p.matches_pair(payload, sidecar) {
                    Status::OpaquePairMatchOnly
                } else {
                    Status::ArtifactRefused
                }
            }
            (Phase::DeclarationReview, Record::WinGet(w), Observation::Declaration) => {
                Status::DeclarationsOnly {
                    count: w.plan.rows().len(),
                    warnings: w.plan.warning_declaration(),
                }
            }
            (
                Phase::OfflineDependencyReview,
                Record::WinGet(w),
                Observation::Offline { index, observed },
            ) => {
                let row = w.plan.rows().get(index)?;
                let (target, epoch) = self.context.offline_keys()?;
                Status::Offline(review_winget_offline_availability(
                    row,
                    Some(WinGetTargetReviewContext {
                        target_key: &target,
                        review_epoch: &epoch,
                    }),
                    observed,
                ))
            }
            (
                Phase::SyntheticArchiveReceiptProjection,
                Record::Archive(a),
                Observation::SyntheticArchiveStop(s),
            ) => Status::SyntheticPartial(partial(a, s)),
            _ => return None,
        };
        Some(Reply {
            ticket: t.clone(),
            status,
        })
    }
    fn accept(&mut self, r: Reply) -> bool {
        if !self.current(&r.ticket) {
            return false;
        }
        self.pending.remove(&r.ticket.key);
        self.statuses.insert(r.ticket.key, r.status);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeclaredRelation {
    Unknown,
    FreeBytesBelowDeclaredLogical,
    FreeBytesAtLeastDeclaredLogicalNotCapacityProof,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConflictDeclaration {
    Unknown,
    NoneReportedNotVerified,
    ReportedConflict,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CompatibilityDeclaration {
    Unknown,
    DeclaredCompatibleNotVerified,
    DeclaredIncompatible,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TargetProjection {
    capacity: DeclaredRelation,
    conflict: ConflictDeclaration,
    compatibility: CompatibilityDeclaration,
    offline: WinGetOfflineNextReview,
    action_authority: bool,
}
fn target_projection(
    free: Option<u64>,
    logical: Option<u64>,
    conflict: ConflictDeclaration,
    compatibility: CompatibilityDeclaration,
    offline: WinGetOfflineNextReview,
) -> TargetProjection {
    TargetProjection {
        capacity: match (free, logical) {
            (Some(a), Some(b)) if a < b => DeclaredRelation::FreeBytesBelowDeclaredLogical,
            (Some(_), Some(_)) => DeclaredRelation::FreeBytesAtLeastDeclaredLogicalNotCapacityProof,
            _ => DeclaredRelation::Unknown,
        },
        conflict,
        compatibility,
        offline,
        action_authority: false,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FixedEvidence {
    authentication: WinGetReviewEvidence,
    transport: WinGetReviewEvidence,
    installation: WinGetReviewEvidence,
    binary_transfer: WinGetReviewEvidence,
    import: WinGetReviewEvidence,
    credential_store_access: WinGetReviewEvidence,
    activation: WinGetReviewEvidence,
    license: WinGetReviewEvidence,
    destination_readback: WinGetReviewEvidence,
    full_source_snapshot: WinGetReviewEvidence,
    opaque_secret_absence: WinGetReviewEvidence,
    real_distinct_pcs: WinGetReviewEvidence,
}
fn evidence() -> FixedEvidence {
    use WinGetReviewEvidence::{NotPerformed, NotVerified};
    FixedEvidence {
        authentication: NotVerified,
        transport: NotPerformed,
        installation: NotPerformed,
        binary_transfer: NotPerformed,
        import: NotPerformed,
        credential_store_access: NotPerformed,
        activation: NotVerified,
        license: NotVerified,
        destination_readback: NotPerformed,
        full_source_snapshot: NotVerified,
        opaque_secret_absence: NotVerified,
        real_distinct_pcs: NotVerified,
    }
}

// Completely inert owned synthetic fixture tokens, not files or real archive
// bytes, installers or app profiles. No path, process, OS or I/O invocation.
const ARCHIVE_TOKEN: &[u8] = b"owned synthetic container identity only; not a FADDBAK1 archive";
const PROFILE_TOKEN: &[u8] = b"owned inert profile fixture";
fn profile_pair(provenance: ProfileProvenance) -> (Vec<u8>, Vec<u8>) {
    let p = PortableProfilePackage::from_opaque_bytes(
        "fixture.code-profile",
        PROFILE_TOKEN.to_vec(),
        provenance,
    )
    .unwrap();
    let sidecar = encode_portable_profile_sidecar(p.manifest(), p.payload()).unwrap();
    (p.payload().to_vec(), sidecar)
}
fn profile_record() -> Record {
    let (p, s) = profile_pair(ProfileProvenance::SyntheticFixture);
    Record::Profile(ProfileReview::from_pair(&p, &s).unwrap())
}
fn archive_decl() -> ArchiveDeclaration {
    ArchiveDeclaration {
        container: Some(Stamp::from_bytes(ARCHIVE_TOKEN)),
        header_count: Some(2),
        separately_declared_logical: Some(15),
    }
}
fn archive_record() -> Record {
    Record::Archive(archive_decl())
}
fn winget_bytes(with_arguments: bool) -> Vec<u8> {
    let extras = if with_arguments {
        r#","InitialOverrideArguments":"OWNED_SYNTHETIC_OVERRIDE_MARKER","InitialCustomSwitches":"OWNED_SYNTHETIC_CUSTOM_MARKER""#
    } else {
        ""
    };
    format!(r#"{{"$schema":"https://aka.ms/winget-packages.schema.2.0.json","WinGetVersion":"1.2.3","Sources":[{{"SourceDetails":{{"Name":"synthetic","Identifier":"Synthetic.Source","Argument":"https://example.invalid/OWNED_SYNTHETIC_SOURCE_MARKER","Type":"Synthetic.Review"}},"Packages":[{{"PackageIdentifier":"Example.App","Version":"1.2.3","Channel":"Stable","Scope":"machine"{extras}}}]}}]}}"#).into_bytes()
}
fn winget_record(warnings: WinGetWarningDeclaration, args: bool) -> Record {
    Record::WinGet(WinGetReview::from_bytes(&winget_bytes(args), warnings).unwrap())
}
fn good() -> Envelope {
    Envelope::new(
        SOURCE,
        1,
        &[A, P, W],
        vec![
            (A, archive_record()),
            (P, profile_record()),
            (
                W,
                winget_record(WinGetWarningDeclaration::NotProvided, false),
            ),
        ],
    )
    .unwrap()
}
fn review() -> Review {
    Review::new(good(), TARGET, 1).unwrap()
}
fn observe(
    r: &Review,
    availability: WinGetLocalAvailabilityDeclaration,
) -> WinGetOfflineObservation {
    let Record::WinGet(w) = r.envelope.records.get(&W).unwrap() else {
        panic!("expected typed declarations")
    };
    let row = &w.plan.rows()[0];
    let (target_key, review_epoch) = r.context.offline_keys().unwrap();
    WinGetOfflineObservation {
        source_sha: row.source().binding_sha256().into(),
        package_id: row.package_identifier().into(),
        version: "1.2.3".into(),
        channel: row.declared_channel().clone(),
        scope: row.declared_scope(),
        target_key,
        review_epoch,
        availability,
    }
}

#[test]
fn explicit_current_source_and_distinct_symbolic_target_roles() {
    assert!(Envelope::new([0; 16], 1, &[A], vec![(A, archive_record())]).is_none());
    assert!(Envelope::new(SOURCE, 0, &[A], vec![(A, archive_record())]).is_none());
    assert!(Review::new(good(), SOURCE, 1).is_none());
    assert!(Review::new(good(), [0; 16], 1).is_none());
    assert!(Review::new(good(), TARGET, 0).is_none());
    let r = review();
    assert_eq!(r.context.source, SOURCE);
    assert_eq!(r.context.target, TARGET);
    assert_eq!(
        evidence().real_distinct_pcs,
        WinGetReviewEvidence::NotVerified
    );
}
#[test]
fn selected_classes_exact_no_implicit_skip_duplicate_or_foreign_slot() {
    assert!(Envelope::new(SOURCE, 1, &[A, P], vec![(A, archive_record())]).is_none());
    assert!(Envelope::new(
        SOURCE,
        1,
        &[A, A],
        vec![(A, archive_record()), (A, archive_record())]
    )
    .is_none());
    assert!(Envelope::new(
        SOURCE,
        1,
        &[A, P],
        vec![(A, archive_record()), (A, archive_record())]
    )
    .is_none());
    assert!(Envelope::new(SOURCE, 1, &[A], vec![(P, profile_record())]).is_none());
    assert!(Envelope::new(SOURCE, 1, &[A], vec![(A, profile_record())]).is_none());
    assert!(Envelope::new(SOURCE, 1, &[], vec![]).is_none());
    for reason in [
        Missing::NotPrepared,
        Missing::CaptureUnknown,
        Missing::DeclinedReview,
    ] {
        let e = Envelope::new(
            SOURCE,
            1,
            &[A, P],
            vec![(A, archive_record()), (P, Record::Missing(reason))],
        )
        .unwrap();
        assert!(matches!(e.records.get(&P),Some(Record::Missing(m)) if *m==reason));
        assert!(!e.size.all_carried_artifact_lengths_declared);
    }
}
#[test]
fn artifact_role_bounds_checked_size_and_same_digest_separate_slots() {
    let p2 = Key::PortableProfile(2);
    let e = Envelope::new(
        SOURCE,
        1,
        &[P, p2],
        vec![(P, profile_record()), (p2, profile_record())],
    )
    .unwrap();
    let (p, s) = profile_pair(ProfileProvenance::SyntheticFixture);
    assert_eq!(
        e.size.known_declared_containers_and_profiles,
        2 * (p.len() + s.len()) as u64
    );
    assert!(Envelope::new(
        SOURCE,
        1,
        &[Key::PortableProfile(65)],
        vec![(Key::PortableProfile(65), profile_record())]
    )
    .is_none());
    assert!(Envelope::new(
        SOURCE,
        1,
        &[Key::PortableProfile(0)],
        vec![(Key::PortableProfile(0), profile_record())]
    )
    .is_none());
    let mut a = archive_decl();
    a.container.as_mut().unwrap().len = u64::MAX;
    assert!(Envelope::new(
        SOURCE,
        1,
        &[A, P],
        vec![(A, Record::Archive(a)), (P, profile_record())]
    )
    .is_none());
    let Record::Profile(mut p) = profile_record() else {
        unreachable!()
    };
    p.payload.len = MAX_PORTABLE_PROFILE_BYTES as u64 + 1;
    assert!(Envelope::new(SOURCE, 1, &[P], vec![(P, Record::Profile(p))]).is_none());
    let Record::Profile(mut p) = profile_record() else {
        unreachable!()
    };
    p.sidecar.len = MAX_PORTABLE_PROFILE_SIDECAR_BYTES as u64 + 1;
    assert!(Envelope::new(SOURCE, 1, &[P], vec![(P, Record::Profile(p))]).is_none());
    let mut t = Transcript::new(b"test").unwrap();
    t.bytes.resize(MAX_TRANSCRIPT, 0);
    assert!(t.u8(1).is_none());
}
#[test]
fn canonical_model_binding_changes_for_exact_content_revision_warning_and_selection() {
    let e = good();
    let reorder = Envelope::new(
        SOURCE,
        1,
        &[W, P, A],
        vec![
            (P, profile_record()),
            (
                W,
                winget_record(WinGetWarningDeclaration::NotProvided, false),
            ),
            (A, archive_record()),
        ],
    )
    .unwrap();
    assert_eq!(e.binding, reorder.binding);
    let revised = Envelope::new(
        SOURCE,
        2,
        &[A, P, W],
        vec![
            (A, archive_record()),
            (P, profile_record()),
            (
                W,
                winget_record(WinGetWarningDeclaration::NotProvided, false),
            ),
        ],
    )
    .unwrap();
    assert_ne!(e.binding, revised.binding);
    let mut a = archive_decl();
    let mut altered = ARCHIVE_TOKEN.to_vec();
    altered[0] ^= 1;
    a.container = Some(Stamp::from_bytes(&altered));
    let changed = Envelope::new(
        SOURCE,
        1,
        &[A, P, W],
        vec![
            (A, Record::Archive(a)),
            (P, profile_record()),
            (
                W,
                winget_record(WinGetWarningDeclaration::NotProvided, false),
            ),
        ],
    )
    .unwrap();
    assert_ne!(e.binding, changed.binding);
    let w = WinGetWarningDeclaration::CallerDeclared {
        warning_count: Some(0),
        unmatched_application_count: None,
    };
    let warning = Envelope::new(
        SOURCE,
        1,
        &[A, P, W],
        vec![
            (A, archive_record()),
            (P, profile_record()),
            (W, winget_record(w, false)),
        ],
    )
    .unwrap();
    assert_ne!(e.binding, warning.binding);
    assert_ne!(
        e.binding,
        Envelope::new(
            SOURCE,
            1,
            &[A, P],
            vec![(A, archive_record()), (P, profile_record())]
        )
        .unwrap()
        .binding
    );
    assert_eq!(e.binding.len(), 64);
}
#[test]
fn archive_stamp_match_is_container_only_not_full_folder_or_restore() {
    let mut r = review();
    let t = r.begin(A, Phase::ArtifactReview).unwrap();
    let reply = r
        .evaluate(&t, Observation::ArchiveToken(ARCHIVE_TOKEN))
        .unwrap();
    assert_eq!(reply.status, Status::ContainerMatchOnly);
    assert!(r.accept(reply));
    let t = r.begin(A, Phase::ArtifactReview).unwrap();
    let mut wrong = ARCHIVE_TOKEN.to_vec();
    wrong[0] ^= 1;
    assert_eq!(
        r.evaluate(&t, Observation::ArchiveToken(&wrong))
            .unwrap()
            .status,
        Status::ArtifactRefused
    );
    assert_eq!(
        evidence().full_source_snapshot,
        WinGetReviewEvidence::NotVerified
    );
    assert_eq!(
        evidence().destination_readback,
        WinGetReviewEvidence::NotPerformed
    );
    let mut header = archive_decl();
    header.container = None;
    let e = Envelope::new(SOURCE, 1, &[A], vec![(A, Record::Archive(header))]).unwrap();
    assert!(!e.size.all_carried_artifact_lengths_declared);
    let mut r = Review::new(e, TARGET, 1).unwrap();
    assert!(r.begin(A, Phase::ArtifactReview).is_none());
}
#[test]
fn unknown_zero_and_inconsistent_archive_declarations_distinguished() {
    let mut unknown = archive_decl();
    unknown.header_count = None;
    unknown.separately_declared_logical = None;
    let mut zero = archive_decl();
    zero.header_count = Some(0);
    zero.separately_declared_logical = Some(0);
    assert_ne!(
        Envelope::new(SOURCE, 1, &[A], vec![(A, Record::Archive(unknown.clone()))])
            .unwrap()
            .binding,
        Envelope::new(SOURCE, 1, &[A], vec![(A, Record::Archive(zero.clone()))])
            .unwrap()
            .binding
    );
    assert_eq!(
        partial(&unknown, SyntheticStop::NoEntries),
        PartialProjection::UnknownUnbound
    );
    assert_eq!(
        partial(&zero, SyntheticStop::NoEntries),
        PartialProjection::NoEntriesNoDestination
    );
    zero.separately_declared_logical = Some(1);
    assert!(Envelope::new(SOURCE, 1, &[A], vec![(A, Record::Archive(zero))]).is_none());
}
#[test]
fn real_profile_codec_binds_exact_opaque_payload_and_sidecar_pair() {
    for (provenance, expected) in [
        (
            ProfileProvenance::SyntheticFixture,
            ProfileImportDisposition::SyntheticOnlyNoImport,
        ),
        (
            ProfileProvenance::CallerDeclaredVsCodeLocalExport,
            ProfileImportDisposition::RequiresUserImportAfterReview,
        ),
    ] {
        let (p, s) = profile_pair(provenance);
        let model = ProfileReview::from_pair(&p, &s).unwrap();
        assert_eq!(model.import, expected);
        assert_eq!(model.provenance, provenance);
        assert!(model.matches_pair(&p, &s));
        assert_eq!(model.payload.sha, sha256_hex(&p));
        assert_eq!(model.sidecar.sha, sha256_hex(&s));
        let desc = decode_portable_profile_sidecar(&s, &p).unwrap();
        assert_eq!(
            desc.manifest().content_evidence(),
            ProfileContentEvidence::OpaqueNotInspected
        );
        assert!(desc.manifest().requires_content_review());
    }
    assert_eq!(
        evidence().opaque_secret_absence,
        WinGetReviewEvidence::NotVerified
    );
}
#[test]
fn profile_changed_same_length_swapped_role_or_manifest_rejected() {
    let (p, s) = profile_pair(ProfileProvenance::SyntheticFixture);
    let m = ProfileReview::from_pair(&p, &s).unwrap();
    let mut wrong = p.clone();
    wrong[0] ^= 1;
    assert!(!m.matches_pair(&wrong, &s));
    assert!(ProfileReview::from_pair(&wrong, &s).is_none());
    assert!(!m.matches_pair(&s, &p));
    let (_, different_sidecar) = profile_pair(ProfileProvenance::CallerDeclaredVsCodeLocalExport);
    assert!(!m.matches_pair(&p, &different_sidecar)); // internally valid pair, but different selected stamp/provenance.
    let mut changed = s.clone();
    changed[0] ^= 1;
    assert!(!m.matches_pair(&p, &changed));
}
#[test]
fn real_winget_parser_preserves_declarations_redacted_and_incomplete() {
    let bytes = winget_bytes(true);
    let w = WinGetReview::from_bytes(&bytes, WinGetWarningDeclaration::NotProvided).unwrap();
    assert_eq!(w.plan.rows().len(), 1);
    let row = &w.plan.rows()[0];
    assert_eq!(row.package_identifier(), "Example.App");
    assert!(row.source().argument_nonempty());
    assert!(row.initial_override_arguments_present());
    assert!(row.initial_custom_switches_present());
    assert_eq!(
        w.plan.export_coverage(),
        WinGetReviewEvidence::ExportOnlyNotComplete
    );
    assert_eq!(
        w.plan.warning_declaration(),
        WinGetWarningDeclaration::NotProvided
    );
    let mut t = Transcript::new(b"test").unwrap();
    t.plan(&w).unwrap();
    let debug = format!("{:?}", w.plan);
    for marker in [
        "OWNED_SYNTHETIC_OVERRIDE_MARKER",
        "OWNED_SYNTHETIC_CUSTOM_MARKER",
        "OWNED_SYNTHETIC_SOURCE_MARKER",
    ] {
        assert!(!t
            .bytes
            .windows(marker.len())
            .any(|b| b == marker.as_bytes()));
        assert!(!debug.contains(marker));
    }
    assert!(
        WinGetReview::from_bytes(b"not an export", WinGetWarningDeclaration::NotProvided).is_none()
    );
}
#[test]
fn winget_input_fingerprint_is_not_carried_installer_or_encoded_plan() {
    let input = winget_bytes(false);
    let warnings = WinGetWarningDeclaration::CallerDeclared {
        warning_count: Some(0),
        unmatched_application_count: Some(0),
    };
    let plan = WinGetReview::from_bytes(&input, warnings).unwrap();
    assert_eq!(plan.input_fingerprint.sha, sha256_hex(&input));
    assert_eq!(plan.plan.warning_declaration(), warnings);
    assert_eq!(
        plan.plan.export_coverage(),
        WinGetReviewEvidence::ExportOnlyNotComplete
    );
    let row = &plan.plan.rows()[0];
    assert_eq!(row.offline_package(), WinGetReviewEvidence::NotAssessed);
    assert_eq!(row.installer_digest(), WinGetReviewEvidence::NotVerified);
    let e = Envelope::new(SOURCE, 1, &[W], vec![(W, Record::WinGet(plan))]).unwrap();
    assert_eq!(e.size.known_declared_containers_and_profiles, 0);
    assert!(!e.size.all_carried_artifact_lengths_declared);
    assert_eq!(e.size.full_envelope_bytes, None);
    assert_eq!(e.size.installer_bytes, None);
}
#[test]
fn current_target_offline_declaration_binds_whole_review_context() {
    let mut r = review();
    let unavailable = observe(&r, WinGetLocalAvailabilityDeclaration::DeclaredUnavailable);
    let t = r.begin(W, Phase::OfflineDependencyReview).unwrap();
    assert_eq!(
        r.evaluate(
            &t,
            Observation::Offline {
                index: 0,
                observed: Some(&unavailable)
            }
        )
        .unwrap()
        .status,
        Status::Offline(WinGetOfflineNextReview::BlockedOfflinePackageUnavailable)
    );
    assert_eq!(
        r.evaluate(
            &t,
            Observation::Offline {
                index: 0,
                observed: None
            }
        )
        .unwrap()
        .status,
        Status::Offline(WinGetOfflineNextReview::Unknown)
    );
    let reviewed = observe(
        &r,
        WinGetLocalAvailabilityDeclaration::ReviewedLocalAvailabilityDeclared,
    );
    assert_eq!(
        r.evaluate(
            &t,
            Observation::Offline {
                index: 0,
                observed: Some(&reviewed)
            }
        )
        .unwrap()
        .status,
        Status::Offline(WinGetOfflineNextReview::UserReinstallAfterSeparateReviewNotPerformed)
    );
    let mut wrong = observe(
        &r,
        WinGetLocalAvailabilityDeclaration::ReviewedLocalAvailabilityDeclared,
    );
    wrong.package_id = "Other.App".into();
    assert_eq!(
        r.evaluate(
            &t,
            Observation::Offline {
                index: 0,
                observed: Some(&wrong)
            }
        )
        .unwrap()
        .status,
        Status::Offline(WinGetOfflineNextReview::StaleOrUnbound)
    );
    let changed = Envelope::new(
        SOURCE,
        2,
        &[W],
        vec![(
            W,
            winget_record(WinGetWarningDeclaration::NotProvided, false),
        )],
    )
    .unwrap();
    assert!(r.renew(changed, TARGET));
    let new = r.begin(W, Phase::OfflineDependencyReview).unwrap();
    assert!(r
        .evaluate(
            &t,
            Observation::Offline {
                index: 0,
                observed: Some(&reviewed)
            }
        )
        .is_none());
    assert_eq!(
        r.evaluate(
            &new,
            Observation::Offline {
                index: 0,
                observed: Some(&reviewed)
            }
        )
        .unwrap()
        .status,
        Status::Offline(WinGetOfflineNextReview::StaleOrUnbound)
    );
    assert_eq!(evidence().installation, WinGetReviewEvidence::NotPerformed);
}
#[test]
fn selected_prepared_row_and_class_phase_required_for_request() {
    let missing = Key::PortableProfile(2);
    let e = Envelope::new(
        SOURCE,
        1,
        &[A, P, W, missing],
        vec![
            (A, archive_record()),
            (P, profile_record()),
            (
                W,
                winget_record(WinGetWarningDeclaration::NotProvided, false),
            ),
            (missing, Record::Missing(Missing::NotPrepared)),
        ],
    )
    .unwrap();
    let mut r = Review::new(e, TARGET, 1).unwrap();
    assert!(r.begin(missing, Phase::ArtifactReview).is_none());
    assert!(r
        .begin(Key::PortableProfile(3), Phase::ArtifactReview)
        .is_none());
    assert!(r.begin(A, Phase::OfflineDependencyReview).is_none());
    assert!(r
        .begin(P, Phase::SyntheticArchiveReceiptProjection)
        .is_none());
    assert!(r.begin(W, Phase::ArtifactReview).is_none());
    let t = r.begin(W, Phase::DeclarationReview).unwrap();
    assert!(r
        .evaluate(&t, Observation::ArchiveToken(ARCHIVE_TOKEN))
        .is_none());
    assert_eq!(
        r.evaluate(&t, Observation::Declaration).unwrap().status,
        Status::DeclarationsOnly {
            count: 1,
            warnings: WinGetWarningDeclaration::NotProvided
        }
    );
}
#[test]
fn private_reply_mints_current_typed_result_and_consumes_once() {
    let mut r = review();
    let t = r.begin(A, Phase::ArtifactReview).unwrap();
    let a = r
        .evaluate(&t, Observation::ArchiveToken(ARCHIVE_TOKEN))
        .unwrap();
    let second = r
        .evaluate(&t, Observation::ArchiveToken(ARCHIVE_TOKEN))
        .unwrap();
    assert_eq!(a.status, Status::ContainerMatchOnly);
    assert!(r.accept(a));
    assert!(!r.accept(second));
    assert!(r
        .evaluate(&t, Observation::ArchiveToken(ARCHIVE_TOKEN))
        .is_none());
    let t = r.begin(P, Phase::ArtifactReview).unwrap();
    let (p, s) = profile_pair(ProfileProvenance::SyntheticFixture);
    let reply = r
        .evaluate(
            &t,
            Observation::ProfilePair {
                payload: &p,
                sidecar: &s,
            },
        )
        .unwrap();
    assert!(r.accept(reply));
    assert_eq!(r.statuses.get(&P), Some(&Status::OpaquePairMatchOnly));
}
#[test]
fn source_target_key_generation_serial_or_phase_mismatch_refused() {
    let mut r = review();
    let t = r.begin(A, Phase::ArtifactReview).unwrap();
    for i in 0..8 {
        let mut bad = t.clone();
        match i {
            0 => bad.context.source = OTHER_TARGET,
            1 => bad.context.target = OTHER_TARGET,
            2 => bad.context.revision += 1,
            3 => bad.context.epoch += 1,
            4 => bad.context.envelope_binding = sha256_hex(b"other"),
            5 => bad.serial += 1,
            6 => bad.key = P,
            _ => bad.phase = Phase::DeclarationReview,
        }
        assert!(r
            .evaluate(&bad, Observation::ArchiveToken(ARCHIVE_TOKEN))
            .is_none());
    }
    let reply = r
        .evaluate(&t, Observation::ArchiveToken(ARCHIVE_TOKEN))
        .unwrap();
    assert!(r.accept(reply));
}
#[test]
fn clear_leave_replacement_and_new_review_retire_stale_replies() {
    for operation in 0..3 {
        let mut r = review();
        let t = r.begin(A, Phase::ArtifactReview).unwrap();
        let reply = r
            .evaluate(&t, Observation::ArchiveToken(ARCHIVE_TOKEN))
            .unwrap();
        match operation {
            0 => r.retire(),
            1 => assert!(r.renew(good(), OTHER_TARGET)),
            _ => assert!(r.renew(
                Envelope::new(SOURCE, 2, &[A], vec![(A, archive_record())]).unwrap(),
                TARGET
            )),
        };
        assert!(!r.accept(reply));
        assert!(r
            .evaluate(&t, Observation::ArchiveToken(ARCHIVE_TOKEN))
            .is_none());
        assert!(r.statuses.is_empty());
    }
    let mut r = review();
    let old = r.begin(A, Phase::ArtifactReview).unwrap();
    let stale = r
        .evaluate(&old, Observation::ArchiveToken(ARCHIVE_TOKEN))
        .unwrap();
    let new = r
        .begin(A, Phase::SyntheticArchiveReceiptProjection)
        .unwrap();
    assert!(!r.accept(stale));
    let reply = r
        .evaluate(
            &new,
            Observation::SyntheticArchiveStop(SyntheticStop::Unknown),
        )
        .unwrap();
    assert!(r.accept(reply));
    assert_eq!(
        r.statuses.get(&A),
        Some(&Status::SyntheticPartial(PartialProjection::UnknownUnbound))
    );
}
#[test]
fn target_conflict_compatibility_and_capacity_declarations_not_authority() {
    let cases = [
        (
            None,
            Some(15),
            ConflictDeclaration::Unknown,
            CompatibilityDeclaration::Unknown,
            WinGetOfflineNextReview::Unknown,
            DeclaredRelation::Unknown,
        ),
        (
            Some(14),
            Some(15),
            ConflictDeclaration::ReportedConflict,
            CompatibilityDeclaration::DeclaredIncompatible,
            WinGetOfflineNextReview::BlockedOfflinePackageUnavailable,
            DeclaredRelation::FreeBytesBelowDeclaredLogical,
        ),
        (
            Some(15),
            Some(15),
            ConflictDeclaration::NoneReportedNotVerified,
            CompatibilityDeclaration::DeclaredCompatibleNotVerified,
            WinGetOfflineNextReview::UserReinstallAfterSeparateReviewNotPerformed,
            DeclaredRelation::FreeBytesAtLeastDeclaredLogicalNotCapacityProof,
        ),
        (
            Some(100),
            None,
            ConflictDeclaration::NoneReportedNotVerified,
            CompatibilityDeclaration::DeclaredCompatibleNotVerified,
            WinGetOfflineNextReview::ReviewLocalPackage,
            DeclaredRelation::Unknown,
        ),
    ];
    for (f, l, c, k, o, expected) in cases {
        let p = target_projection(f, l, c, k, o);
        assert_eq!(p.capacity, expected);
        assert_eq!(p.conflict, c);
        assert_eq!(p.compatibility, k);
        assert_eq!(p.offline, o);
        assert!(!p.action_authority);
    }
}
#[test]
fn partial_archive_typed_prefix_with_current_leaf_and_later_scope() {
    let mut r = review();
    for (kind, leaf) in [
        (
            StopKind::ConflictBeforeLeaf,
            CurrentLeaf::CreationRefusedConflict,
        ),
        (StopKind::ChecksumBeforeLeaf, CurrentLeaf::NotOpened),
        (
            StopKind::WriteFailedAfterOpen,
            CurrentLeaf::OutputUnknownMayBePartial,
        ),
    ] {
        let t = r
            .begin(A, Phase::SyntheticArchiveReceiptProjection)
            .unwrap();
        let reply = r
            .evaluate(
                &t,
                Observation::SyntheticArchiveStop(SyntheticStop::Prefix {
                    kind,
                    prior_count: 1,
                    prior_logical: 7,
                }),
            )
            .unwrap();
        assert_eq!(
            reply.status,
            Status::SyntheticPartial(PartialProjection::StoppedBeforeLaterEntries {
                prior_write_calls: 1,
                prior_logical: 7,
                current: leaf,
                destination_readback: WinGetReviewEvidence::NotPerformed
            })
        );
        assert!(r.accept(reply));
    }
    assert_eq!(
        partial(
            &archive_decl(),
            SyntheticStop::Prefix {
                kind: StopKind::WriteFailedAfterOpen,
                prior_count: 0,
                prior_logical: 0
            }
        ),
        PartialProjection::StoppedBeforeLaterEntries {
            prior_write_calls: 0,
            prior_logical: 0,
            current: CurrentLeaf::OutputUnknownMayBePartial,
            destination_readback: WinGetReviewEvidence::NotPerformed
        }
    );
}
#[test]
fn legacy_unknown_zero_record_and_inconsistent_receipt_distinguished() {
    let a = archive_decl();
    assert_eq!(
        partial(&a, SyntheticStop::Unknown),
        PartialProjection::UnknownUnbound
    );
    assert_eq!(
        partial(&a, SyntheticStop::NoEntries),
        PartialProjection::UnknownUnbound
    );
    for (n, b) in [(2, 15), (0, 4), (1, 16)] {
        assert_eq!(
            partial(
                &a,
                SyntheticStop::Prefix {
                    kind: StopKind::WriteFailedAfterOpen,
                    prior_count: n,
                    prior_logical: b
                }
            ),
            PartialProjection::UnknownUnbound
        );
    }
    let mut unknown = a.clone();
    unknown.separately_declared_logical = None;
    assert_eq!(
        partial(
            &unknown,
            SyntheticStop::Prefix {
                kind: StopKind::ChecksumBeforeLeaf,
                prior_count: 1,
                prior_logical: 7
            }
        ),
        PartialProjection::UnknownUnbound
    );
    let mut zero = a;
    zero.header_count = Some(0);
    zero.separately_declared_logical = Some(0);
    assert_eq!(
        partial(&zero, SyntheticStop::NoEntries),
        PartialProjection::NoEntriesNoDestination
    );
}
#[test]
fn checked_epoch_serial_exhaustion_has_no_reuse_or_new_action() {
    let mut r = review();
    r.serial = u64::MAX;
    assert!(r.begin(A, Phase::ArtifactReview).is_none());
    assert!(!r.active);
    assert!(r.begin(A, Phase::ArtifactReview).is_none());
    let mut r = Review::new(good(), TARGET, u64::MAX).unwrap();
    let t = r.begin(A, Phase::ArtifactReview).unwrap();
    let reply = r
        .evaluate(&t, Observation::ArchiveToken(ARCHIVE_TOKEN))
        .unwrap();
    assert!(!r.renew(good(), TARGET));
    assert!(!r.accept(reply));
    assert!(r.begin(A, Phase::ArtifactReview).is_none());
}
#[test]
fn all_artifacts_matching_does_not_imply_any_transfer_install_or_import() {
    let mut r = review();
    let (p, s) = profile_pair(ProfileProvenance::SyntheticFixture);
    let a = r.begin(A, Phase::ArtifactReview).unwrap();
    let b = r.begin(P, Phase::ArtifactReview).unwrap();
    let w = r.begin(W, Phase::DeclarationReview).unwrap();
    for reply in [
        r.evaluate(&a, Observation::ArchiveToken(ARCHIVE_TOKEN))
            .unwrap(),
        r.evaluate(
            &b,
            Observation::ProfilePair {
                payload: &p,
                sidecar: &s,
            },
        )
        .unwrap(),
        r.evaluate(&w, Observation::Declaration).unwrap(),
    ] {
        assert!(r.accept(reply));
    }
    assert_eq!(r.statuses.len(), 3);
    assert_eq!(
        r.envelope.size.known_declared_containers_and_profiles,
        (ARCHIVE_TOKEN.len() + p.len() + s.len()) as u64
    );
    assert_eq!(r.envelope.size.full_envelope_bytes, None);
    assert_eq!(r.envelope.size.installer_bytes, None);
    assert!(!r.envelope.size.all_carried_artifact_lengths_declared);
    let e = evidence();
    for v in [
        e.transport,
        e.installation,
        e.binary_transfer,
        e.import,
        e.credential_store_access,
        e.destination_readback,
    ] {
        assert_eq!(v, WinGetReviewEvidence::NotPerformed);
    }
    for v in [
        e.authentication,
        e.activation,
        e.license,
        e.full_source_snapshot,
        e.opaque_secret_absence,
        e.real_distinct_pcs,
    ] {
        assert_eq!(v, WinGetReviewEvidence::NotVerified);
    }
}
