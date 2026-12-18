//! Opt-in experimental NTFS identity/name enumeration.
//! Never starts Engine, walks the filesystem, upgrades privileges, or writes a cache.

const FLAG: &str = "--analyze-all-local-fast";
pub(crate) const USAGE: &str =
    "Usage: fadda --analyze-all-local-fast (experimental Windows NTFS identity/name coverage only)";

pub(crate) fn requested(args: &[String]) -> Option<bool> {
    args.iter()
        .skip(1)
        .any(|arg| arg == FLAG)
        .then(|| args.len() == 2 && args[1] == FLAG)
}

#[cfg(not(windows))]
pub(crate) fn run() -> i32 {
    eprintln!("{USAGE}");
    2
}

#[cfg(any(windows, test))]
mod report {
    use fadda_usn::enum_baseline::{Unavailable, MODE_LABEL};

    #[derive(Debug, PartialEq, Eq)]
    pub enum Outcome {
        Complete { identity_name_rows: usize },
        Unavailable(Unavailable),
        Interrupted,
    }

    /// A row count is only supplied by the enumeration library after authoritative EOF.
    /// Re-check the caller's mount before showing it, and never expose it after a cancel.
    pub fn finish(
        result: Result<usize, Unavailable>,
        identity_current: impl FnOnce() -> bool,
        cancelled: impl Fn() -> bool,
    ) -> Outcome {
        if cancelled() || matches!(result, Err(Unavailable::Cancelled)) {
            return Outcome::Interrupted;
        }
        let rows = match result {
            Ok(rows) => rows,
            Err(reason) => return Outcome::Unavailable(reason),
        };
        let identity_current = identity_current();
        if cancelled() {
            Outcome::Interrupted
        } else if !identity_current {
            Outcome::Unavailable(Unavailable::IdentityChanged)
        } else if rows == 0 {
            Outcome::Unavailable(Unavailable::Empty)
        } else {
            Outcome::Complete {
                identity_name_rows: rows,
            }
        }
    }

    pub fn line(letter: u8, outcome: &Outcome) -> String {
        let drive = char::from(letter);
        match outcome {
            Outcome::Complete { identity_name_rows } => format!(
                "{drive}: mode={MODE_LABEL} status=complete coverage=identity_names end=authoritative_eof \
                 identity_name_rows={identity_name_rows} logical_bytes=unavailable allocated_bytes=unavailable"
            ),
            Outcome::Unavailable(reason) => format!(
                "{drive}: mode={MODE_LABEL} status=unavailable coverage=unavailable reason={reason:?} \
                 logical_bytes=unavailable allocated_bytes=unavailable fallback=manual_metadata_walk"
            ),
            Outcome::Interrupted => format!(
                "{drive}: mode={MODE_LABEL} status=interrupted coverage=unavailable \
                 logical_bytes=unavailable allocated_bytes=unavailable"
            ),
        }
    }
}

#[cfg(windows)]
pub(crate) fn run() -> i32 {
    windows::run()
}

#[cfg(windows)]
mod windows {
    use super::report::{self, Outcome};
    use crate::analyze_all_local::{
        fixed_guid, inventory_drive_mask, inventory_stopped, ConsoleGuard,
    };
    use fadda_usn::enum_baseline::{enumerate_ntfs, Limits, SelectedVolume, MODE_LABEL};
    use std::collections::BTreeSet;
    use std::io;
    use std::ptr::null_mut;
    use std::time::Instant;

    #[link(name = "kernel32")]
    extern "system" {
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

    fn serial_for_guid(guid: &str) -> io::Result<u32> {
        let root: Vec<u16> = guid.encode_utf16().chain(Some(0)).collect();
        let mut serial = 0u32;
        let ok = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                null_mut(),
                0,
                &mut serial,
                null_mut(),
                null_mut(),
                null_mut(),
                0,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(serial)
    }

    fn current(selection: &SelectedVolume) -> bool {
        fixed_guid(selection.drive_letter())
            .ok()
            .flatten()
            .is_some_and(|guid| {
                guid.eq_ignore_ascii_case(selection.guid_root())
                    && serial_for_guid(&guid)
                        .is_ok_and(|serial| serial == selection.expected_serial())
            })
    }

    // No user paths and no file content: reason strings below contain only stage/code.
    fn unavailable(letter: u8, stage: &str, error: &io::Error) {
        println!(
            "{}: mode={MODE_LABEL} status=unavailable coverage=unavailable stage={stage} \
             win32={} logical_bytes=unavailable allocated_bytes=unavailable fallback=manual_metadata_walk",
            char::from(letter), error.raw_os_error().unwrap_or(0),
        );
    }

    pub fn run() -> i32 {
        let _guard = match ConsoleGuard::install() {
            Ok(guard) => guard,
            Err(error) => {
                eprintln!("Can't start interruptible enumeration: {error}");
                return 2;
            }
        };
        let mask = match inventory_drive_mask() {
            Ok(mask) => mask,
            Err(error) => {
                eprintln!("Can't enumerate drive letters: {error}");
                return 2;
            }
        };
        let limits = Limits::default();
        println!(
            "mode={MODE_LABEL} report=experimental_read_only scope=fixed_local_ntfs_drive_letters \
             snapshot=false recommendations=unavailable reclaimable_bytes=unavailable \
             logical_bytes=unavailable allocated_bytes=unavailable \
             max_records_per_volume={} max_calls_per_volume={} max_wire_bytes_per_volume={} \
             automatic_fallback=false fallback_command=\"fadda --analyze-all-local\"",
            limits.max_records, limits.max_calls, limits.max_bytes,
        );

        let mut completed = 0usize;
        let mut failed = false;
        let mut interrupted = false;
        let mut reported = BTreeSet::new();
        for letter in (b'A'..=b'Z').filter(|&letter| mask & (1 << (letter - b'A')) != 0) {
            let drive = char::from(letter);
            if interrupted || inventory_stopped() {
                interrupted = true;
                println!("{drive}: mode={MODE_LABEL} status=not_scanned coverage=unavailable reason=cancelled");
                continue;
            }
            let guid = match fixed_guid(letter) {
                Ok(Some(guid)) => guid,
                Ok(None) => {
                    println!("{drive}: mode={MODE_LABEL} status=skipped coverage=unavailable reason=not_fixed_local");
                    continue;
                }
                Err(error) => {
                    unavailable(letter, "mount_guid", &error);
                    failed = true;
                    continue;
                }
            };
            if inventory_stopped() {
                interrupted = true;
                println!("{}", report::line(letter, &Outcome::Interrupted));
                continue;
            }
            let serial = match serial_for_guid(&guid) {
                Ok(serial) => serial,
                Err(error) => {
                    unavailable(letter, "volume_serial", &error);
                    failed = true;
                    continue;
                }
            };
            let candidate = format!("{drive}:\\");
            let selection = match SelectedVolume::new(&candidate, &guid, serial) {
                Ok(selection) => selection,
                Err(reason) => {
                    println!("{}", report::line(letter, &Outcome::Unavailable(reason)));
                    failed = true;
                    continue;
                }
            };
            let identity = (guid.to_ascii_lowercase(), serial);
            if reported.contains(&identity) {
                println!("{drive}: mode={MODE_LABEL} status=skipped coverage=unavailable reason=already_reported_volume");
                continue;
            }

            // The library checks NTFS, both mount bindings, and the expected serial
            // before and after enumeration. A stop suppresses even a returned count.
            eprintln!("{drive}: mode={MODE_LABEL} status=enumerating_identity_names");
            let started = Instant::now();
            let result = enumerate_ntfs(&selection, limits, inventory_stopped)
                .map(|inventory| inventory.records().len());
            let outcome = report::finish(result, || current(&selection), inventory_stopped);
            println!(
                "{} elapsed_ms={}",
                report::line(letter, &outcome),
                started.elapsed().as_millis()
            );
            match outcome {
                Outcome::Complete { .. } => {
                    // A DOS alias rejected by the library must not suppress a real mount later.
                    reported.insert(identity);
                    completed += 1;
                }
                Outcome::Interrupted => {
                    interrupted = true;
                }
                Outcome::Unavailable(_) => failed = true,
            }
        }
        if interrupted || inventory_stopped() {
            println!("batch=cancelled verified_volume_reports={completed}");
            130
        } else if failed || completed == 0 {
            println!("batch=incomplete verified_volume_reports={completed} fallback=manual_metadata_walk");
            1
        } else {
            println!("batch=complete_identity_names_only verified_volume_reports={completed}");
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::report::{self, Outcome};
    use super::*;
    use fadda_usn::enum_baseline::{NativeProblem, NativeStage, Unavailable};
    use std::cell::Cell;

    #[test]
    fn explicit_fast_flag_does_not_accept_walk_or_destructive_modes() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(requested(&args(&["exe", FLAG])), Some(true));
        assert_eq!(
            requested(&args(&["exe", FLAG, "--analyze-all-local"])),
            Some(false)
        );
        assert_eq!(requested(&args(&["exe", "--delete", FLAG])), Some(false));
        assert_eq!(requested(&args(&["exe", "--analyze-all-local"])), None);
    }

    #[test]
    fn report_shows_coverage_but_never_claims_logical_byte_accounting() {
        let result = report::finish(Ok(12), || true, || false);
        let line = report::line(b'G', &result);
        assert!(line.contains("status=complete") && line.contains("identity_name_rows=12"));
        assert!(line.contains("end=authoritative_eof"));
        assert!(line.contains("logical_bytes=unavailable"));
        assert!(line.contains("allocated_bytes=unavailable"));
    }

    #[test]
    fn stale_identity_or_cancellation_drops_the_success_count() {
        let stale = report::finish(Ok(91), || false, || false);
        assert_eq!(stale, Outcome::Unavailable(Unavailable::IdentityChanged));
        assert!(!report::line(b'G', &stale).contains("identity_name_rows"));
        let cancel = Cell::new(false);
        let late = report::finish(
            Ok(91),
            || {
                cancel.set(true);
                true
            },
            || cancel.get(),
        );
        assert_eq!(late, Outcome::Interrupted);
        assert!(!report::line(b'G', &late).contains("identity_name_rows"));
    }

    #[test]
    fn budget_limit_cannot_publish_a_partial_count() {
        let budget = report::finish(Err(Unavailable::Budget), || false, || false);
        let line = report::line(b'C', &budget);
        assert!(line.contains("status=unavailable") && line.contains("reason=Budget"));
        assert!(!line.contains("identity_name_rows"));
    }

    #[test]
    fn permission_failure_is_unavailable_with_manual_fallback_only() {
        let rejected = Unavailable::Native {
            stage: NativeStage::OpenVolume,
            reason: NativeProblem::PermissionDenied,
            code: 5,
        };
        let result = report::finish(Err(rejected), || panic!("no post-check on error"), || false);
        let line = report::line(b'G', &result);
        assert!(line.contains("status=unavailable") && line.contains("PermissionDenied"));
        assert!(line.contains("fallback=manual_metadata_walk"));
        assert!(!line.contains("identity_name_rows"));
    }
}
