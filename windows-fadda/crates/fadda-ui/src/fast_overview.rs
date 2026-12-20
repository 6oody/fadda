//! State and native adapter for the opt-in, read-only drive overview.
//! Nothing here enters Cleaner, indexes paths, or issues a cleanup token.

use crate::batch_scan::{ScanCancel, ScanEpoch};
use std::collections::BTreeMap;
#[cfg(any(windows, test))]
use std::sync::mpsc::TryRecvError;

#[derive(Debug, Clone)]
pub struct OverviewJob {
    epoch: ScanEpoch,
    cancel: ScanCancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnavailableReason {
    Permission,
    Unsupported,
    Journal,
    Changed,
    Bound,
    Incomplete,
}

impl UnavailableReason {
    pub fn label_ar(self) -> &'static str {
        match self {
            Self::Permission => "Windows لم يسمح بالقراءة بالحساب الحالي",
            Self::Unsupported => "غير مدعوم على وحدة التخزين دي",
            Self::Journal => "سجل NTFS غير متاح",
            Self::Changed => "هوية القرص اتغيّرت أثناء الفحص",
            Self::Bound => "وصلنا لحد الفحص قبل النهاية",
            Self::Incomplete => "لم يُثبت الوصول لنهاية الفحص",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeResult {
    Complete {
        identity_name_rows: usize,
        elapsed_ms: u128,
    },
    Unavailable {
        reason: UnavailableReason,
        elapsed_ms: u128,
    },
    AlreadyReported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeStatus {
    Waiting,
    Scanning,
    Done(VolumeResult),
    Interrupted,
    NotScanned,
}

#[derive(Debug, Clone)]
pub struct VolumeRow {
    pub letter: u8,
    pub label: Option<String>,
    pub status: VolumeStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverviewEnd {
    Complete,
    Incomplete,
    Cancelled,
    NoVolumes,
    DiscoveryUnavailable,
    WorkerDisconnected,
}

#[derive(Debug, Clone)]
pub enum OverviewUpdate {
    Discovered(Vec<u8>),
    /// Already-observed drive-type query outcomes; these letters are not scan targets.
    DiscoveredWithUnclassified {
        fixed_letters: Vec<u8>,
        unclassified_letters: usize,
    },
    Started(u8),
    Named(u8, String),
    VolumeDone(u8, VolumeResult),
    End(OverviewEnd),
}

#[derive(Debug, Clone)]
pub struct OverviewEvent {
    pub epoch: ScanEpoch,
    pub update: OverviewUpdate,
}

/// Counts from the rows accepted in this scan epoch, not from estimates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct OverviewProgress {
    pub(crate) confirmed: usize,
    pub(crate) scanning: usize,
    pub(crate) waiting: usize,
    pub(crate) unconfirmed: usize,
    pub(crate) duplicate_letters: usize,
    pub(crate) unclassified_letters: usize,
}

#[derive(Debug, Clone, Default)]
pub struct OverviewState {
    epoch: u64,
    cancel: Option<ScanCancel>,
    discovered: bool,
    unclassified_letters: usize,
    end: Option<OverviewEnd>,
    rows: BTreeMap<u8, VolumeRow>,
    worker_disconnected: bool,
}

impl OverviewState {
    /// Rendering fixture only; never invokes the worker or queries a volume.
    #[cfg(any(windows, test))]
    pub(crate) fn synthetic_demo() -> Self {
        let mut view = Self::default();
        let epoch = view.begin().expect("new demo overview").epoch;
        for update in [
            OverviewUpdate::Discovered(vec![b'C', b'D']),
            OverviewUpdate::Started(b'C'),
            OverviewUpdate::Named(b'C', "قرص النظام".into()),
            OverviewUpdate::VolumeDone(
                b'C',
                VolumeResult::Complete {
                    identity_name_rows: 14,
                    elapsed_ms: 18,
                },
            ),
            OverviewUpdate::Started(b'D'),
            OverviewUpdate::Named(b'D', "قرص المشاريع".into()),
            OverviewUpdate::VolumeDone(
                b'D',
                VolumeResult::Unavailable {
                    reason: UnavailableReason::Bound,
                    elapsed_ms: 46,
                },
            ),
            OverviewUpdate::End(OverviewEnd::Incomplete),
        ] {
            view.apply(OverviewEvent { epoch, update });
        }
        view
    }

    pub fn begin(&mut self) -> Option<OverviewJob> {
        if self.busy() || self.worker_disconnected {
            return None;
        }
        self.epoch = self.epoch.wrapping_add(1);
        self.end = None;
        self.discovered = false;
        self.unclassified_letters = 0;
        self.rows.clear();
        let cancel = ScanCancel::default();
        self.cancel = Some(cancel.clone());
        Some(OverviewJob {
            epoch: ScanEpoch(self.epoch),
            cancel,
        })
    }

    pub fn busy(&self) -> bool {
        self.cancel.is_some()
    }

    pub fn cancelling(&self) -> bool {
        self.cancel.as_ref().is_some_and(ScanCancel::is_requested)
    }

    pub fn end(&self) -> Option<OverviewEnd> {
        self.end
    }

    pub(crate) fn worker_disconnected(&self) -> bool {
        self.worker_disconnected
    }

    /// Called after the receiver's buffered events have been consumed. Preserve a
    /// delivered End; disconnection is only the reason for unfinished work.
    #[cfg(any(windows, test))]
    pub(crate) fn handle_worker_receive_error(&mut self, err: TryRecvError) -> bool {
        if err != TryRecvError::Disconnected || self.worker_disconnected {
            return false;
        }
        self.worker_disconnected = true;
        if self.cancel.take().is_some() {
            self.mark_interrupted_rows();
            self.end = Some(OverviewEnd::WorkerDisconnected);
        }
        true
    }

    #[cfg(windows)]
    pub(crate) fn start_failed(&mut self) {
        self.apply(OverviewEvent {
            epoch: ScanEpoch(self.epoch),
            update: OverviewUpdate::End(OverviewEnd::DiscoveryUnavailable),
        });
    }

    pub fn rows(&self) -> impl Iterator<Item = &VolumeRow> {
        self.rows.values()
    }

    pub(crate) fn progress_summary(&self) -> Option<OverviewProgress> {
        if self.rows.is_empty() && self.unclassified_letters == 0 {
            return None;
        }
        let mut progress = OverviewProgress {
            unclassified_letters: self.unclassified_letters,
            ..OverviewProgress::default()
        };
        for row in self.rows() {
            match row.status {
                VolumeStatus::Done(VolumeResult::Complete {
                    identity_name_rows: 1..,
                    ..
                }) => progress.confirmed += 1,
                VolumeStatus::Scanning => progress.scanning += 1,
                VolumeStatus::Waiting => progress.waiting += 1,
                VolumeStatus::Done(VolumeResult::AlreadyReported) => {
                    progress.duplicate_letters += 1
                }
                _ => progress.unconfirmed += 1,
            }
        }
        Some(progress)
    }

    /// Stops the worker directly; never enqueue a Cancel behind an active scan.
    pub fn cancel(&self) {
        if let Some(ref cancel) = self.cancel {
            cancel.request();
        }
    }

    fn mark_interrupted_rows(&mut self) {
        for row in self.rows.values_mut() {
            row.status = match row.status {
                VolumeStatus::Waiting => VolumeStatus::NotScanned,
                VolumeStatus::Scanning => VolumeStatus::Interrupted,
                status => status,
            };
        }
    }

    fn accept_discovery(&mut self, fixed_letters: Vec<u8>, unclassified_letters: usize) -> bool {
        if self.discovered {
            return false;
        }
        let rows: BTreeMap<_, _> = fixed_letters
            .into_iter()
            .filter(|letter| letter.is_ascii_uppercase())
            .map(|letter| {
                (
                    letter,
                    VolumeRow {
                        letter,
                        label: None,
                        status: VolumeStatus::Waiting,
                    },
                )
            })
            .collect();
        if unclassified_letters > 26 - rows.len() {
            return false;
        }
        self.discovered = true;
        self.rows = rows;
        self.unclassified_letters = unclassified_letters;
        true
    }

    pub fn apply(&mut self, event: OverviewEvent) -> bool {
        if event.epoch != ScanEpoch(self.epoch) || !self.busy() {
            return false;
        }
        if let OverviewUpdate::End(end) = event.update {
            if self.cancelling() || end == OverviewEnd::Cancelled {
                self.end = Some(OverviewEnd::Cancelled);
                self.mark_interrupted_rows();
            } else {
                for row in self.rows.values_mut() {
                    if matches!(row.status, VolumeStatus::Waiting | VolumeStatus::Scanning) {
                        row.status = VolumeStatus::NotScanned;
                    }
                }
                let justified_complete = self.rows.values().any(|row| {
                    matches!(
                        row.status,
                        VolumeStatus::Done(VolumeResult::Complete { .. })
                    )
                }) && self.rows.values().all(|row| {
                    matches!(
                        row.status,
                        VolumeStatus::Done(
                            VolumeResult::Complete { .. } | VolumeResult::AlreadyReported
                        )
                    )
                });
                self.end = Some(
                    if (end == OverviewEnd::Complete && !justified_complete)
                        || (self.unclassified_letters != 0
                            && matches!(end, OverviewEnd::Complete | OverviewEnd::NoVolumes))
                    {
                        OverviewEnd::Incomplete
                    } else {
                        end
                    },
                );
            }
            self.cancel = None;
            return true;
        }
        if self.cancelling() {
            return false;
        }
        match event.update {
            OverviewUpdate::Discovered(letters) => self.accept_discovery(letters, 0),
            OverviewUpdate::DiscoveredWithUnclassified {
                fixed_letters,
                unclassified_letters,
            } => self.accept_discovery(fixed_letters, unclassified_letters),
            OverviewUpdate::Started(letter) => {
                let Some(row) = self.rows.get_mut(&letter) else {
                    return false;
                };
                if row.status != VolumeStatus::Waiting {
                    return false;
                }
                row.status = VolumeStatus::Scanning;
                true
            }
            OverviewUpdate::Named(letter, label) => {
                let Some(row) = self.rows.get_mut(&letter) else {
                    return false;
                };
                if row.status != VolumeStatus::Scanning {
                    return false;
                }
                row.label = Some(label);
                true
            }
            OverviewUpdate::VolumeDone(letter, result) => {
                let Some(row) = self.rows.get_mut(&letter) else {
                    return false;
                };
                if row.status != VolumeStatus::Scanning
                    || matches!(
                        result,
                        VolumeResult::Complete {
                            identity_name_rows: 0,
                            ..
                        }
                    )
                {
                    return false;
                }
                if matches!(
                    result,
                    VolumeResult::Unavailable {
                        reason: UnavailableReason::Changed,
                        ..
                    }
                ) {
                    row.label = None;
                }
                row.status = VolumeStatus::Done(result);
                true
            }
            _ => false,
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn run(job: OverviewJob, mut publish: impl FnMut(OverviewEvent)) {
    publish(OverviewEvent {
        epoch: job.epoch,
        update: OverviewUpdate::End(if job.cancel.is_requested() {
            OverviewEnd::Cancelled
        } else {
            OverviewEnd::DiscoveryUnavailable
        }),
    });
}

#[cfg(windows)]
pub(crate) use windows::run;

#[cfg(any(windows, test))]
const DRIVE_FIXED: u32 = 3;

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DriveScope {
    Fixed,
    Excluded,
    Unclassified,
}

#[cfg(any(windows, test))]
fn classify_drive_type(drive_type: u32) -> DriveScope {
    match drive_type {
        DRIVE_FIXED => DriveScope::Fixed,
        2 | 4 | 5 | 6 => DriveScope::Excluded, // Removable, remote, CD-ROM and RAM disk.
        _ => DriveScope::Unclassified,         // Unknown, no root, or an unrecognized result.
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use fadda_usn::enum_baseline::{
        enumerate_ntfs, Limits, NativeProblem, SelectedVolume, Unavailable,
    };
    use std::collections::BTreeSet;
    use std::ptr::null_mut;
    use std::time::Instant;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetVolumeNameForVolumeMountPointW(root: *const u16, guid: *mut u16, len: u32) -> i32;
        fn GetVolumeInformationW(
            root: *const u16,
            label: *mut u16,
            label_len: u32,
            serial: *mut u32,
            max_component_len: *mut u32,
            flags: *mut u32,
            filesystem: *mut u16,
            filesystem_len: u32,
        ) -> i32;
    }

    fn mount_units(letter: u8) -> [u16; 4] {
        [u16::from(letter), 58, 92, 0]
    }

    fn drive_type(letter: u8) -> u32 {
        unsafe { GetDriveTypeW(mount_units(letter).as_ptr()) }
    }

    fn fixed(letter: u8) -> bool {
        drive_type(letter) == DRIVE_FIXED
    }

    fn classify(error: Unavailable) -> UnavailableReason {
        match error {
            Unavailable::NotLocalNtfs
            | Unavailable::UnsupportedPlatform
            | Unavailable::Native {
                reason: NativeProblem::Unsupported,
                ..
            } => UnavailableReason::Unsupported,
            Unavailable::IdentityChanged => UnavailableReason::Changed,
            Unavailable::Budget
            | Unavailable::Native {
                reason: NativeProblem::BufferLimit,
                ..
            } => UnavailableReason::Bound,
            Unavailable::Native {
                reason: NativeProblem::PermissionDenied,
                ..
            } => UnavailableReason::Permission,
            Unavailable::Native {
                reason: NativeProblem::JournalUnavailable,
                ..
            } => UnavailableReason::Journal,
            _ => UnavailableReason::Incomplete,
        }
    }

    fn mount_failure() -> UnavailableReason {
        if matches!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(5 | 1314)
        ) {
            UnavailableReason::Permission
        } else {
            UnavailableReason::Incomplete
        }
    }

    fn selection(letter: u8) -> Result<(SelectedVolume, String), UnavailableReason> {
        if !fixed(letter) {
            return Err(UnavailableReason::Changed);
        }
        let mut guid = [0u16; 64];
        if unsafe {
            GetVolumeNameForVolumeMountPointW(mount_units(letter).as_ptr(), guid.as_mut_ptr(), 64)
        } == 0
        {
            return Err(mount_failure());
        }
        let end = guid
            .iter()
            .position(|&unit| unit == 0)
            .ok_or(UnavailableReason::Incomplete)?;
        let guid_text =
            String::from_utf16(&guid[..end]).map_err(|_| UnavailableReason::Incomplete)?;
        let mut serial = 0;
        let mut label = [0u16; 261];
        if unsafe {
            GetVolumeInformationW(
                guid.as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                &mut serial,
                null_mut(),
                null_mut(),
                null_mut(),
                0,
            )
        } == 0
        {
            return Err(mount_failure());
        }
        let mount = format!("{}:\\", char::from(letter));
        let selection = SelectedVolume::new(&mount, &guid_text, serial).map_err(classify)?;
        let end = label
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(label.len());
        let label = String::from_utf16_lossy(&label[..end])
            .chars()
            .filter(|c| {
                !c.is_control()
                    && !matches!(*c,
                        '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                    )
            })
            .take(48)
            .collect();
        Ok((selection, label))
    }

    pub(crate) fn run(job: OverviewJob, mut publish: impl FnMut(OverviewEvent)) {
        let mut send = |update| {
            publish(OverviewEvent {
                epoch: job.epoch,
                update,
            })
        };
        let stop = || job.cancel.is_requested();
        if stop() {
            send(OverviewUpdate::End(OverviewEnd::Cancelled));
            return;
        }
        let mask = unsafe { GetLogicalDrives() };
        if mask == 0 {
            send(OverviewUpdate::End(OverviewEnd::DiscoveryUnavailable));
            return;
        }
        let mut fixed_letters = Vec::new();
        let mut unclassified_letters = 0;
        for letter in (b'A'..=b'Z').filter(|&l| mask & (1 << (l - b'A')) != 0) {
            if stop() {
                send(OverviewUpdate::End(OverviewEnd::Cancelled));
                return;
            }
            match classify_drive_type(drive_type(letter)) {
                DriveScope::Fixed => fixed_letters.push(letter),
                DriveScope::Excluded => {}
                DriveScope::Unclassified => unclassified_letters += 1,
            }
        }
        if unclassified_letters != 0 {
            send(OverviewUpdate::DiscoveredWithUnclassified {
                fixed_letters: fixed_letters.clone(),
                unclassified_letters,
            });
        } else if fixed_letters.is_empty() {
            send(OverviewUpdate::End(OverviewEnd::NoVolumes));
            return;
        } else {
            send(OverviewUpdate::Discovered(fixed_letters.clone()));
        }
        let mut verified_ids = BTreeSet::new();
        let mut incomplete = unclassified_letters != 0;
        for letter in fixed_letters {
            if stop() {
                break;
            }
            send(OverviewUpdate::Started(letter));
            let t0 = Instant::now();
            let (selected, label) = match selection(letter) {
                Ok(value) => value,
                Err(reason) => {
                    incomplete = true;
                    send(OverviewUpdate::VolumeDone(
                        letter,
                        VolumeResult::Unavailable {
                            reason,
                            elapsed_ms: t0.elapsed().as_millis(),
                        },
                    ));
                    continue;
                }
            };
            if !label.trim().is_empty() {
                send(OverviewUpdate::Named(letter, label));
            }
            let identity = (
                selected.guid_root().to_ascii_lowercase(),
                selected.expected_serial(),
            );
            if verified_ids.contains(&identity) {
                send(OverviewUpdate::VolumeDone(
                    letter,
                    VolumeResult::AlreadyReported,
                ));
                continue;
            }
            // The library opens read-only with existing privileges, validates both
            // mount bindings/serial, and publishes only after authoritative EOF.
            let result = enumerate_ntfs(&selected, Limits::default(), stop)
                .map(|inventory| inventory.records().len());
            if stop() || matches!(result, Err(Unavailable::Cancelled)) {
                send(OverviewUpdate::End(OverviewEnd::Cancelled));
                return;
            }
            let outcome = match result {
                Ok(identity_name_rows) => {
                    let still_same = selection(letter).is_ok_and(|(then, _)| {
                        then.guid_root().eq_ignore_ascii_case(selected.guid_root())
                            && then.expected_serial() == selected.expected_serial()
                    });
                    if still_same {
                        verified_ids.insert(identity);
                        VolumeResult::Complete {
                            identity_name_rows,
                            elapsed_ms: t0.elapsed().as_millis(),
                        }
                    } else {
                        incomplete = true;
                        VolumeResult::Unavailable {
                            reason: UnavailableReason::Changed,
                            elapsed_ms: t0.elapsed().as_millis(),
                        }
                    }
                }
                Err(error) => {
                    incomplete = true;
                    VolumeResult::Unavailable {
                        reason: classify(error),
                        elapsed_ms: t0.elapsed().as_millis(),
                    }
                }
            };
            if stop() {
                break;
            }
            send(OverviewUpdate::VolumeDone(letter, outcome));
        }
        send(OverviewUpdate::End(if stop() {
            OverviewEnd::Cancelled
        } else if incomplete || verified_ids.is_empty() {
            OverviewEnd::Incomplete
        } else {
            OverviewEnd::Complete
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ActiveTab, AppState, WorkerEvent};
    use std::sync::mpsc::{self, Receiver};

    fn evt(job: &OverviewJob, update: OverviewUpdate) -> OverviewEvent {
        OverviewEvent {
            epoch: job.epoch,
            update,
        }
    }

    fn ready(letter: u8) -> OverviewUpdate {
        OverviewUpdate::VolumeDone(
            letter,
            VolumeResult::Complete {
                identity_name_rows: 8,
                elapsed_ms: 23,
            },
        )
    }

    fn drain_fake_worker(state: &mut AppState, inbox: &Receiver<WorkerEvent>) -> bool {
        loop {
            match inbox.try_recv() {
                Ok(event) => state.apply_event(event),
                Err(err) => return state.fast_overview.handle_worker_receive_error(err),
            }
        }
    }

    #[test]
    fn disconnected_overview_keeps_confirmed_scopes_and_marks_unfinished_rows() {
        use crate::layout::{build_scene, DrawCmd, UiAction};

        for stop_requested in [false, true] {
            let mut state = AppState::new("fake worker".into(), false, false, false);
            state.tab = ActiveTab::Overview;
            let job = state.fast_overview.begin().unwrap();
            let (sender, inbox) = mpsc::channel();
            for event in [
                OverviewUpdate::Discovered(vec![b'X', b'Y', b'Z']),
                OverviewUpdate::Started(b'X'),
                ready(b'X'),
                OverviewUpdate::Started(b'Y'),
            ] {
                sender
                    .send(WorkerEvent::FastOverview(evt(&job, event)))
                    .unwrap();
            }

            assert!(
                !drain_fake_worker(&mut state, &inbox),
                "empty is not disconnected"
            );
            assert!(state.fast_overview.busy());
            if stop_requested {
                state.fast_overview.cancel();
                // A live sender can be waiting on I/O without an End or a disconnect.
                assert!(!drain_fake_worker(&mut state, &inbox));
                sender
                    .send(WorkerEvent::FastOverview(evt(&job, ready(b'Y'))))
                    .unwrap();
                assert!(!drain_fake_worker(&mut state, &inbox));
                let view = &state.fast_overview;
                assert!(view.busy() && view.cancelling());
                assert_eq!(view.end(), None);
                assert_eq!(view.progress_summary().unwrap().confirmed, 1);
                assert_eq!(view.progress_summary().unwrap().scanning, 1);

                let scene = build_scene(&state, 640.0, 460.0, None, None);
                let waiting = scene
                    .cmds
                    .iter()
                    .find_map(|cmd| match cmd {
                        DrawCmd::Text { text, .. }
                            if text.starts_with("جارٍ الإيقاف بعد انتهاء طلب ويندوز الجاري") =>
                        {
                            Some(text)
                        }
                        _ => None,
                    })
                    .expect("Stop is pending until the worker reports a terminal event");
                assert!(waiting.contains("أقراص تأكد فحصها: 1"));
                assert!(waiting.contains("قيد الفحص: 1"));
                assert!(!waiting.contains('%') && !waiting.contains('٪'));
                assert!(scene.keyboard_target(&UiAction::RunFastOverview).is_none());
                assert!(scene
                    .keyboard_target(&UiAction::CancelFastOverview)
                    .is_none());
            }
            drop(sender); // No terminal event, and no real worker, I/O or timeout.
            assert!(drain_fake_worker(&mut state, &inbox));
            assert!(
                !drain_fake_worker(&mut state, &inbox),
                "disconnect is idempotent"
            );
            let view = &mut state.fast_overview;
            assert_eq!(view.end(), Some(OverviewEnd::WorkerDisconnected));
            assert!(!view.busy() && !view.cancelling());
            assert!(
                view.begin().is_none(),
                "this receiver cannot restart its sender"
            );
            assert!(!view.apply(evt(&job, ready(b'Y'))));
            assert_eq!(
                view.rows()
                    .map(|row| (row.letter, row.status))
                    .collect::<Vec<_>>(),
                [
                    (
                        b'X',
                        VolumeStatus::Done(VolumeResult::Complete {
                            identity_name_rows: 8,
                            elapsed_ms: 23,
                        })
                    ),
                    (b'Y', VolumeStatus::Interrupted),
                    (b'Z', VolumeStatus::NotScanned),
                ]
            );

            let scene = build_scene(&state, 640.0, 460.0, None, None);
            let warning = scene
                .cmds
                .iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. }
                        if text.starts_with("انقطع الاتصال بخدمة الفحص") =>
                    {
                        assert_eq!(rect.intersect(scene.content_viewport), Some(*rect));
                        Some(text)
                    }
                    _ => None,
                })
                .unwrap();
            assert!(warning.contains("أقراص تأكد فحصها: 1"));
            assert!(warning.contains("بلا نتيجة مؤكدة: 2"));
            assert!(!warning.contains("قيد الفحص") && !warning.contains("في الانتظار"));
            assert!(scene
                .keyboard_target(&UiAction::CancelFastOverview)
                .is_none());
            assert!(scene.keyboard_target(&UiAction::RunFastOverview).is_none());
        }
    }

    #[test]
    fn buffered_end_is_applied_before_worker_disconnect() {
        let mut state = AppState::new("fake worker".into(), false, false, false);
        let job = state.fast_overview.begin().unwrap();
        let (sender, inbox) = mpsc::channel();
        for event in [
            OverviewUpdate::Discovered(vec![b'X', b'Y']),
            OverviewUpdate::Started(b'X'),
            ready(b'X'),
            OverviewUpdate::Started(b'Y'),
            ready(b'Y'),
            OverviewUpdate::End(OverviewEnd::Complete),
        ] {
            sender
                .send(WorkerEvent::FastOverview(evt(&job, event)))
                .unwrap();
        }
        drop(sender);

        assert!(drain_fake_worker(&mut state, &inbox));
        let view = &mut state.fast_overview;
        assert_eq!(view.end(), Some(OverviewEnd::Complete));
        assert_eq!(view.progress_summary().unwrap().confirmed, 2);
        assert!(!view.busy());
        assert!(view.begin().is_none());
    }

    #[test]
    fn visible_completions_are_immutable_and_stop_suppresses_the_inflight_volume() {
        let mut s = OverviewState::default();
        let job = s.begin().unwrap();
        assert!(s.apply(evt(
            &job,
            OverviewUpdate::Discovered(vec![b'C', b'D', b'F'])
        )));
        assert!(s.apply(evt(&job, OverviewUpdate::Started(b'C'))));
        assert!(s.apply(evt(&job, ready(b'C'))));
        assert!(!s.apply(evt(&job, ready(b'C'))));
        assert!(s.apply(evt(&job, OverviewUpdate::Started(b'D'))));
        s.cancel();
        assert!(job.cancel.is_requested());
        assert!(s.begin().is_none());
        assert!(!s.apply(evt(&job, ready(b'D'))));
        assert!(s.apply(evt(&job, OverviewUpdate::End(OverviewEnd::Cancelled))));
        let status: Vec<_> = s.rows().map(|row| row.status).collect();
        assert!(matches!(
            status.as_slice(),
            [
                VolumeStatus::Done(_),
                VolumeStatus::Interrupted,
                VolumeStatus::NotScanned
            ]
        ));
    }

    #[test]
    fn stale_epoch_and_incomplete_coverage_never_turn_into_a_completed_overview() {
        let mut s = OverviewState::default();
        let old = s.begin().unwrap();
        assert!(s.apply(evt(&old, OverviewUpdate::End(OverviewEnd::NoVolumes))));
        let next = s.begin().unwrap();
        assert!(s.apply(evt(&next, OverviewUpdate::Discovered(vec![b'C', b'F']))));
        assert!(!s.apply(evt(&old, OverviewUpdate::Started(b'C'))));
        assert!(!s.apply(evt(&old, ready(b'C'))));
        assert!(s.apply(evt(&next, OverviewUpdate::Started(b'C'))));
        assert!(s.apply(evt(&next, ready(b'C'))));
        assert!(s.apply(evt(&next, OverviewUpdate::End(OverviewEnd::Complete))));
        assert_eq!(s.end(), Some(OverviewEnd::Incomplete));
    }

    #[test]
    fn overview_summary_shows_confirmed_progress_and_keeps_incomplete_scopes_distinct() {
        use crate::layout::{build_scene, DrawCmd};
        use crate::state::{ActiveTab, AppState, WorkerEvent};

        const SUMMARY: &str = "أقراص تأكد فحصها:";
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Overview;
        let text = |state: &AppState| {
            let scene = build_scene(state, 640.0, 460.0, None, None);
            scene.cmds.into_iter().find_map(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } if text.contains(SUMMARY) => {
                    assert!(rect.y >= scene.content_viewport.y);
                    assert!(rect.bottom() <= scene.content_viewport.bottom());
                    Some(text)
                }
                _ => None,
            })
        };
        let job = state.fast_overview.begin().unwrap();
        assert!(text(&state).is_none());

        state.apply_event(WorkerEvent::FastOverview(evt(
            &job,
            OverviewUpdate::Discovered(vec![b'X', b'Y', b'Z', b'R', b'S']),
        )));
        assert!(text(&state).unwrap().contains("أقراص تأكد فحصها: 0"));
        for update in [
            OverviewUpdate::Started(b'X'),
            ready(b'X'),
            OverviewUpdate::Started(b'Y'),
            OverviewUpdate::VolumeDone(b'Y', VolumeResult::AlreadyReported),
            OverviewUpdate::Started(b'Z'),
            OverviewUpdate::VolumeDone(
                b'Z',
                VolumeResult::Unavailable {
                    reason: UnavailableReason::Permission,
                    elapsed_ms: 3,
                },
            ),
            OverviewUpdate::Started(b'R'),
            OverviewUpdate::VolumeDone(
                b'R',
                VolumeResult::Complete {
                    identity_name_rows: 0,
                    elapsed_ms: 0,
                },
            ),
        ] {
            state.apply_event(WorkerEvent::FastOverview(evt(&job, update)));
        }
        let active = text(&state).unwrap();
        for label in [
            "أقراص تأكد فحصها: 1",
            "قيد الفحص: 1",
            "في الانتظار: 1",
            "بلا نتيجة مؤكدة: 1",
            "حروف مكررة: 1",
        ] {
            assert!(active.contains(label), "missing {label}");
        }

        state.fast_overview.cancel();
        state.apply_event(WorkerEvent::FastOverview(evt(&job, ready(b'R'))));
        state.apply_event(WorkerEvent::FastOverview(evt(
            &job,
            OverviewUpdate::End(OverviewEnd::Cancelled),
        )));
        let stopped = text(&state).unwrap();
        assert!(stopped.contains("أقراص تأكد فحصها: 1"));
        assert!(stopped.contains("بلا نتيجة مؤكدة: 3"));
        assert!(stopped.contains("حروف مكررة: 1"));
        assert!(!stopped.contains("قيد الفحص") && !stopped.contains("في الانتظار"));

        let _next = state.fast_overview.begin().unwrap();
        state.apply_event(WorkerEvent::FastOverview(evt(&job, ready(b'S'))));
        assert!(text(&state).is_none());
    }

    #[test]
    fn incomplete_overview_keeps_confirmed_record_counts_on_their_own_rows() {
        use crate::layout::{build_scene, DrawCmd};
        use crate::state::{ActiveTab, AppState, WorkerEvent};

        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Overview;
        let job = state.fast_overview.begin().unwrap();

        let complete = |letter, identity_name_rows| {
            OverviewUpdate::VolumeDone(
                letter,
                VolumeResult::Complete {
                    identity_name_rows,
                    elapsed_ms: 20,
                },
            )
        };
        for update in [
            OverviewUpdate::Discovered(vec![b'X', b'Y', b'Z']),
            OverviewUpdate::Started(b'X'),
            complete(b'X', 11),
            OverviewUpdate::Started(b'Y'),
            complete(b'Y', 31),
            OverviewUpdate::Started(b'Z'),
            OverviewUpdate::VolumeDone(
                b'Z',
                VolumeResult::Unavailable {
                    reason: UnavailableReason::Permission,
                    elapsed_ms: 20,
                },
            ),
            OverviewUpdate::End(OverviewEnd::Incomplete),
        ] {
            state.apply_event(WorkerEvent::FastOverview(evt(&job, update)));
        }
        assert_eq!(state.fast_overview.end(), Some(OverviewEnd::Incomplete));

        let scene = build_scene(&state, 640.0, 720.0, None, None);
        let text_runs = scene
            .cmds
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } => Some((text.as_str(), *rect)),
                _ => None,
            })
            .collect::<Vec<_>>();
        let (_, summary) = text_runs
            .iter()
            .find(|(text, _)| {
                text.contains("لا يوجد إجمالي لكل الأقراص")
                    && text.contains("أقراص تأكد فحصها: 2")
                    && text.contains("بلا نتيجة مؤكدة: 1")
            })
            .expect("partial coverage, not an all-drive total");
        let mut last_row_bottom = summary.bottom();
        for (drive, expected) in [
            ("X:", "11 سجل اسم وهوية"),
            ("Y:", "31 سجل اسم وهوية"),
            ("Z:", "غير متاح: Windows لم يسمح بالقراءة"),
        ] {
            let (_, badge) = text_runs
                .iter()
                .find(|(text, _)| *text == drive)
                .expect("drive row");
            let (_, row_status) = text_runs
                .iter()
                .find(|(text, rect)| {
                    text.starts_with(expected) && rect.y > badge.y && rect.y < badge.bottom()
                })
                .expect("result belongs to the displayed drive");
            last_row_bottom = last_row_bottom.max(row_status.bottom());
        }

        let overview_runs = text_runs
            .iter()
            .filter(|(_, rect)| rect.y >= summary.y && rect.y <= last_row_bottom);
        assert_eq!(
            overview_runs
                .clone()
                .filter(|(text, _)| text.contains("سجل اسم وهوية"))
                .count(),
            2
        );
        assert!(!overview_runs
            .map(|(text, _)| *text)
            .flat_map(|text| text.split_whitespace())
            .map(|word| word.trim_matches(|c: char| !c.is_ascii_digit()))
            .any(|number| matches!(number, "42" | "0")));
    }

    #[test]
    fn scope_with_an_unclassified_letter_never_looks_complete() {
        use crate::layout::{build_scene, DrawCmd};
        use crate::state::{ActiveTab, AppState};

        assert_eq!(classify_drive_type(3), DriveScope::Fixed);
        for known_excluded in [2, 4, 5, 6] {
            assert_eq!(classify_drive_type(known_excluded), DriveScope::Excluded);
        }
        for unresolved in [0, 1, 7] {
            assert_eq!(classify_drive_type(unresolved), DriveScope::Unclassified);
        }

        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Overview;
        let job = state.fast_overview.begin().unwrap();
        let banner = |state: &AppState, needle: &str| {
            let scene = build_scene(state, 640.0, 460.0, None, None);
            scene
                .cmds
                .into_iter()
                .find_map(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } if text.contains(needle) => {
                        assert!(rect.y >= scene.content_viewport.y);
                        assert!(rect.bottom() <= scene.content_viewport.bottom());
                        Some(text)
                    }
                    _ => None,
                })
                .expect("visible status")
        };
        banner(&state, "بنحدد حروف الأقراص");
        assert!(state.fast_overview.apply(evt(
            &job,
            OverviewUpdate::DiscoveredWithUnclassified {
                fixed_letters: vec![b'X'],
                unclassified_letters: 1,
            },
        )));
        assert_eq!(
            state
                .fast_overview
                .rows()
                .map(|row| row.letter)
                .collect::<Vec<_>>(),
            [b'X']
        );
        let queued = banner(&state, "حروف لم يتحدد نوعها: 1");
        assert!(queued.contains("أقراص تأكد فحصها: 0"));
        assert!(queued.contains("في الانتظار: 1"));

        for update in [
            OverviewUpdate::Started(b'X'),
            ready(b'X'),
            OverviewUpdate::End(OverviewEnd::Complete),
        ] {
            assert!(state.fast_overview.apply(evt(&job, update)));
        }
        assert_eq!(state.fast_overview.end(), Some(OverviewEnd::Incomplete));
        let partial = banner(&state, "حروف لم يتحدد نوعها: 1");
        assert!(partial.contains("نطاق الفحص غير مكتمل"));
        assert!(partial.contains("أقراص تأكد فحصها: 1"));
        assert!(!partial.contains("اكتمل التحقق"));

        let next = state.fast_overview.begin().unwrap();
        assert!(state.fast_overview.progress_summary().is_none());
        for update in [
            OverviewUpdate::DiscoveredWithUnclassified {
                fixed_letters: vec![],
                unclassified_letters: 1,
            },
            OverviewUpdate::End(OverviewEnd::NoVolumes),
        ] {
            assert!(state.fast_overview.apply(evt(&next, update)));
        }
        assert_eq!(state.fast_overview.end(), Some(OverviewEnd::Incomplete));
        assert_eq!(state.fast_overview.rows().count(), 0);
        let unknown_only = banner(&state, "حروف لم يتحدد نوعها: 1");
        assert!(unknown_only.contains("نطاق الفحص غير مكتمل"));
        assert!(!unknown_only.contains("لم يُعثر"));
    }

    #[test]
    fn overview_worker_keeps_unclassified_separate_from_failed_known_scopes() {
        use crate::state::{AppState, WorkerEvent};

        let mut state = AppState::new("synthetic".into(), false, false, false);
        let post = |state: &mut AppState, job: &OverviewJob, update| {
            state.apply_event(WorkerEvent::FastOverview(evt(job, update)));
        };
        let job = state.fast_overview.begin().unwrap();
        let unavailable = |reason| VolumeResult::Unavailable {
            reason,
            elapsed_ms: 1,
        };
        for update in [
            OverviewUpdate::DiscoveredWithUnclassified {
                fixed_letters: vec![b'X', b'Y'],
                unclassified_letters: 1,
            },
            // A legacy replay must not replace the first discovery or erase its unknown count.
            OverviewUpdate::Discovered(vec![b'Z']),
            OverviewUpdate::Started(b'X'),
            OverviewUpdate::VolumeDone(b'X', unavailable(UnavailableReason::Permission)),
            OverviewUpdate::Started(b'Y'),
            OverviewUpdate::Named(b'Y', "stale label".into()),
            OverviewUpdate::VolumeDone(b'Y', unavailable(UnavailableReason::Changed)),
            OverviewUpdate::End(OverviewEnd::Incomplete),
        ] {
            post(&mut state, &job, update);
        }
        let view = &state.fast_overview;
        assert_eq!(view.end(), Some(OverviewEnd::Incomplete));
        let progress = view.progress_summary().unwrap();
        assert_eq!(progress.confirmed, 0);
        assert_eq!(progress.unconfirmed, 2);
        assert_eq!(progress.unclassified_letters, 1);
        assert_eq!(
            view.rows()
                .map(|row| (row.letter, row.status, row.label.as_deref()))
                .collect::<Vec<_>>(),
            [
                (
                    b'X',
                    VolumeStatus::Done(unavailable(UnavailableReason::Permission)),
                    None
                ),
                (
                    b'Y',
                    VolumeStatus::Done(unavailable(UnavailableReason::Changed)),
                    None
                ),
            ]
        );

        let legacy = state.fast_overview.begin().unwrap();
        for update in [
            OverviewUpdate::Discovered(vec![b'Z']),
            OverviewUpdate::Started(b'Z'),
            ready(b'Z'),
            OverviewUpdate::End(OverviewEnd::Complete),
        ] {
            post(&mut state, &legacy, update);
        }
        let view = &state.fast_overview;
        assert_eq!(view.end(), Some(OverviewEnd::Complete));
        let progress = view.progress_summary().unwrap();
        assert_eq!(progress.confirmed, 1);
        assert_eq!(progress.unconfirmed, 0);
        assert_eq!(progress.unclassified_letters, 0);
    }

    #[test]
    fn no_eligible_fixed_volumes_is_distinct_from_unsupported_fixed_volume() {
        use crate::layout::{build_scene, DrawCmd};
        use crate::state::{ActiveTab, AppState};

        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = ActiveTab::Overview;
        let texts = |state: &AppState| {
            build_scene(state, 820.0, 460.0, None, None)
                .cmds
                .into_iter()
                .filter_map(|cmd| match cmd {
                    DrawCmd::Text { text, .. } => Some(text),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let no_fixed_message = "لم يُعثر على أقراص محلية ثابتة بحروف";

        // The Windows adapter emits NoVolumes without a Discovered event for an empty eligible set.
        let job = state.fast_overview.begin().unwrap();
        assert!(state
            .fast_overview
            .apply(evt(&job, OverviewUpdate::End(OverviewEnd::NoVolumes))));
        assert_eq!(state.fast_overview.end(), Some(OverviewEnd::NoVolumes));
        assert_eq!(state.fast_overview.rows().count(), 0);
        assert!(!state.fast_overview.busy());
        assert!(texts(&state).iter().any(|text| text == no_fixed_message));

        let job = state.fast_overview.begin().unwrap();
        for update in [
            OverviewUpdate::Discovered(vec![b'X']),
            OverviewUpdate::Started(b'X'),
        ] {
            assert!(state.fast_overview.apply(evt(&job, update)));
        }
        assert!(!state.fast_overview.apply(evt(
            &job,
            OverviewUpdate::VolumeDone(
                b'X',
                VolumeResult::Complete {
                    identity_name_rows: 0,
                    elapsed_ms: 0,
                },
            ),
        )));
        let unavailable = VolumeResult::Unavailable {
            reason: UnavailableReason::Unsupported,
            elapsed_ms: 25,
        };
        for update in [
            OverviewUpdate::VolumeDone(b'X', unavailable),
            OverviewUpdate::End(OverviewEnd::Incomplete),
        ] {
            assert!(state.fast_overview.apply(evt(&job, update)));
        }
        assert_eq!(state.fast_overview.end(), Some(OverviewEnd::Incomplete));
        assert!(!state.fast_overview.busy());
        assert_eq!(
            state
                .fast_overview
                .rows()
                .map(|row| (row.letter, row.status))
                .collect::<Vec<_>>(),
            [(b'X', VolumeStatus::Done(unavailable))]
        );

        let unsupported_text = texts(&state);
        assert!(unsupported_text
            .iter()
            .any(|text| text.starts_with("غير متاح: غير مدعوم على وحدة التخزين دي")));
        assert!(!unsupported_text.iter().any(|text| text == no_fixed_message
            || text.starts_with("0 سجل")
            || text.starts_with("اكتمل التحقق")));
    }
}
