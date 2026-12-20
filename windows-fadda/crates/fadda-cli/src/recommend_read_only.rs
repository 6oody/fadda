//! Explicit, bounded observation of documented cache locations in one named local profile.
//! No storage, cleanup UI, backup privilege, action tokens, or changes to the source volume.
#[cfg(windows)]
pub(crate) const USAGE: &str = r"Usage: fadda --recommend-read-only <DRIVE:\Users\PROFILE>";

#[cfg(any(windows, test))]
fn ordinary_component(name: &str) -> bool {
    !name.is_empty()
        && !name.ends_with([' ', '.'])
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '\\' | '/' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
        })
}

#[cfg(any(windows, test))]
fn profile_letter(raw: &str) -> Option<u8> {
    let mut parts = raw.split('\\');
    let [letter, b':'] = parts.next()?.as_bytes() else {
        return None;
    };
    if !letter.is_ascii_alphabetic() || !parts.next()?.eq_ignore_ascii_case("users") {
        return None;
    }
    let profile = parts.next()?;
    if !ordinary_component(profile)
        || parts.next().is_some()
        || ["default", "default user", "public", "all users"]
            .iter()
            .any(|name| profile.eq_ignore_ascii_case(name))
    {
        return None;
    }
    Some(letter.to_ascii_uppercase())
}

#[cfg(any(windows, test))]
fn expected_rule(relative: &str) -> Option<&'static str> {
    let parts: Vec<_> = relative.split('\\').collect();
    match parts.as_slice() {
        ["appdata", "local", "temp"] => Some("user_temp"),
        ["appdata", "local", "mozilla", "firefox", "profiles", profile, "cache2"]
            if ordinary_component(profile) =>
        {
            Some("firefox_cache2")
        }
        _ => None,
    }
}

// Pure policy inputs are shared by the real Windows opener and the platform-neutral
// regression tests. These flags are not evidence of any cloud provider's behavior.
#[cfg(any(windows, test))]
mod metadata_policy {
    const READ_ATTRIBUTES: u32 = 0x80;
    const SHARE_READ: u32 = 1;
    const OPEN_NO_RECALL: u32 = 0x0010_0000;
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const REPARSE_POINT: u32 = 0x400;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x0004_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

    pub(super) fn allows_attributes(attributes: u32) -> bool {
        attributes & (REPARSE_POINT | OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) == 0
    }

    pub(super) fn scoped_open_parameters(directory: bool) -> (u32, u32, u32) {
        let flags =
            OPEN_REPARSE_POINT | OPEN_NO_RECALL | if directory { BACKUP_SEMANTICS } else { 0 };
        (READ_ATTRIBUTES, SHARE_READ, flags)
    }
}

#[cfg(not(windows))]
pub(crate) fn run(_paths: &[String]) -> i32 {
    eprintln!("--recommend-read-only is available on Windows only");
    2
}

#[cfg(windows)]
mod windows {
    use super::{expected_rule, metadata_policy, ordinary_component, profile_letter};
    use crate::{json_escape, EMBEDDED_MODEL_BYTES, EMBEDDED_REFPACK_BYTES};
    use fadda_ai::{extract_features_no_peek, AiJudge};
    use fadda_core::storage::write_guard::handle_file_id;
    use fadda_core::{DirAggregate, FolderClass};
    use fadda_guard::{normalize_path_lower, HardGuard};
    use fadda_index::ext_bucket;
    use fadda_netref::SignedReferenceView;
    use fadda_proof::RebuildProof;
    use fadda_ui::profile_advisory::{
        AdvisoryError, AdvisoryReport, ObservationRule, ProfileObservation,
    };
    use std::fs::{self, File, Metadata, OpenOptions};
    use std::io;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    const MAX_FIREFOX_PROFILES: usize = 16;
    const MAX_FILES_PER_CANDIDATE: u32 = 64;

    #[derive(Default)]
    struct ResultSet {
        observations: Vec<ProfileObservation>,
        omitted: usize,
    }

    #[derive(Debug)]
    struct Cancelled;

    impl std::fmt::Display for Cancelled {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("observation cancelled")
        }
    }

    impl std::error::Error for Cancelled {}

    fn checkpoint(cancelled: &dyn Fn() -> bool) -> io::Result<()> {
        if cancelled() {
            Err(io::Error::new(io::ErrorKind::Interrupted, Cancelled))
        } else {
            Ok(())
        }
    }

    fn is_cancelled(error: &io::Error) -> bool {
        error.get_ref().is_some_and(|inner| inner.is::<Cancelled>())
    }

    fn report_error(error: io::Error) -> AdvisoryError {
        if is_cancelled(&error) {
            AdvisoryError::Cancelled
        } else {
            AdvisoryError::ScopeUnavailable(error.to_string())
        }
    }

    fn invalid(message: &'static str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidInput, message)
    }

    fn plain(meta: &Metadata) -> bool {
        metadata_policy::allows_attributes(meta.file_attributes())
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFinalPathNameByHandleW(
            handle: std::os::windows::io::RawHandle,
            path: *mut u16,
            length: u32,
            flags: u32,
        ) -> u32;
        fn GetVolumePathNamesForVolumeNameW(
            guid: *const u16,
            mounts: *mut u16,
            mounts_len: u32,
            returned: *mut u32,
        ) -> i32;
    }

    fn mount_manager_binds_letter(letter: u8, guid: &str) -> bool {
        let wide: Vec<u16> = guid.encode_utf16().chain(Some(0)).collect();
        let mut names = vec![0u16; 32768];
        let mut returned = 0;
        if unsafe {
            GetVolumePathNamesForVolumeNameW(
                wide.as_ptr(),
                names.as_mut_ptr(),
                names.len() as u32,
                &mut returned,
            )
        } == 0
        {
            return false;
        }
        let Some(names) = names.get(..returned as usize) else {
            return false;
        };
        let upper = [u16::from(letter), 58, 92];
        let lower = [u16::from(letter.to_ascii_lowercase()), 58, 92];
        names.ends_with(&[0, 0])
            && names
                .split(|&unit| unit == 0)
                .any(|entry| entry == upper.as_slice() || entry == lower.as_slice())
    }

    // The caller supplies an already validated local volume GUID and a bounded DOS path.
    // Candidate traversal uses only the GUID path. The chosen DOS directory is
    // opened only for the native scope identity check, never for traversal.
    fn guid_path(path: &Path, guid: &str) -> io::Result<PathBuf> {
        let raw = path.to_str().ok_or_else(|| invalid("non-Unicode scope"))?;
        let tail = raw
            .get(3..)
            .filter(|_| raw.as_bytes().get(1..3) == Some(b":\\"))
            .ok_or_else(|| invalid("scope was not an absolute drive path"))?;
        Ok(PathBuf::from(format!("{guid}{tail}")))
    }

    fn open_scoped(path: &Path, guid: &str, directory: bool) -> io::Result<File> {
        let expected = guid_path(path, guid)?;
        open_verified(&expected, &expected, directory)
    }

    fn open_verified(actual: &Path, expected: &Path, directory: bool) -> io::Result<File> {
        let (access, share, flags) = metadata_policy::scoped_open_parameters(directory);
        let handle = OpenOptions::new()
            .access_mode(access)
            .share_mode(share)
            .custom_flags(flags)
            .open(actual)?;
        let mut final_path = [0_u16; 2048];
        // VOLUME_NAME_GUID with FILE_NAME_NORMALIZED. No aliases or fallback are accepted.
        let len = unsafe {
            GetFinalPathNameByHandleW(
                handle.as_raw_handle(),
                final_path.as_mut_ptr(),
                final_path.len() as u32,
                1,
            )
        } as usize;
        if len == 0 || len >= final_path.len() {
            return Err(invalid(
                "could not bind observation to its verified volume path",
            ));
        }
        let resolved = String::from_utf16(&final_path[..len])
            .map_err(|_| invalid("invalid verified observation path"))?;
        let expected = expected.to_str().ok_or_else(|| invalid("invalid scope"))?;
        if !resolved
            .trim_end_matches('\\')
            .eq_ignore_ascii_case(expected.trim_end_matches('\\'))
        {
            return Err(invalid("aliased observation path"));
        }
        let meta = handle.metadata()?;
        if !plain(&meta) || (directory && !meta.is_dir()) || (!directory && !meta.is_file()) {
            return Err(invalid("not an ordinary local observation object"));
        }
        Ok(handle)
    }

    fn pin_dir_chain(
        path: &Path,
        guid: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<Vec<File>> {
        let mut components: Vec<_> = path.ancestors().collect();
        components.reverse();
        components
            .into_iter()
            .map(|component| {
                checkpoint(cancelled)?;
                open_scoped(component, guid, true)
            })
            .collect()
    }

    fn candidate_names(
        root: &Path,
        guid: &str,
        out: &mut ResultSet,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<Vec<PathBuf>> {
        checkpoint(cancelled)?;
        let mut candidates = vec![root.join(r"appdata\local\temp")];
        let profiles = root.join(r"appdata\local\mozilla\firefox\profiles");
        let profiles_scan = || -> io::Result<Vec<PathBuf>> {
            let _pins = pin_dir_chain(&profiles, guid, cancelled)?;
            let mut result = Vec::new();
            for (i, entry) in fs::read_dir(guid_path(&profiles, guid)?)?.enumerate() {
                checkpoint(cancelled)?;
                if i >= MAX_FIREFOX_PROFILES {
                    return Err(invalid("Firefox profile observation limit"));
                }
                let entry = entry?;
                if entry.file_type()?.is_dir()
                    && entry.file_name().to_str().is_some_and(ordinary_component)
                {
                    result.push(profiles.join(entry.file_name()).join("cache2"));
                }
            }
            Ok(result)
        };
        match profiles_scan() {
            Ok(result) => candidates.extend(result),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) if is_cancelled(&error) => return Err(error),
            Err(_) => out.omitted += 1,
        }
        Ok(candidates)
    }

    fn matches_payload_name(name: &str, rule: &str, under_entries: bool) -> bool {
        let name = name.to_ascii_lowercase();
        match rule {
            "user_temp" => name.ends_with(".tmp") || name.ends_with(".temp"),
            "firefox_cache2" if under_entries => {
                name.len() == 40 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
            }
            "firefox_cache2" => matches!(name.as_str(), "index" | "index.log" | "index.tmp"),
            _ => false,
        }
    }

    fn scan_candidate_files(
        dir: &Path,
        rule: &str,
        under_entries: bool,
        guid: &str,
        agg: &mut DirAggregate,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        checkpoint(cancelled)?;
        for (position, entry) in fs::read_dir(guid_path(dir, guid)?)?.enumerate() {
            checkpoint(cancelled)?;
            if position > MAX_FILES_PER_CANDIDATE as usize {
                return Err(invalid("candidate entry count limit"));
            }
            let entry = entry?;
            let name = entry.file_name();
            let path = dir.join(&name);
            let name = name
                .to_str()
                .ok_or_else(|| invalid("non-Unicode candidate entry"))?;
            if !ordinary_component(name) || !HardGuard::check_path_rules(&path).is_allowed() {
                return Err(invalid("guarded candidate entry"));
            }
            let entry_type = entry.file_type()?;
            if entry_type.is_dir()
                && !under_entries
                && rule == "firefox_cache2"
                && name.eq_ignore_ascii_case("entries")
            {
                let _pin = open_scoped(&path, guid, true)?;
                scan_candidate_files(&path, rule, true, guid, agg, cancelled)?;
                continue;
            }
            if !entry_type.is_file()
                || agg.subtree_files >= MAX_FILES_PER_CANDIDATE
                || !matches_payload_name(name, rule, under_entries)
            {
                return Err(invalid("candidate entry type, file name or limit"));
            }
            let handle = open_scoped(&path, guid, false)?;
            let meta = handle.metadata()?;
            agg.subtree_files += 1;
            agg.subtree_bytes = agg.subtree_bytes.saturating_add(meta.len());
            if !under_entries {
                agg.own_files += 1;
                agg.own_bytes = agg.own_bytes.saturating_add(meta.len());
                agg.ext_hist[ext_bucket(name)] += 1;
            }
            if let Some(secs) = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            {
                agg.newest_mtime_secs = agg.newest_mtime_secs.max(secs.as_secs());
                agg.oldest_mtime_secs = agg.oldest_mtime_secs.min(secs.as_secs());
            }
        }
        Ok(())
    }

    fn observe(
        root: &Path,
        path: &Path,
        model: &AiJudge,
        refs: &SignedReferenceView,
        guid: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<Option<ProfileObservation>> {
        checkpoint(cancelled)?;
        let relative = normalize_path_lower(
            path.strip_prefix(root)
                .map_err(|_| invalid("candidate was outside the named profile"))?,
        );
        let Some(rule) = expected_rule(&relative) else {
            return Ok(None);
        };
        if !HardGuard::check_path_rules(path).is_allowed()
            || !RebuildProof::match_rule(path).is_some_and(|r| r.id == rule && r.min_age_days == 0)
        {
            return Err(invalid("candidate rule did not match"));
        }
        let _pins = pin_dir_chain(path, guid, cancelled)?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| invalid("invalid candidate name"))?;
        if refs.lookup(name).label.is_veto() {
            return Err(invalid("signed reference veto"));
        }
        let mut agg = DirAggregate {
            name: name.to_owned(),
            full_path: path.to_owned(),
            oldest_mtime_secs: u64::MAX,
            frn: 0,
            parent_frn: 0,
            own_bytes: 0,
            own_files: 0,
            subtree_bytes: 0,
            subtree_files: 0,
            newest_mtime_secs: 0,
            ext_hist: [0; 16],
            has_cache_tag: false,
            has_executables: false,
            dirty: false,
            cached_ai: None,
        };
        scan_candidate_files(path, rule, false, guid, &mut agg, cancelled)?;
        if agg.subtree_files == 0 || agg.subtree_bytes == 0 {
            return Ok(None);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let probs = model.infer_features(&extract_features_no_peek(&agg, now, true));
        let top = probs
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .and_then(|(index, _)| FolderClass::from_index(index));
        let veto: f32 = [3, 4, 5, 7, 9].into_iter().map(|index| probs[index]).sum();
        if !veto.is_finite() || veto >= 0.60 || top.is_none_or(FolderClass::is_protected_veto) {
            return Err(invalid("model veto"));
        }
        let rule = match rule {
            "user_temp" => ObservationRule::UserTemp,
            "firefox_cache2" => ObservationRule::FirefoxCache,
            _ => return Ok(None),
        };
        Ok(Some(ProfileObservation {
            relative,
            rule,
            files: agg.subtree_files,
            logical_bytes: agg.subtree_bytes,
        }))
    }

    struct PinnedProfile<'a> {
        root: &'a Path,
        letter: u8,
        guid: String,
        // Retain the GUID ancestor pins and optional DOS identity pin through
        // the terminal identity check; release the ancestor pins first.
        _root_pins: Vec<File>,
        dos_pin: Option<File>,
    }

    impl<'a> PinnedProfile<'a> {
        fn acquire(
            root: &'a Path,
            cancelled: &dyn Fn() -> bool,
            verify_picker_binding: bool,
        ) -> Result<Self, AdvisoryError> {
            checkpoint(cancelled).map_err(report_error)?;
            let letter = root
                .to_str()
                .and_then(profile_letter)
                .ok_or(AdvisoryError::InvalidSelection)?;
            let guid = crate::analyze_all_local::fixed_guid(letter)
                .map_err(report_error)?
                .ok_or_else(|| {
                    AdvisoryError::ScopeUnavailable(
                        "Expected an identifiable fixed local volume".into(),
                    )
                })?;

            // In the native picker, bind the exact DOS directory to its actual Mount
            // Manager GUID. Keep the DOS handle only as an identity pin, never a scan root.
            let dos_pin = if verify_picker_binding {
                checkpoint(cancelled).map_err(report_error)?;
                if !mount_manager_binds_letter(letter, &guid) {
                    return Err(AdvisoryError::IdentityChanged);
                }
                let expected = guid_path(root, &guid).map_err(report_error)?;
                Some(open_verified(root, &expected, true).map_err(report_error)?)
            } else {
                None
            };
            let root_pins = pin_dir_chain(root, &guid, cancelled).map_err(report_error)?;
            if let Some(ref dos) = dos_pin {
                let guid_root = root_pins.last().ok_or(AdvisoryError::IdentityChanged)?;
                if handle_file_id(dos).map_err(report_error)?
                    != handle_file_id(guid_root).map_err(report_error)?
                {
                    return Err(AdvisoryError::IdentityChanged);
                }
            }
            Ok(Self {
                root,
                letter,
                guid,
                _root_pins: root_pins,
                dos_pin,
            })
        }

        fn verify_current(&self, cancelled: &dyn Fn() -> bool) -> Result<(), AdvisoryError> {
            checkpoint(cancelled).map_err(report_error)?;
            if crate::analyze_all_local::fixed_guid(self.letter)
                .ok()
                .flatten()
                .as_ref()
                != Some(&self.guid)
            {
                return Err(AdvisoryError::IdentityChanged);
            }
            if let Some(ref dos) = self.dos_pin {
                if !mount_manager_binds_letter(self.letter, &self.guid) {
                    return Err(AdvisoryError::IdentityChanged);
                }
                checkpoint(cancelled).map_err(report_error)?;
                let expected = guid_path(self.root, &self.guid).map_err(report_error)?;
                let current_dos =
                    open_verified(self.root, &expected, true).map_err(report_error)?;
                if handle_file_id(dos).map_err(report_error)?
                    != handle_file_id(&current_dos).map_err(report_error)?
                {
                    return Err(AdvisoryError::IdentityChanged);
                }
            }
            checkpoint(cancelled).map_err(report_error)?;
            Ok(())
        }
    }

    fn collect(
        root: &Path,
        cancelled: &dyn Fn() -> bool,
        verify_picker_binding: bool,
    ) -> Result<AdvisoryReport, AdvisoryError> {
        let start = Instant::now();
        let pinned = PinnedProfile::acquire(root, cancelled, verify_picker_binding)?;
        checkpoint(cancelled).map_err(report_error)?;
        let model = AiJudge::load_verified(EMBEDDED_MODEL_BYTES, true)
            .map_err(|error| AdvisoryError::ScopeUnavailable(error.to_string()))?;
        let refs = SignedReferenceView::new(EMBEDDED_REFPACK_BYTES)
            .map_err(|error| AdvisoryError::ScopeUnavailable(error.to_string()))?;
        let mut result = ResultSet::default();
        for path in candidate_names(pinned.root, &pinned.guid, &mut result, cancelled)
            .map_err(report_error)?
        {
            checkpoint(cancelled).map_err(report_error)?;
            match observe(pinned.root, &path, &model, &refs, &pinned.guid, cancelled) {
                Ok(Some(row)) => result.observations.push(row),
                Ok(None) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) if is_cancelled(&error) => {
                    return Err(AdvisoryError::Cancelled);
                }
                Err(_) => result.omitted += 1,
            }
        }

        pinned.verify_current(cancelled)?;
        result
            .observations
            .sort_unstable_by(|a, b| a.relative.cmp(&b.relative));
        Ok(AdvisoryReport {
            elapsed_ms: start.elapsed().as_millis(),
            omitted: result.omitted,
            items: result.observations,
        })
    }

    pub(crate) fn observe_for_native(
        root: &Path,
        cancel: &fadda_ui::batch_scan::ScanCancel,
    ) -> Result<AdvisoryReport, AdvisoryError> {
        collect(root, &|| cancel.is_requested(), true)
    }

    #[cfg(test)]
    #[test]
    fn already_cancelled_native_advisory_terminates_before_scope_discovery() {
        let cancel = fadda_ui::batch_scan::ScanCancel::default();
        cancel.request();
        assert_eq!(
            observe_for_native(Path::new(r"X:\Users\NoDeviceAccess"), &cancel),
            Err(AdvisoryError::Cancelled),
        );
        assert!(
            !is_cancelled(&io::Error::from(io::ErrorKind::Interrupted)),
            "OS interruption retains its original non-cancellation semantics"
        );
    }

    #[cfg(test)]
    #[test]
    fn pinned_profile_preflight_precedes_any_device_lookup() {
        let invalid = Path::new("not-an-absolute-profile");
        for verify_picker_binding in [false, true] {
            assert!(matches!(
                PinnedProfile::acquire(invalid, &|| true, verify_picker_binding),
                Err(AdvisoryError::Cancelled),
            ));
            assert!(matches!(
                PinnedProfile::acquire(invalid, &|| false, verify_picker_binding),
                Err(AdvisoryError::InvalidSelection),
            ));
        }
    }

    #[cfg(test)]
    #[test]
    #[ignore = "requires the verified GitHub-hosted X/Y NTFS fixture"]
    fn hosted_native_scope_fixture() {
        use fadda_ui::batch_scan::ScanCancel;

        assert_eq!(
            std::env::var("GITHUB_ACTIONS").as_deref().ok(),
            Some("true")
        );
        let nonce = std::env::var("FADDA_NATIVE_SCOPE_FIXTURE_NONCE")
            .expect("the guarded hosted fixture must supply its nonce");
        assert!(nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()));
        // The harness independently checks each attached image, its volume ID and
        // the nonce. Never accept source paths from this test's environment.
        for marker in [r"X:\fadda-owner.txt", r"Y:\fadda-owner.txt"] {
            assert_eq!(
                fs::read_to_string(marker).as_deref().ok(),
                Some(nonce.as_str()),
                "fixture ownership marker did not match"
            );
        }

        let a = Path::new(r"X:\Users\fadda-recs-a");
        let b = Path::new(r"Y:\Users\fadda-recs-b");
        let cancel = ScanCancel::default();
        let a_report = observe_for_native(a, &cancel)
            .unwrap_or_else(|_| panic!("native report A unavailable"));
        assert_eq!(a_report.omitted, 0);
        assert_eq!(
            a_report.items,
            [ProfileObservation {
                relative: r"appdata\local\temp".into(),
                rule: ObservationRule::UserTemp,
                files: 2,
                logical_bytes: 6144,
            }]
        );

        let b_report = observe_for_native(b, &cancel)
            .unwrap_or_else(|_| panic!("native report B unavailable"));
        assert_eq!(b_report.omitted, 1);
        assert_eq!(
            b_report.items,
            [
                ProfileObservation {
                    relative: r"appdata\local\mozilla\firefox\profiles\indexed.default\cache2"
                        .into(),
                    rule: ObservationRule::FirefoxCache,
                    files: 2,
                    logical_bytes: 36864,
                },
                ProfileObservation {
                    relative: r"appdata\local\temp".into(),
                    rule: ObservationRule::UserTemp,
                    files: 1,
                    logical_bytes: 8192,
                },
            ]
        );

        let exact_guid = |letter| {
            crate::analyze_all_local::fixed_guid(letter)
                .ok()
                .flatten()
                .expect("verified fixture GUID unavailable")
        };
        let guid_a = exact_guid(b'X');
        let guid_b = exact_guid(b'Y');
        assert!(guid_a != guid_b, "fixture volumes were not distinct");
        assert!(mount_manager_binds_letter(b'X', &guid_a));
        assert!(mount_manager_binds_letter(b'Y', &guid_b));
        // Supply the other owned fixture's GUID to the production binding
        // predicate; no remapping, alias creation, or device enumeration.
        assert!(!mount_manager_binds_letter(b'X', &guid_b));
        assert!(!mount_manager_binds_letter(b'Y', &guid_a));
        assert_eq!(
            observe_for_native(Path::new(r"X:\Users\fadda-recs-a\."), &cancel),
            Err(AdvisoryError::InvalidSelection)
        );
        cancel.request();
        assert_eq!(
            observe_for_native(a, &cancel),
            Err(AdvisoryError::Cancelled)
        );

        // Fixed case counts only; never include fixture paths or GUIDs in the log.
        println!("NATIVE_SCOPE_FIXTURE_PASS a_rows=1 a_omitted=0 b_rows=2 b_omitted=1 cross_binding=rejected invalid_scope=rejected cancelled=discarded");
    }

    pub(crate) fn run(args: &[String]) -> i32 {
        use std::fmt::Write as _;

        let [root] = args else {
            eprintln!("{}", super::USAGE);
            return 2;
        };
        let result = match collect(Path::new(root), &|| false, false) {
            Ok(result) => result,
            Err(err) => {
                eprintln!("Read-only observation unavailable: {err}");
                return 2;
            }
        };
        let mut json = format!(
            "{{\"mode\":\"bounded_profile_cache_observation_v1\",\"actionable\":false,\"target_root\":\"{}\",\"elapsed_ms\":{},\"omitted\":{},\"items\":[",
            json_escape(root), result.elapsed_ms, result.omitted
        );
        for (i, item) in result.items.iter().enumerate() {
            if i != 0 {
                json.push(',');
            }
            let _ = write!(
                json,
                "{{\"relative\":\"{}\",\"tier\":\"OBSERVATION_ONLY\",\"rule\":\"{}\",\"files\":{},\"logical_bytes\":{}}}",
                json_escape(&item.relative), item.rule.id(), item.files, item.logical_bytes
            );
        }
        println!("{json}]}}");
        0
    }
}

#[cfg(windows)]
pub(crate) use windows::{observe_for_native, run};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_advisory_vetoes_each_unavailable_attribute() {
        const ARCHIVE: u32 = 0x20;
        assert!(metadata_policy::allows_attributes(0));
        assert!(metadata_policy::allows_attributes(ARCHIVE | 0x10));
        for flag in [0x400, 0x1000, 0x0004_0000, 0x0040_0000] {
            assert!(!metadata_policy::allows_attributes(flag), "{flag:#x}");
            assert!(
                !metadata_policy::allows_attributes(flag | ARCHIVE),
                "{flag:#x} must remain blocked when ordinary attributes coexist"
            );
        }
    }

    #[test]
    fn advisory_file_and_directory_handles_request_metadata_only() {
        // No generic/data-read access. OPEN_NO_RECALL and OPEN_REPARSE_POINT
        // must be present; directories also need BACKUP_SEMANTICS.
        assert_eq!(
            metadata_policy::scoped_open_parameters(false),
            (0x80, 1, 0x0030_0000)
        );
        assert_eq!(
            metadata_policy::scoped_open_parameters(true),
            (0x80, 1, 0x0230_0000)
        );
    }

    #[test]
    fn requires_one_direct_profile_and_exact_local_cache_shapes() {
        assert_eq!(profile_letter(r"x:\Users\fadda-recs-a"), Some(b'X'));
        assert_eq!(profile_letter(r"Y:\Users\fadda-recs-b"), Some(b'Y'));
        for bad in [
            r"X:\",
            r"X:\Users\..",
            r"X:\Backup\Users\me",
            r"X:\Users\me:ads",
            r"\\?\X:\Users\me",
            r"\\srv\share\Users\me",
        ] {
            assert_eq!(profile_letter(bad), None, "{bad}");
        }
        assert_eq!(expected_rule(r"appdata\local\temp"), Some("user_temp"));
        assert_eq!(
            expected_rule(r"appdata\local\mozilla\firefox\profiles\abcd.default\cache2"),
            Some("firefox_cache2")
        );
        for bad in [
            r"documents\appdata\local\temp",
            r"appdata\local\temp-backup",
            r"appdata\local\mozilla\firefox\profiles\abcd.default\cache2-backup",
            r"appdata\roaming\mozilla\firefox\profiles\abcd.default\cache2",
            r"appdata\local\other\crashpad\reports",
            r"appdata\local\mozilla\firefox\profiles\..\cache2",
        ] {
            assert_eq!(expected_rule(bad), None, "{bad}");
        }
    }
}
