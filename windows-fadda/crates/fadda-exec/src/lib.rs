//! Safe Executor + 30-day Quarantine (non-C:) + Observed Volume Free-Space Change.
//! - SAFE deletion accepts ONLY `ProvenSafeToken` and re-runs Guard + Rebuild Proof right before delete.
//! - When C: free space < critical_free_mb (e.g. 512 MB), SAFE temp/cache items bypass quarantine
//!   so space is actually freed immediately (Owner Decision 5).
//! - REVIEW items always move to non-C: 30-day quarantine with manifest and byte-identical Undo.

use fadda_core::{storage::write_guard, AuditLog, StorageRoot};
use fadda_guard::HardGuard;
use fadda_proof::{ProvenSafeToken, RebuildProof};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct DeleteReport {
    pub dry_run: bool,
    pub deleted_items: usize,
    pub skipped_items: usize,
    pub estimated_bytes: u64,
    pub volume_free_before: Option<u64>,
    pub volume_free_after: Option<u64>,
    pub bypassed_quarantine_low_disk: bool,
    pub skipped_reasons: Vec<(PathBuf, String)>,
}

impl DeleteReport {
    /// Signed change in space available to the caller on the sampled volume.
    /// Not uniquely attributable to this operation; absent for dry runs or failed probes.
    pub fn observed_free_space_change_bytes(&self) -> Option<i128> {
        if self.dry_run {
            return None;
        }
        Some(i128::from(self.volume_free_after?) - i128::from(self.volume_free_before?))
    }
}

pub struct SafeExecutor {
    storage: StorageRoot,
    audit: AuditLog,
    critical_free_bytes: u64,
}

impl SafeExecutor {
    pub fn new(storage: StorageRoot, critical_free_mb: u64) -> Self {
        let audit = AuditLog::new(storage.audit_log_path());
        Self {
            storage,
            audit,
            critical_free_bytes: critical_free_mb * 1024 * 1024,
        }
    }

    /// Execute SAFE deletions. Accepts ONLY `ProvenSafeToken` minted by `fadda-proof`.
    pub fn execute_safe(
        &self,
        tokens: &[ProvenSafeToken],
        target_volume: &Path,
        dry_run: bool,
    ) -> DeleteReport {
        self.execute_safe_with_policy(tokens, target_volume, dry_run, true)
    }

    /// Quarantine only the supplied, proven SAFE items. Never bypass quarantine
    /// for low free space. This preserves the normal Guard/Proof recheck.
    pub fn execute_safe_quarantine_only(
        &self,
        tokens: &[ProvenSafeToken],
        target_volume: &Path,
    ) -> DeleteReport {
        self.execute_safe_with_policy(tokens, target_volume, false, false)
    }

    fn execute_safe_with_policy(
        &self,
        tokens: &[ProvenSafeToken],
        target_volume: &Path,
        dry_run: bool,
        allow_quarantine_bypass: bool,
    ) -> DeleteReport {
        let free_before = probe_volume_free_bytes(target_volume);
        let low_disk = allow_quarantine_bypass
            && free_before.is_some_and(|free| free > 0 && free < self.critical_free_bytes);
        let mut rep = DeleteReport {
            dry_run,
            deleted_items: 0,
            skipped_items: 0,
            estimated_bytes: 0,
            volume_free_before: free_before,
            volume_free_after: None,
            bypassed_quarantine_low_disk: low_disk,
            skipped_reasons: Vec::new(),
        };

        for tok in tokens {
            let p = tok.path();
            // Rebuild Proof + Guard Run #2 (right before deletion!)
            if !RebuildProof::reverify_at_delete(tok) {
                rep.skipped_items += 1;
                rep.skipped_reasons.push((
                    p.to_path_buf(),
                    "Failed second Guard/Proof check at delete time".into(),
                ));
                let _ = self.audit.record(
                    "delete_skip",
                    &p.to_string_lossy(),
                    "SKIP",
                    "reverify_failed",
                );
                continue;
            }
            if !p.exists() {
                continue;
            }
            let sz = dir_or_file_size(p);
            if dry_run {
                rep.deleted_items += 1;
                rep.estimated_bytes += sz;
                let _ =
                    self.audit
                        .record("dry_run_safe", &p.to_string_lossy(), "SAFE", tok.rule_id());
                continue;
            }

            // Owner Decision 5: when disk is critically full, delete SAFE temp/cache directly;
            // otherwise quarantine on non-C: for 30-day one-click Undo.
            let res = if low_disk && tok.is_temp_or_cache() {
                delete_tree_safe(p)
            } else {
                self.quarantine_move(p)
            };

            match res {
                Ok(()) => {
                    rep.deleted_items += 1;
                    rep.estimated_bytes += sz;
                    let _ = self.audit.record(
                        "delete_safe",
                        &p.to_string_lossy(),
                        "DELETED",
                        tok.rule_id(),
                    );
                }
                Err(e) => {
                    rep.skipped_items += 1;
                    rep.skipped_reasons.push((p.to_path_buf(), e.to_string()));
                    let _ = self.audit.record(
                        "delete_err",
                        &p.to_string_lossy(),
                        "SKIP",
                        &e.to_string(),
                    );
                }
            }
        }

        if !dry_run {
            rep.volume_free_after = probe_volume_free_bytes(target_volume);
        }
        rep
    }

    /// Safely move user-confirmed smart/review files or folders into non-C: quarantine.
    /// NEVER bypasses quarantine and NEVER allows HardGuard-protected paths.
    pub fn quarantine_selected_paths(
        &self,
        paths: &[PathBuf],
        target_volume: &Path,
    ) -> DeleteReport {
        let free_before = probe_volume_free_bytes(target_volume);
        let mut rep = DeleteReport {
            dry_run: false,
            deleted_items: 0,
            skipped_items: 0,
            estimated_bytes: 0,
            volume_free_before: free_before,
            volume_free_after: None,
            bypassed_quarantine_low_disk: false,
            skipped_reasons: Vec::new(),
        };

        for p in paths {
            if !HardGuard::check(p).is_allowed() {
                rep.skipped_items += 1;
                rep.skipped_reasons
                    .push((p.clone(), "محمي بواسطة HardGuard — لا يمكن حذفه".into()));
                let _ = self.audit.record(
                    "smart_quarantine_skip",
                    &p.to_string_lossy(),
                    "BLOCKED",
                    "hardguard",
                );
                continue;
            }
            if !p.exists() {
                continue;
            }
            let sz = dir_or_file_size(p);
            match self.quarantine_move(p) {
                Ok(()) => {
                    rep.deleted_items += 1;
                    rep.estimated_bytes = rep.estimated_bytes.saturating_add(sz);
                    let _ = self.audit.record(
                        "smart_quarantine",
                        &p.to_string_lossy(),
                        "QUARANTINED",
                        "user_confirmed_smart",
                    );
                }
                Err(e) => {
                    rep.skipped_items += 1;
                    rep.skipped_reasons.push((p.clone(), e.to_string()));
                    let _ = self.audit.record(
                        "smart_quarantine_err",
                        &p.to_string_lossy(),
                        "SKIP",
                        &e.to_string(),
                    );
                }
            }
        }

        rep.volume_free_after = probe_volume_free_bytes(target_volume);
        rep
    }

    /// Move an item to verified G: quarantine with a manifest for byte-identical one-click Undo.
    pub fn quarantine_move(&self, src: &Path) -> io::Result<()> {
        with_quarantine_payload_leaf(src, |fname| self.quarantine_move_admitted(src, fname))
    }

    fn quarantine_move_admitted(&self, src: &Path, fname: &str) -> io::Result<()> {
        if !HardGuard::check(src).is_allowed() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Guard blocked quarantine move",
            ));
        }
        let qroot = self.storage.quarantine_dir();
        write_guard::create_dirs(&qroot)?;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let slot = qroot.join(format!("q_{ts}"));
        write_guard::create_dirs(&slot)?;
        let dst = slot.join(fname);

        copy_recursive(src, &dst)?;
        write_guard::write_atomic_replace(
            &slot.join("origin.txt"),
            src.to_string_lossy().as_bytes(),
        )?;
        delete_tree_safe(src)?;
        Ok(())
    }

    /// Returns true if at least one quarantine slot contains a restorable payload.
    pub fn has_quarantine_slots(&self) -> bool {
        let qroot = self.storage.quarantine_dir();
        let Ok(entries) = fs::read_dir(&qroot) else {
            return false;
        };
        entries
            .flatten()
            .any(|ent| matches!(quarantine_payload(&ent.path()), Ok(Some(_))))
    }

    /// Restore quarantined payloads without replacing an existing file or directory.
    /// Conflicts and missing parents leave the payload in quarantine.
    pub fn restore_latest_quarantine(&self) -> io::Result<usize> {
        let qroot = self.storage.quarantine_dir();
        if !qroot.exists() {
            return Ok(0);
        }
        let mut restored = 0usize;
        for entry in fs::read_dir(&qroot)? {
            let slot = entry?.path();
            let Some(payload) = quarantine_payload(&slot)? else {
                continue;
            };
            let orig = PathBuf::from(fs::read_to_string(slot.join("origin.txt"))?);
            if payload.file_name() != orig.file_name()
                || !HardGuard::check_path_rules(&orig).is_allowed()
            {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Undo origin is invalid or protected; payload retained",
                ));
            }
            write_guard::rename_no_replace(&payload, &orig).map_err(|err| {
                io::Error::new(
                    err.kind(),
                    format!("Cannot restore to original path; payload retained: {err}"),
                )
            })?;
            restored += 1;
            // Leave the manifest-only slot to normal retention. Do not recursively
            // remove a path where another entry could have appeared meanwhile.
        }
        Ok(restored)
    }

    /// Purge quarantine slots older than `max_age_days` so G: storage never grows unbounded.
    pub fn purge_expired_quarantine(&self, max_age_days: u32) -> io::Result<usize> {
        let qroot = self.storage.quarantine_dir();
        if !qroot.exists() {
            return Ok(0);
        }
        let max_age = Duration::from_secs((max_age_days as u64) * 86_400);
        let now = SystemTime::now();
        let mut purged = 0usize;
        for ent in fs::read_dir(&qroot)?.flatten() {
            let slot = ent.path();
            if let Ok(meta) = fs::metadata(&slot) {
                if let Ok(modified) = meta.modified() {
                    if let Ok(age) = now.duration_since(modified) {
                        if age > max_age && write_guard::remove_tree_guarded(&slot).is_ok() {
                            purged += 1;
                        }
                    }
                }
            }
        }
        Ok(purged)
    }
}

/// Pure admission before any quarantine I/O. Preserve the supplied leaf spelling;
/// a payload must not occupy the manifest's reserved ASCII name.
fn quarantine_payload_leaf(src: &Path) -> io::Result<&str> {
    fn refused() -> io::Error {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Reserved or non-exact quarantine payload name; source retained",
        )
    }

    let supplied = src.as_os_str().to_str().ok_or_else(refused)?;
    let leaf = supplied.rsplit(['\\', '/']).next().ok_or_else(refused)?;
    if leaf.is_empty() || leaf.ends_with(['.', ' ']) || leaf.eq_ignore_ascii_case("origin.txt") {
        return Err(refused());
    }
    let exact = src
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(refused)?;
    if exact != leaf {
        return Err(refused());
    }
    Ok(exact)
}

fn with_quarantine_payload_leaf<T>(
    src: &Path,
    admitted: impl FnOnce(&str) -> io::Result<T>,
) -> io::Result<T> {
    let leaf = quarantine_payload_leaf(src)?;
    admitted(leaf)
}

/// A legacy committed slot has a manifest plus exactly one payload.
fn quarantine_payload(slot: &Path) -> io::Result<Option<PathBuf>> {
    if !slot.join("origin.txt").is_file() {
        return Ok(None);
    }
    let mut payload = None;
    for entry in fs::read_dir(slot)? {
        let entry = entry?;
        if entry.file_name() == "origin.txt" {
            continue;
        }
        if payload.replace(entry.path()).is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Quarantine slot has more than one payload; retained",
            ));
        }
    }
    Ok(payload)
}

fn copy_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Refusing to copy symlink",
        ));
    }
    if meta.is_dir() {
        write_guard::create_dirs(dst)?;
        for ent in fs::read_dir(src)? {
            let ent = ent?;
            copy_recursive(&ent.path(), &dst.join(ent.file_name()))?;
        }
    } else {
        fs::copy(src, dst)?;
    }
    Ok(())
}

fn delete_tree_safe(path: &Path) -> io::Result<()> {
    if !HardGuard::check(path).is_allowed() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Guard blocked delete",
        ));
    }
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Refusing symlink delete",
        ));
    }
    if meta.is_dir() {
        for ent in fs::read_dir(path)? {
            delete_tree_safe(&ent?.path())?;
        }
        fs::remove_dir(path)
    } else {
        fs::remove_file(path)
    }
}

fn dir_or_file_size(path: &Path) -> u64 {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => return 0,
    };
    if meta.is_file() {
        return meta.len();
    }
    if meta.is_dir() {
        let mut total = 0u64;
        if let Ok(rd) = fs::read_dir(path) {
            for e in rd.flatten() {
                total = total.saturating_add(dir_or_file_size(&e.path()));
            }
        }
        return total;
    }
    0
}

/// Legacy numeric probe. Reports must use the optional probe instead.
pub fn get_volume_free_bytes(volume: &Path) -> u64 {
    probe_volume_free_bytes(volume).unwrap_or(0)
}

#[cfg(windows)]
fn probe_volume_free_bytes(volume: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;
    }
    let wide: Vec<u16> = volume.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut avail = 0u64;
    let mut total = 0u64;
    let mut free = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
    (ok != 0).then_some(avail)
}

#[cfg(not(windows))]
fn probe_volume_free_bytes(_volume: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_quarantine_leaf_refused_before_continuation(path: &Path) {
        let supplied = path.as_os_str().to_owned();
        let entered = std::cell::Cell::new(false);
        let err = with_quarantine_payload_leaf(path, |_| {
            entered.set(true);
            Ok(())
        })
        .expect_err("name admission must refuse before any continuation");
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert!(!entered.get());
        assert_eq!(path.as_os_str(), supplied.as_os_str());
    }

    #[test]
    fn quarantine_reserved_manifest_ascii_case_refused_without_continuation() {
        // Every ASCII casing of the 9 alphabetic bytes of "origin.txt".
        for mask in 0..512 {
            let mut bytes = b"origin.txt".to_vec();
            let mut bit = 0;
            for b in &mut bytes {
                if b.is_ascii_alphabetic() {
                    if mask & (1 << bit) != 0 {
                        b.make_ascii_uppercase();
                    }
                    bit += 1;
                }
            }
            assert_eq!(bit, 9);
            let leaf = String::from_utf8(bytes).unwrap();
            assert_quarantine_leaf_refused_before_continuation(Path::new(&leaf));
            #[cfg(windows)]
            assert_quarantine_leaf_refused_before_continuation(Path::new(&format!(
                r"G:\SyntheticOnly\{leaf}"
            )));
        }
    }

    #[test]
    fn quarantine_payload_leaf_preserves_exact_spelling_or_refuses_without_continuation() {
        // Strings only. Never pass these names to the quarantine writer.
        for leaf in [
            "",
            ".",
            "..",
            "origin.txt.",
            "ORIGIN.TXT ",
            "Origin.Txt. ",
            "origin.txt...",
            "ordinary.txt.",
            "ordinary.txt ",
            "ordinary.txt. ",
            "origin.txt/",
            "origin.txt\\",
            "ordinary.txt/",
            "ordinary.txt\\",
            "ordinary.txt/.",
            "ordinary.txt\\.",
        ] {
            assert_quarantine_leaf_refused_before_continuation(Path::new(leaf));
        }
        #[cfg(windows)]
        for path in [
            r"G:\",
            r"G:\SyntheticOnly\origin.txt.",
            r"G:\SyntheticOnly\ORIGIN.TXT ",
            r"G:\SyntheticOnly\ordinary.txt.",
            r"G:\SyntheticOnly\ordinary.txt ",
            r"G:\SyntheticOnly\ordinary.txt\.",
        ] {
            assert_quarantine_leaf_refused_before_continuation(Path::new(path));
        }

        // Admission is only a name filter: the full existing HardGuard still runs after it.
        for leaf in [
            "origin.txt.bak",
            "origin2.txt",
            "my-origin.txt",
            "Origin.TXT_backup",
            "ordinary.txt",
            "ملف.txt",
            "أصل.txt",
            "résumé.txt",
        ] {
            let path = Path::new(leaf);
            let supplied = path.as_os_str().to_owned();
            let calls = std::cell::Cell::new(0);
            let returned = with_quarantine_payload_leaf(path, |name| {
                calls.set(calls.get() + 1);
                Ok(name.to_owned())
            })
            .unwrap();
            assert_eq!(returned, leaf);
            assert_eq!(calls.get(), 1);
            assert_eq!(path.as_os_str(), supplied.as_os_str());
        }
        #[cfg(windows)]
        {
            let path = Path::new(r"G:\SyntheticOnly\ملف.txt");
            let returned = with_quarantine_payload_leaf(path, |name| Ok(name.to_owned())).unwrap();
            assert_eq!(returned, "ملف.txt");
        }
    }

    #[cfg(any(windows, unix))]
    #[test]
    fn quarantine_payload_leaf_refuses_nonrepresentable_basename_without_continuation() {
        #[cfg(windows)]
        let name = {
            use std::os::windows::ffi::OsStringExt;
            std::ffi::OsString::from_wide(&[b'x' as u16, 0xd800])
        };
        #[cfg(unix)]
        let name = {
            use std::os::unix::ffi::OsStringExt;
            std::ffi::OsString::from_vec(vec![b'x', 0xff])
        };
        assert!(name.to_str().is_none());
        assert_quarantine_leaf_refused_before_continuation(Path::new(&name));
    }

    #[test]
    fn dry_run_does_not_report_an_observed_change() {
        let rep = DeleteReport {
            dry_run: true,
            deleted_items: 43,
            skipped_items: 0,
            estimated_bytes: 1_438_814_044, // ~1.34 GB
            volume_free_before: Some(228_000_000),
            volume_free_after: Some(228_004_096), // +4 KiB background churn
            bypassed_quarantine_low_disk: true,
            skipped_reasons: Vec::new(),
        };
        assert_eq!(rep.observed_free_space_change_bytes(), None);
    }

    #[test]
    fn live_observed_change_distinguishes_a_missing_probe_and_signed_changes() {
        let mut rep = DeleteReport {
            dry_run: false,
            estimated_bytes: 8192,
            volume_free_before: None,
            volume_free_after: None,
            deleted_items: 1,
            skipped_items: 0,
            bypassed_quarantine_low_disk: false,
            skipped_reasons: Vec::new(),
        };
        for (before, after, expected) in [
            (None, Some(4096), None),
            (Some(4096), None, None),
            (Some(0), Some(0), Some(0)),
            (Some(16_384), Some(12_288), Some(-4096)),
            (Some(16_384), Some(20_480), Some(4096)),
            (Some(0), Some(u64::MAX), Some(i128::from(u64::MAX))),
        ] {
            rep.volume_free_before = before;
            rep.volume_free_after = after;
            assert_eq!(rep.observed_free_space_change_bytes(), expected);
        }
    }

    #[test]
    fn quarantine_move_blocks_c_drive_path() {
        let exec = SafeExecutor::new(
            StorageRoot {
                root: PathBuf::from(r"G:\FaddaExecUnit"),
            },
            512,
        );
        let err = exec
            .quarantine_move(Path::new(r"C:\Users\Alice\AppData\Local\Temp\x.tmp"))
            .expect_err("quarantine_move must block C: paths");
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    }

    #[cfg(windows)]
    #[test]
    fn quarantine_and_undo_restores_byte_identical_file() {
        use std::io::Write;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = PathBuf::from(format!(
            r"G:\FaddaExecTest_{}_{}",
            std::process::id(),
            nanos
        ));
        let base_guard = write_guard::create_dir_exclusive(&base)
            .expect("exclusive G: test fixture dir must succeed");
        let qroot_guard = base_guard.create_subdir_exclusive("fadda_store").unwrap();
        let work_guard = base_guard.create_subdir_exclusive("work_cache").unwrap();
        let payload = b"Fadda byte-identical quarantine verification payload 1234567890";
        work_guard
            .create_file_exclusive("sample.dat")
            .unwrap()
            .write_all(payload)
            .unwrap();

        let qroot = qroot_guard.path().to_path_buf();
        let target = work_guard.path().join("sample.dat");
        drop(work_guard);
        drop(qroot_guard);
        drop(base_guard);

        let exec = SafeExecutor::new(StorageRoot { root: qroot }, 512);
        assert!(!exec.has_quarantine_slots());
        exec.quarantine_move(&target).unwrap();
        assert!(!target.exists(), "Target must be moved out on quarantine");
        assert!(exec.has_quarantine_slots());

        write_guard::write_atomic_replace(&target, b"recreated").unwrap();
        assert!(exec.restore_latest_quarantine().is_err());
        assert_eq!(fs::read(&target).unwrap(), b"recreated");
        assert!(exec.has_quarantine_slots());

        write_guard::remove_tree_guarded(&target).unwrap();
        let restored = exec.restore_latest_quarantine().unwrap();
        assert_eq!(restored, 1);
        assert!(!exec.has_quarantine_slots());
        assert_eq!(fs::read(&target).unwrap(), payload);

        write_guard::remove_tree_guarded(&base).unwrap();
    }
}
