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

#[cfg(not(windows))]
pub(crate) fn run(_paths: &[String]) -> i32 {
    eprintln!("--recommend-read-only is available on Windows only");
    2
}

#[cfg(windows)]
mod windows {
    use super::{expected_rule, ordinary_component, profile_letter};
    use crate::{json_escape, EMBEDDED_MODEL_BYTES, EMBEDDED_REFPACK_BYTES};
    use fadda_ai::{extract_features_no_peek, AiJudge};
    use fadda_core::{DirAggregate, FolderClass};
    use fadda_guard::{normalize_path_lower, HardGuard};
    use fadda_index::ext_bucket;
    use fadda_netref::SignedReferenceView;
    use fadda_proof::RebuildProof;
    use std::fs::{self, File, Metadata, OpenOptions};
    use std::io;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    const READ_ATTRIBUTES: u32 = 0x80;
    const SHARE_READ: u32 = 1;
    const OPEN_NO_RECALL: u32 = 0x0010_0000;
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const REPARSE_OFFLINE_RECALL: u32 = 0x400 | 0x1000 | 0x40000 | 0x0040_0000;
    const MAX_FIREFOX_PROFILES: usize = 16;
    const MAX_FILES_PER_CANDIDATE: u32 = 64;

    // Kept separate from AnalyzedItem and ProvenSafeToken; no executor accepts this type.
    struct Observation {
        relative: String,
        rule: &'static str,
        files: u32,
        logical_bytes: u64,
    }

    #[derive(Default)]
    struct ResultSet {
        observations: Vec<Observation>,
        omitted: usize,
    }

    fn invalid(message: &'static str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidInput, message)
    }

    fn plain(meta: &Metadata) -> bool {
        meta.file_attributes() & REPARSE_OFFLINE_RECALL == 0
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFinalPathNameByHandleW(
            handle: std::os::windows::io::RawHandle,
            path: *mut u16,
            length: u32,
            flags: u32,
        ) -> u32;
    }

    // The caller supplies an already validated local volume GUID and a bounded DOS path.
    // Use the GUID for every actual I/O; the DOS path is a label for policy checks only.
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
        let handle = OpenOptions::new()
            .access_mode(READ_ATTRIBUTES)
            .share_mode(SHARE_READ)
            .custom_flags(
                OPEN_REPARSE_POINT | OPEN_NO_RECALL | if directory { BACKUP_SEMANTICS } else { 0 },
            )
            .open(&expected)?;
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

    fn pin_dir_chain(path: &Path, guid: &str) -> io::Result<Vec<File>> {
        let mut components: Vec<_> = path.ancestors().collect();
        components.reverse();
        components
            .into_iter()
            .map(|component| open_scoped(component, guid, true))
            .collect()
    }

    fn candidate_names(root: &Path, guid: &str, out: &mut ResultSet) -> Vec<PathBuf> {
        let mut candidates = vec![root.join(r"appdata\local\temp")];
        let profiles = root.join(r"appdata\local\mozilla\firefox\profiles");
        let profiles_scan = || -> io::Result<Vec<PathBuf>> {
            let _pins = pin_dir_chain(&profiles, guid)?;
            let mut result = Vec::new();
            for (i, entry) in fs::read_dir(guid_path(&profiles, guid)?)?.enumerate() {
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
            Err(_) => out.omitted += 1,
        }
        candidates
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
    ) -> io::Result<()> {
        for (position, entry) in fs::read_dir(guid_path(dir, guid)?)?.enumerate() {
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
                scan_candidate_files(&path, rule, true, guid, agg)?;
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
    ) -> io::Result<Option<Observation>> {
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
        let _pins = pin_dir_chain(path, guid)?;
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
        scan_candidate_files(path, rule, false, guid, &mut agg)?;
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
        Ok(Some(Observation {
            relative,
            rule,
            files: agg.subtree_files,
            logical_bytes: agg.subtree_bytes,
        }))
    }

    fn collect(raw: &str) -> Result<ResultSet, String> {
        let letter =
            profile_letter(raw).ok_or("Expected one explicit absolute Users profile path")?;
        let guid = crate::analyze_all_local::fixed_guid(letter)
            .map_err(|e| e.to_string())?
            .ok_or("Expected an identifiable fixed local volume")?;
        let root = Path::new(raw);
        let _root_pins = pin_dir_chain(root, &guid).map_err(|e| e.to_string())?;
        let model = AiJudge::load_verified(EMBEDDED_MODEL_BYTES, true)?;
        let refs = SignedReferenceView::new(EMBEDDED_REFPACK_BYTES)?;
        let mut result = ResultSet::default();
        for path in candidate_names(root, &guid, &mut result) {
            match observe(root, &path, &model, &refs, &guid) {
                Ok(Some(row)) => result.observations.push(row),
                Ok(None) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => result.omitted += 1,
            }
        }
        if crate::analyze_all_local::fixed_guid(letter)
            .ok()
            .flatten()
            .as_ref()
            != Some(&guid)
        {
            return Err("Profile volume identity changed during observation".into());
        }
        result
            .observations
            .sort_unstable_by(|a, b| a.relative.cmp(&b.relative));
        Ok(result)
    }

    pub(crate) fn run(args: &[String]) -> i32 {
        use std::fmt::Write as _;

        let [root] = args else {
            eprintln!("{}", super::USAGE);
            return 2;
        };
        let start = Instant::now();
        let result = match collect(root) {
            Ok(result) => result,
            Err(err) => {
                eprintln!("Read-only observation unavailable: {err}");
                return 2;
            }
        };
        let mut json = format!(
            "{{\"mode\":\"bounded_profile_cache_observation_v1\",\"actionable\":false,\"target_root\":\"{}\",\"elapsed_ms\":{},\"omitted\":{},\"items\":[",
            json_escape(root), start.elapsed().as_millis(), result.omitted
        );
        for (i, item) in result.observations.iter().enumerate() {
            if i != 0 {
                json.push(',');
            }
            let _ = write!(
                json,
                "{{\"relative\":\"{}\",\"tier\":\"OBSERVATION_ONLY\",\"rule\":\"{}\",\"files\":{},\"logical_bytes\":{}}}",
                json_escape(&item.relative), item.rule, item.files, item.logical_bytes
            );
        }
        println!("{json}]}}");
        0
    }
}

#[cfg(windows)]
pub(crate) use windows::run;

#[cfg(test)]
mod tests {
    use super::*;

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
