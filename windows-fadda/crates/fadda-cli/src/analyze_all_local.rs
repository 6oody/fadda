//! Opt-in metadata-only baseline for fixed, local, lettered Windows volumes.
//! Intentionally does not use Engine, MFT/USN indexes, proof tokens, or cleanup.

const FLAG: &str = "--analyze-all-local";
pub(crate) const USAGE: &str =
    "Usage: fadda --analyze-all-local (Windows fixed local drive letters; metadata walk only)";

pub(crate) fn requested(args: &[String]) -> Option<bool> {
    args.iter()
        .skip(1)
        .any(|arg| arg == FLAG)
        .then(|| args.len() == 2 && args[1] == FLAG)
}

#[cfg(any(windows, test))]
fn is_volume_guid_path(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let Some(middle) = lower
        .strip_prefix(r"\\?\volume{")
        .and_then(|s| s.strip_suffix("}\\"))
    else {
        return false;
    };
    middle.len() == 36
        && middle.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

#[cfg(not(windows))]
pub(crate) fn run() -> i32 {
    eprintln!("{USAGE}");
    2
}

#[cfg(any(windows, test))]
mod walk {
    use std::fs;
    use std::io;
    use std::path::Path;

    #[derive(Debug, Default, PartialEq, Eq)]
    pub struct Counts {
        pub files: u64,
        pub dirs: u64,
        pub logical_bytes: u64,
        pub skipped: u64,
        pub enumeration_errors: u64,
        pub metadata_errors: u64,
        pub directory_open_errors: u64,
    }

    impl Counts {
        pub fn errors(&self) -> u64 {
            self.enumeration_errors
                .saturating_add(self.metadata_errors)
                .saturating_add(self.directory_open_errors)
        }

        pub fn is_partial(&self) -> bool {
            self.errors() > 0 || self.skipped > 0
        }
    }

    fn skip(metadata: &fs::Metadata) -> bool {
        if metadata.file_type().is_symlink() {
            return true;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const REPARSE_POINT: u32 = 0x400;
            const OFFLINE: u32 = 0x1000;
            const RECALL_ON_OPEN: u32 = 0x0004_0000;
            const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
            metadata.file_attributes()
                & (REPARSE_POINT | OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS)
                != 0
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    fn check_cancel(cancel: &impl Fn() -> bool) -> io::Result<()> {
        if cancel() {
            Err(io::Error::new(io::ErrorKind::Interrupted, "scan cancelled"))
        } else {
            Ok(())
        }
    }

    pub fn count(
        root: &Path,
        cancel: impl Fn() -> bool,
        mut progress: impl FnMut(u64),
    ) -> io::Result<Counts> {
        check_cancel(&cancel)?;
        let mut stack = vec![fs::read_dir(root)?];
        let mut counts = Counts {
            dirs: 1,
            ..Counts::default()
        };
        let mut entries = 0u64;
        while let Some(dir) = stack.last_mut() {
            check_cancel(&cancel)?;
            let Some(entry) = dir.next() else {
                stack.pop();
                continue;
            };
            entries = entries.saturating_add(1);
            if entries.is_multiple_of(1024) {
                progress(entries);
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    counts.enumeration_errors = counts.enumeration_errors.saturating_add(1);
                    continue;
                }
            };
            // DirEntry::metadata is no-follow. Do not open file streams.
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(_) => {
                    counts.metadata_errors = counts.metadata_errors.saturating_add(1);
                    continue;
                }
            };
            if skip(&metadata) {
                counts.skipped = counts.skipped.saturating_add(1);
            } else if metadata.is_dir() {
                check_cancel(&cancel)?;
                match fs::read_dir(entry.path()) {
                    Ok(child) => {
                        counts.dirs = counts.dirs.saturating_add(1);
                        stack.push(child);
                    }
                    Err(_) => {
                        counts.directory_open_errors =
                            counts.directory_open_errors.saturating_add(1);
                    }
                }
            } else if metadata.is_file() {
                counts.files = counts.files.saturating_add(1);
                counts.logical_bytes = counts.logical_bytes.saturating_add(metadata.len());
            } else {
                counts.skipped = counts.skipped.saturating_add(1);
            }
        }
        check_cancel(&cancel)?;
        progress(entries);
        Ok(counts)
    }
}

#[cfg(any(windows, test))]
use fadda_ui::batch_scan::{BatchView, VolumeKey, VolumeState};
#[cfg(any(windows, test))]
use std::fmt::Arguments;

#[cfg(any(windows, test))]
enum Slot {
    Verified(VolumeKey),
    Skip(&'static str),
    Unavailable(String),
}

// Pure per-letter discovery scope. Only a known fixed type may query the GUID.
#[cfg(any(windows, test))]
fn slot_for_drive_type(
    letter: u8,
    raw_type: u32,
    seen: &mut std::collections::BTreeSet<String>,
    query: impl FnOnce() -> std::io::Result<String>,
) -> Slot {
    match raw_type {
        2 | 4 | 5 | 6 => Slot::Skip("not_fixed_local"),
        3 => match query() {
            Ok(guid) if seen.insert(guid.to_ascii_lowercase()) => Slot::Verified(VolumeKey {
                mount: std::path::PathBuf::from(format!("{}:\\", char::from(letter))),
                identity: guid,
            }),
            Ok(_) => Slot::Skip("volume_alias"),
            Err(error) => Slot::Unavailable(error.to_string()),
        },
        // DRIVE_UNKNOWN, DRIVE_NO_ROOT_DIR and unrecognized values do not
        // establish that the enumerated letter is outside fixed-local scope.
        other => Slot::Unavailable(format!("drive_type_unclassified code={other}")),
    }
}

#[cfg(any(windows, test))]
const WALK_BASIS: &str =
    "basis=directory_entry_observations file_counts=names logical_bytes=per_file_name unique_objects=not_measured allocation=not_measured reclaimable=not_measured";

/// Emit the existing terminal receipt after the worker drains. The sinks add
/// exactly one newline per record and preserve stdout/stderr separation.
#[cfg(any(windows, test))]
fn emit_receipt(
    slots: Vec<(u8, Slot)>,
    results: Option<&BatchView<walk::Counts>>,
    was_cancelled: bool,
    mut stdout: impl FnMut(Arguments<'_>),
    mut stderr: impl FnMut(Arguments<'_>),
) -> i32 {
    let mut failed = !slots
        .iter()
        .any(|(_, slot)| matches!(slot, Slot::Verified(_)));
    for (letter, slot) in slots {
        let drive = char::from(letter);
        match slot {
            Slot::Verified(key) => match results.and_then(|view| view.volume(&key)) {
                Some(VolumeState::Complete(counts)) => {
                    let errors = counts.errors();
                    let partial = counts.is_partial();
                    failed |= partial;
                    let status = if partial { "partial" } else { "complete" };
                    stdout(format_args!(
                        "{drive}: status={status} files={} dirs={} logical_bytes={} skipped={} errors={}",
                        counts.files, counts.dirs, counts.logical_bytes, counts.skipped, errors,
                    ));
                    if errors > 0 {
                        stderr(format_args!(
                            "{drive}: inventory_error_detail enumeration={} metadata={} directory_open={}",
                            counts.enumeration_errors,
                            counts.metadata_errors,
                            counts.directory_open_errors,
                        ));
                    }
                }
                Some(VolumeState::Failed(error)) => {
                    failed = true;
                    stdout(format_args!("{drive}: status=unavailable detail={error}"));
                }
                Some(VolumeState::Interrupted) => {
                    stdout(format_args!("{drive}: status=interrupted"))
                }
                Some(VolumeState::NotScanned) => {
                    stdout(format_args!("{drive}: status=not_scanned"))
                }
                _ => {
                    failed = true;
                    stdout(format_args!("{drive}: status=not_scanned"));
                }
            },
            Slot::Skip(reason) => stdout(format_args!("{drive}: status=skipped reason={reason}")),
            Slot::Unavailable(error) => {
                failed = true;
                stdout(format_args!("{drive}: status=unavailable detail={error}"));
            }
        }
    }
    if was_cancelled {
        stdout(format_args!("batch=cancelled"));
        130
    } else if failed {
        stdout(format_args!("batch=incomplete"));
        1
    } else {
        stdout(format_args!("batch=complete"));
        0
    }
}

#[cfg(windows)]
pub(crate) use windows::{fixed_guid, inventory_drive_mask, inventory_stopped, ConsoleGuard};

#[cfg(windows)]
pub(crate) fn run() -> i32 {
    windows::run()
}

#[cfg(windows)]
mod windows {
    use super::{emit_receipt, slot_for_drive_type, walk, Slot, WALK_BASIS};
    use fadda_ui::batch_scan::{
        run_batch, BatchPlan, BatchView, Progress, ScanCancel, ScanEpoch, ScanPhase, Update,
        VolumeKey,
    };
    use std::collections::BTreeSet;
    use std::io;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    const DRIVE_FIXED: u32 = 3;
    static STOP: AtomicBool = AtomicBool::new(false);

    type CtrlHandler = unsafe extern "system" fn(u32) -> i32;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetVolumeNameForVolumeMountPointW(mount: *const u16, volume: *mut u16, len: u32) -> i32;
        fn SetConsoleCtrlHandler(handler: Option<CtrlHandler>, add: i32) -> i32;
    }

    unsafe extern "system" fn on_ctrl(kind: u32) -> i32 {
        if matches!(kind, 0 | 1) {
            // CTRL_C_EVENT and CTRL_BREAK_EVENT
            STOP.store(true, Ordering::Relaxed);
            1
        } else {
            0
        }
    }

    pub(crate) struct ConsoleGuard;
    impl ConsoleGuard {
        pub(crate) fn install() -> io::Result<Self> {
            STOP.store(false, Ordering::Relaxed);
            if unsafe { SetConsoleCtrlHandler(Some(on_ctrl), 1) } == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(Self)
            }
        }
    }
    impl Drop for ConsoleGuard {
        fn drop(&mut self) {
            unsafe {
                SetConsoleCtrlHandler(Some(on_ctrl), 0);
            }
        }
    }

    fn mount_units(letter: u8) -> [u16; 4] {
        [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0]
    }

    fn query_guid(letter: u8) -> io::Result<String> {
        let mount = mount_units(letter);
        let mut buf = [0u16; 64];
        if unsafe {
            GetVolumeNameForVolumeMountPointW(mount.as_ptr(), buf.as_mut_ptr(), buf.len() as u32)
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "unexpected volume GUID");
        let len = buf.iter().position(|&u| u == 0).ok_or_else(invalid)?;
        let guid = String::from_utf16(&buf[..len]).map_err(|_| invalid())?;
        if !super::is_volume_guid_path(&guid) {
            return Err(invalid());
        }
        Ok(guid)
    }

    // Shared discovery/cancellation only. The experimental ENUM CLI does not
    // enter this module's directory-walk runner.
    pub(crate) fn inventory_stopped() -> bool {
        STOP.load(Ordering::Relaxed)
    }

    pub(crate) fn inventory_drive_mask() -> io::Result<u32> {
        let mask = unsafe { GetLogicalDrives() };
        if mask == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(mask)
        }
    }

    pub(crate) fn fixed_guid(letter: u8) -> io::Result<Option<String>> {
        if !letter.is_ascii_uppercase() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid drive letter",
            ));
        }
        if unsafe { GetDriveTypeW(mount_units(letter).as_ptr()) } != DRIVE_FIXED {
            return Ok(None);
        }
        query_guid(letter).map(Some)
    }

    fn discover(mask: u32) -> Vec<(u8, Slot)> {
        let mut seen = BTreeSet::new();
        (b'A'..=b'Z')
            .filter(|&letter| mask & (1 << (letter - b'A')) != 0)
            .map(|letter| {
                let slot = if STOP.load(Ordering::Relaxed) {
                    Slot::Skip("cancelled_before_discovery")
                } else {
                    slot_for_drive_type(
                        letter,
                        unsafe { GetDriveTypeW(mount_units(letter).as_ptr()) },
                        &mut seen,
                        || query_guid(letter),
                    )
                };
                (letter, slot)
            })
            .collect()
    }

    fn scan(
        volume: &VolumeKey,
        cancel: &ScanCancel,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<walk::Counts, String> {
        let letter = *volume
            .mount
            .to_str()
            .and_then(|s| s.as_bytes().first())
            .ok_or_else(|| "invalid drive letter".to_string())?;
        let check = || -> Result<(), String> {
            if unsafe { GetDriveTypeW(mount_units(letter).as_ptr()) } != DRIVE_FIXED {
                return Err("drive is no longer fixed and local".into());
            }
            let current = query_guid(letter).map_err(|e| e.to_string())?;
            if !current.eq_ignore_ascii_case(&volume.identity) {
                return Err("drive now points to a different volume".into());
            }
            Ok(())
        };
        let stop = || {
            if STOP.load(Ordering::Relaxed) {
                cancel.request();
            }
            cancel.is_requested()
        };
        if stop() {
            return Err("scan cancelled".into());
        }
        check()?;
        // Open by GUID, not the drive letter. A remapped letter cannot redirect the walk.
        let mut last_progress = Instant::now();
        let counts = walk::count(Path::new(&volume.identity), stop, |records_seen| {
            if last_progress.elapsed() >= Duration::from_millis(250) {
                last_progress = Instant::now();
                progress(Progress {
                    phase: ScanPhase::Enumerating,
                    records_seen,
                });
            }
        })
        .map_err(|e| e.to_string())?;
        check()?; // Discard the report if the discovered mount changed during the scan.
        Ok(counts)
    }

    pub fn run() -> i32 {
        let _ctrl = match ConsoleGuard::install() {
            Ok(guard) => guard,
            Err(error) => {
                eprintln!("Can't start interruptible scan: {error}");
                return 2;
            }
        };
        let mask = unsafe { GetLogicalDrives() };
        if mask == 0 {
            eprintln!(
                "Can't enumerate drive letters: {}",
                io::Error::last_os_error()
            );
            return 2;
        }
        let slots = discover(mask);
        let volumes: Vec<_> = slots
            .iter()
            .filter_map(|(_, slot)| match slot {
                Slot::Verified(volume) => Some(volume.clone()),
                _ => None,
            })
            .collect();

        println!("mode=metadata_walk scope=fixed_local_drive_letters report=read_only");
        println!("{WALK_BASIS}");
        let mut was_cancelled = STOP.load(Ordering::Relaxed);
        let mut results = None;
        if !volumes.is_empty() {
            let plan = match BatchPlan::new(ScanEpoch(1), volumes) {
                Ok(plan) => plan,
                Err(error) => {
                    eprintln!("Can't plan volume scan: {error:?}");
                    return 2;
                }
            };
            let mut view = BatchView::new(&plan);
            run_batch(&plan, scan, |event| {
                if STOP.load(Ordering::Relaxed) {
                    view.request_cancel();
                }
                let message = match &event.update {
                    Update::Started(volume) => {
                        Some(format!("{} status=scanning", volume.mount.display()))
                    }
                    Update::Progressed(volume, progress) => Some(format!(
                        "{} status=scanning entries_seen={}",
                        volume.mount.display(),
                        progress.records_seen,
                    )),
                    _ => None,
                };
                if view.apply(event) {
                    if let Some(message) = message {
                        eprintln!("{message}");
                    }
                }
            });
            was_cancelled = view.finished() == Some(true);
            results = Some(view);
        }

        emit_receipt(
            slots,
            results.as_ref(),
            was_cancelled,
            |line| println!("{line}"),
            |line| eprintln!("{line}"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::fs;
    use std::io::ErrorKind;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Fixture(PathBuf);
    impl Fixture {
        fn create() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("fadda-all-local-{}-{nonce}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn guid_root_must_be_a_well_formed_volume_mount() {
        assert!(is_volume_guid_path(
            r"\\?\Volume{12345678-9abc-1234-9ABC-123456789abc}\"
        ));
        assert!(!is_volume_guid_path(
            r"\\?\Volume{12345678-9abc-1234-9ABC-xxxxxxxxxxxx}\"
        ));
        assert!(!is_volume_guid_path(r"C:\"));
        assert!(!is_volume_guid_path(r"\\server\share\"));
        assert!(!is_volume_guid_path(
            r"\\?\Volume{12345678-9abc-1234-9ABC-123456789abc}\folder"
        ));
    }

    #[test]
    fn browse_flag_rejects_mixed_modes() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(requested(&args(&["exe", FLAG])), Some(true));
        assert_eq!(requested(&args(&["exe", FLAG, "--delete"])), Some(false));
        assert_eq!(requested(&args(&["exe", "--selftest", FLAG])), Some(false));
        assert_eq!(requested(&args(&["exe", "--delete"])), None);
    }

    #[test]
    fn each_inventory_failure_stage_prevents_a_complete_report() {
        use walk::Counts;

        let ordinary = Counts {
            files: 2,
            dirs: 1,
            logical_bytes: 128,
            ..Counts::default()
        };
        assert_eq!(ordinary.errors(), 0);
        assert!(!ordinary.is_partial());

        for counts in [
            Counts {
                enumeration_errors: 1,
                ..Counts::default()
            },
            Counts {
                metadata_errors: 1,
                ..Counts::default()
            },
            Counts {
                directory_open_errors: 1,
                ..Counts::default()
            },
        ] {
            assert_eq!(counts.errors(), 1);
            assert!(counts.is_partial());
        }

        let intentionally_skipped = Counts {
            skipped: 1,
            ..Counts::default()
        };
        assert_eq!(intentionally_skipped.errors(), 0);
        assert!(intentionally_skipped.is_partial());

        let multiple = Counts {
            enumeration_errors: 2,
            metadata_errors: 3,
            directory_open_errors: 4,
            ..Counts::default()
        };
        assert_eq!(multiple.errors(), 9);
        assert!(multiple.is_partial());
    }

    fn fake_volume(letter: char) -> VolumeKey {
        VolumeKey {
            mount: PathBuf::from(format!("{letter}:\\")),
            identity: format!("fixture-{letter}"),
        }
    }

    fn assert_receipt(
        slots: Vec<(u8, Slot)>,
        results: Option<&BatchView<walk::Counts>>,
        expected_exit: i32,
        expected_lines: &[(&str, &str)],
    ) {
        use std::cell::RefCell;

        let lines = RefCell::new(Vec::new());
        let code = emit_receipt(
            slots,
            results,
            results.is_some_and(|view| view.finished() == Some(true)),
            |line| lines.borrow_mut().push(("stdout", format!("{line}\n"))),
            |line| lines.borrow_mut().push(("stderr", format!("{line}\n"))),
        );
        assert_eq!(code, expected_exit);
        let lines = lines.into_inner();
        let lines: Vec<_> = lines
            .iter()
            .map(|(sink, line)| (*sink, line.as_str()))
            .collect();
        assert_eq!(lines, expected_lines);
    }

    #[test]
    fn predeclared_unclassified_fixed_scope_never_reports_complete() {
        use fadda_ui::batch_scan::{run_batch, BatchPlan, ScanEpoch};
        use std::cell::RefCell;
        use std::collections::BTreeSet;

        let mut false_complete = 0usize;
        let mut unavailable_count = 0usize;
        for raw_type in [0, 1, 7] {
            let mut seen = BTreeSet::new();
            let x = slot_for_drive_type(b'X', 3, &mut seen, || Ok("synthetic-fixed-x".into()));
            let Slot::Verified(key) = &x else {
                panic!("known fixed control refused");
            };
            let y = slot_for_drive_type(b'Y', raw_type, &mut seen, || {
                panic!("unclassified type must not query GUID")
            });
            let plan = BatchPlan::new(ScanEpoch(1), vec![key.clone()]).unwrap();
            let mut results = BatchView::new(&plan);
            run_batch(
                &plan,
                |_, _, _| {
                    Ok(walk::Counts {
                        dirs: 1,
                        ..Default::default()
                    })
                },
                |event| assert!(results.apply(event)),
            );
            let sink = RefCell::new(Vec::new());
            let exit = emit_receipt(
                vec![(b'X', x), (b'Y', y)],
                Some(&results),
                false,
                |line| sink.borrow_mut().push(format!("{line}")),
                |line| sink.borrow_mut().push(format!("{line}")),
            );
            let lines = sink.into_inner();
            assert!(lines.iter().any(
                |l| l == "X: status=complete files=0 dirs=1 logical_bytes=0 skipped=0 errors=0"
            ));
            if lines
                .iter()
                .any(|l| l.starts_with("Y: status=unavailable "))
            {
                unavailable_count += 1;
            }
            if exit == 0 || lines.iter().any(|l| l == "batch=complete") {
                false_complete += 1;
            }
            println!("WALK_DISCOVERY_FROZEN raw={raw_type} exit={exit} receipt={lines:?}");
        }
        println!("WALK_DISCOVERY_ACCEPTANCE unclassified=3 unavailable={unavailable_count} false_complete={false_complete}");
        assert_eq!(
            false_complete, 0,
            "unclassified drive letters cannot certify fixed-local coverage"
        );
        assert_eq!(unavailable_count, 3);
    }

    #[test]
    fn known_exclusions_alias_and_partial_walk_receipts_preserve_observed_scope() {
        use fadda_ui::batch_scan::{run_batch, BatchPlan, ScanEpoch};
        use std::collections::BTreeSet;
        let mut seen = BTreeSet::new();

        for (letter, kind) in [(b'R', 2), (b'S', 4), (b'T', 5), (b'U', 6)] {
            let slot = slot_for_drive_type(letter, kind, &mut seen, || {
                panic!("known excluded drive must not query GUID")
            });
            assert!(matches!(slot, Slot::Skip("not_fixed_local")));
        }
        assert!(seen.is_empty());
        let x = slot_for_drive_type(b'X', 3, &mut seen, || Ok("fixture-X".into()));
        let a = slot_for_drive_type(b'A', 3, &mut seen, || Ok("FIXTURE-x".into()));
        assert!(matches!(&a, Slot::Skip("volume_alias")));
        assert_eq!(seen.len(), 1);
        let r = slot_for_drive_type(b'R', 4, &mut seen, || panic!("remote volume not opened"));
        let Slot::Verified(x_key) = &x else {
            panic!("expected fixed X");
        };
        let plan = BatchPlan::new(ScanEpoch(7), vec![x_key.clone()]).unwrap();
        let mut view = BatchView::new(&plan);
        run_batch(
            &plan,
            |_, _, _| {
                Ok(walk::Counts {
                    dirs: 1,
                    ..Default::default()
                })
            },
            |event| assert!(view.apply(event)),
        );
        assert_receipt(
            vec![(b'X', x), (b'A', a), (b'R', r)],
            Some(&view),
            0,
            &[
                (
                    "stdout",
                    "X: status=complete files=0 dirs=1 logical_bytes=0 skipped=0 errors=0\n",
                ),
                ("stdout", "A: status=skipped reason=volume_alias\n"),
                ("stdout", "R: status=skipped reason=not_fixed_local\n"),
                ("stdout", "batch=complete\n"),
            ],
        );

        let mut seen = BTreeSet::new();
        let x = slot_for_drive_type(b'X', 3, &mut seen, || Ok("fixture-X".into()));
        let a = slot_for_drive_type(b'A', 3, &mut seen, || Ok("FIXTURE-x".into()));
        let y = slot_for_drive_type(b'Y', 3, &mut seen, || Ok("fixture-Y".into()));
        let z = slot_for_drive_type(b'Z', 3, &mut seen, || Ok("fixture-Z".into()));
        let n = slot_for_drive_type(b'N', 0, &mut seen, || {
            panic!("unknown scope must not query GUID")
        });
        let r = slot_for_drive_type(b'R', 4, &mut seen, || {
            panic!("remote excluded before GUID query")
        });
        let e = slot_for_drive_type(b'E', 3, &mut seen, || {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "synthetic volume identity denied",
            ))
        });
        let slots = vec![
            (b'X', x),
            (b'A', a),
            (b'Y', y),
            (b'Z', z),
            (b'N', n),
            (b'R', r),
            (b'E', e),
        ];
        let plan = BatchPlan::new(
            ScanEpoch(8),
            slots
                .iter()
                .filter_map(|(_, slot)| match slot {
                    Slot::Verified(key) => Some(key.clone()),
                    _ => None,
                })
                .collect(),
        )
        .unwrap();
        let mut view = BatchView::new(&plan);
        run_batch(
            &plan,
            |key, _, _| {
                let counts = match key.identity.as_str() {
                    "fixture-X" => walk::Counts {
                        dirs: 1,
                        ..Default::default()
                    },
                    "fixture-Y" => walk::Counts {
                        dirs: 1,
                        directory_open_errors: 1,
                        ..Default::default()
                    },
                    "fixture-Z" => walk::Counts {
                        files: 2,
                        dirs: 1,
                        logical_bytes: 128,
                        skipped: 1,
                        ..Default::default()
                    },
                    _ => panic!("unexpected scan target"),
                };
                Ok(counts)
            },
            |event| assert!(view.apply(event)),
        );
        assert_receipt(
            slots,
            Some(&view),
            1,
            &[
                (
                    "stdout",
                    "X: status=complete files=0 dirs=1 logical_bytes=0 skipped=0 errors=0\n",
                ),
                ("stdout", "A: status=skipped reason=volume_alias\n"),
                (
                    "stdout",
                    "Y: status=partial files=0 dirs=1 logical_bytes=0 skipped=0 errors=1\n",
                ),
                (
                    "stderr",
                    "Y: inventory_error_detail enumeration=0 metadata=0 directory_open=1\n",
                ),
                (
                    "stdout",
                    "Z: status=partial files=2 dirs=1 logical_bytes=128 skipped=1 errors=0\n",
                ),
                (
                    "stdout",
                    "N: status=unavailable detail=drive_type_unclassified code=0\n",
                ),
                ("stdout", "R: status=skipped reason=not_fixed_local\n"),
                (
                    "stdout",
                    "E: status=unavailable detail=synthetic volume identity denied\n",
                ),
                ("stdout", "batch=incomplete\n"),
            ],
        );
        for label in [
            "basis=directory_entry_observations",
            "file_counts=names",
            "logical_bytes=per_file_name",
            "unique_objects=not_measured",
            "allocation=not_measured",
            "reclaimable=not_measured",
        ] {
            assert!(WALK_BASIS.contains(label));
        }
        println!("WALK_MIXED_CONTROL complete_empty_dirs=1 denied_subtree_partial=true reparse_skip_partial=true alias_excluded_once=true remote_no_probe=true unclassified_unavailable=true fixed_identity_error_unavailable=true complete_control_exit=0 mixed_exit=1 per_name_logical=true reclaimable_measured=false");
    }

    #[test]
    fn mixed_receipt_keeps_complete_volume_and_reports_partial_sibling() {
        use fadda_ui::batch_scan::{run_batch, BatchPlan, ScanEpoch};

        let (x, y) = (fake_volume('X'), fake_volume('Y'));
        let plan = BatchPlan::new(ScanEpoch(1), vec![x.clone(), y.clone()]).unwrap();
        let mut results = BatchView::new(&plan);
        run_batch(
            &plan,
            |key, _, _| {
                Ok(walk::Counts {
                    files: 2,
                    dirs: 1,
                    logical_bytes: 128,
                    directory_open_errors: if *key == y { 1 } else { 0 },
                    ..Default::default()
                })
            },
            |event| assert!(results.apply(event)),
        );
        assert_eq!(results.finished(), Some(false));
        assert_receipt(
            vec![(b'X', Slot::Verified(x)), (b'Y', Slot::Verified(y))],
            Some(&results),
            1,
            &[
                (
                    "stdout",
                    "X: status=complete files=2 dirs=1 logical_bytes=128 skipped=0 errors=0\n",
                ),
                (
                    "stdout",
                    "Y: status=partial files=2 dirs=1 logical_bytes=128 skipped=0 errors=1\n",
                ),
                (
                    "stderr",
                    "Y: inventory_error_detail enumeration=0 metadata=0 directory_open=1\n",
                ),
                ("stdout", "batch=incomplete\n"),
            ],
        );
    }

    #[test]
    fn two_scope_receipt_requires_matching_bindings_and_single_terminal() {
        use fadda_ui::batch_scan::{BatchPlan, ScanEpoch, ScanEvent, Update};
        use std::sync::Arc;

        let (x, y) = (fake_volume('X'), fake_volume('Y'));
        let wrong_y = VolumeKey {
            mount: y.mount.clone(),
            identity: x.identity.clone(),
        };
        let epoch = ScanEpoch(4);
        let plan = BatchPlan::new(epoch, vec![x.clone(), y.clone()]).unwrap();
        let mut results = BatchView::new(&plan);
        let mut apply = |update| results.apply(ScanEvent { epoch, update });
        let counts = |files, logical_bytes| {
            Arc::new(walk::Counts {
                files,
                dirs: 1,
                logical_bytes,
                ..Default::default()
            })
        };
        let finished = || Update::Finished { cancelled: false };

        assert!(apply(Update::Started(x.clone())));
        assert!(apply(Update::Completed(x.clone(), counts(5, 43_008))));
        assert!(apply(Update::Started(y.clone())));
        // Y's mount with X's identity must not satisfy Y's pending result.
        assert!(!apply(Update::Completed(wrong_y, counts(8, 151_552))));
        // A repeat terminal must not replace X, even while Y is active.
        assert!(!apply(Update::Completed(x.clone(), counts(8, 151_552))));
        assert!(!apply(finished()));
        assert!(apply(Update::Completed(y.clone(), counts(8, 151_552))));
        assert!(apply(finished()));
        assert!(!apply(finished()));

        assert_eq!(results.finished(), Some(false));
        assert_receipt(
            vec![(b'X', Slot::Verified(x)), (b'Y', Slot::Verified(y))],
            Some(&results),
            0,
            &[
                (
                    "stdout",
                    "X: status=complete files=5 dirs=1 logical_bytes=43008 skipped=0 errors=0\n",
                ),
                (
                    "stdout",
                    "Y: status=complete files=8 dirs=1 logical_bytes=151552 skipped=0 errors=0\n",
                ),
                ("stdout", "batch=complete\n"),
            ],
        );
    }

    #[test]
    fn receipt_keeps_skips_and_missing_rows_distinct_from_success() {
        use fadda_ui::batch_scan::{run_batch, BatchPlan, ScanEpoch};

        let x = fake_volume('X');
        let skip = || (b'R', Slot::Skip("not_fixed_local"));
        let discovery_failure = || (b'S', Slot::Unavailable("fixture discovery failed".into()));
        let skipped = ("stdout", "R: status=skipped reason=not_fixed_local\n");
        let unavailable = (
            "stdout",
            "S: status=unavailable detail=fixture discovery failed\n",
        );
        let incomplete = ("stdout", "batch=incomplete\n");
        assert_receipt(vec![skip()], None, 1, &[skipped, incomplete]);
        assert_receipt(
            vec![discovery_failure(), (b'X', Slot::Verified(x.clone()))],
            None,
            1,
            &[
                unavailable,
                ("stdout", "X: status=not_scanned\n"),
                incomplete,
            ],
        );

        let plan = BatchPlan::new(ScanEpoch(2), vec![x.clone()]).unwrap();
        let mut results = BatchView::new(&plan);
        run_batch(
            &plan,
            |_, _, _| Ok(walk::Counts::default()),
            |ev| assert!(results.apply(ev)),
        );
        assert_receipt(
            vec![skip(), (b'X', Slot::Verified(x))],
            Some(&results),
            0,
            &[
                skipped,
                (
                    "stdout",
                    "X: status=complete files=0 dirs=0 logical_bytes=0 skipped=0 errors=0\n",
                ),
                ("stdout", "batch=complete\n"),
            ],
        );
    }

    #[test]
    fn cancelled_receipt_keeps_worker_failure_interruption_and_waiting_rows() {
        use fadda_ui::batch_scan::{BatchPlan, ScanEpoch, ScanEvent, Update};

        let (x, y, z) = (fake_volume('X'), fake_volume('Y'), fake_volume('Z'));
        let epoch = ScanEpoch(3);
        let plan = BatchPlan::new(epoch, vec![x.clone(), y.clone(), z.clone()]).unwrap();
        let mut results = BatchView::<walk::Counts>::new(&plan);
        for update in [
            Update::Started(x.clone()),
            Update::Failed(x.clone(), "fixture worker failed".into()),
            Update::Started(y.clone()),
            Update::Finished { cancelled: true },
        ] {
            assert!(results.apply(ScanEvent { epoch, update }));
        }
        assert_receipt(
            vec![
                (b'X', Slot::Verified(x)),
                (b'Y', Slot::Verified(y)),
                (b'Z', Slot::Verified(z)),
            ],
            Some(&results),
            130,
            &[
                (
                    "stdout",
                    "X: status=unavailable detail=fixture worker failed\n",
                ),
                ("stdout", "Y: status=interrupted\n"),
                ("stdout", "Z: status=not_scanned\n"),
                ("stdout", "batch=cancelled\n"),
            ],
        );
    }

    #[test]
    fn cancelled_receipt_keeps_completed_counts_and_rejects_late_counts() {
        use fadda_ui::batch_scan::{BatchPlan, ScanEpoch, ScanEvent, Update};
        use std::sync::Arc;

        let (x, y, z) = (fake_volume('X'), fake_volume('Y'), fake_volume('Z'));
        let epoch = ScanEpoch(5);
        let plan = BatchPlan::new(epoch, vec![x.clone(), y.clone(), z.clone()]).unwrap();
        let mut results = BatchView::new(&plan);
        let event = |update| ScanEvent { epoch, update };
        let counts = |files, logical_bytes| {
            Arc::new(walk::Counts {
                files,
                dirs: 1,
                logical_bytes,
                ..Default::default()
            })
        };

        assert!(results.apply(event(Update::Started(x.clone()))));
        assert!(results.apply(event(Update::Completed(x.clone(), counts(5, 43_008)))));
        assert!(results.apply(event(Update::Started(y.clone()))));
        results.request_cancel();
        assert!(!results.apply(event(Update::Completed(y.clone(), counts(99, 999_999)))));
        assert_eq!(results.finished(), None);
        assert!(results.apply(event(Update::Finished { cancelled: false })));
        assert_eq!(results.finished(), Some(true));

        assert_receipt(
            vec![
                (b'X', Slot::Verified(x)),
                (b'Y', Slot::Verified(y)),
                (b'Z', Slot::Verified(z)),
            ],
            Some(&results),
            130,
            &[
                (
                    "stdout",
                    "X: status=complete files=5 dirs=1 logical_bytes=43008 skipped=0 errors=0\n",
                ),
                ("stdout", "Y: status=interrupted\n"),
                ("stdout", "Z: status=not_scanned\n"),
                ("stdout", "batch=cancelled\n"),
            ],
        );
    }

    #[test]
    fn count_in_memory_and_cancel_without_a_partial_report() {
        let fixture = Fixture::create();
        let nested = fixture.0.join("nested");
        fs::create_dir(&nested).unwrap();
        let file = nested.join("before.txt");
        fs::write(&file, b"hello").unwrap();
        let counts = walk::count(&fixture.0, || false, |_| {}).unwrap();
        assert_eq!((counts.files, counts.dirs, counts.logical_bytes), (1, 2, 5));
        assert!(!counts.is_partial());
        assert_eq!(fs::read(&file).unwrap().as_slice(), b"hello");

        let checks = Cell::new(0);
        let error = walk::count(
            &fixture.0,
            || {
                checks.set(checks.get() + 1);
                checks.get() >= 3
            },
            |_| {},
        )
        .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Interrupted);
        assert_eq!(fs::read(&file).unwrap().as_slice(), b"hello");
    }

    #[cfg(unix)]
    #[test]
    fn no_follow_does_not_count_a_linked_directory() {
        let fixture = Fixture::create();
        let separate = Fixture::create();
        fs::write(separate.0.join("outside.txt"), b"outside").unwrap();
        std::os::unix::fs::symlink(&separate.0, fixture.0.join("linked-dir")).unwrap();
        let counts = walk::count(&fixture.0, || false, |_| {}).unwrap();
        assert_eq!((counts.files, counts.dirs, counts.skipped), (0, 1, 1));
    }
}
