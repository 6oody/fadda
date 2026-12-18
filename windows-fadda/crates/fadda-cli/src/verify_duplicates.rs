//! Explicit duplicate confirmation for only the caller's named files. No scan, cache, or cleanup.

use fadda_ui::duplicate_review::DuplicateReview;
#[cfg(not(windows))]
use std::path::PathBuf;

#[cfg(not(windows))]
pub(crate) fn review(_paths: &[PathBuf]) -> Result<DuplicateReview, String> {
    Err("التحقق من التكرار متاح على ويندوز فقط".into())
}

#[cfg(not(windows))]
pub(crate) fn run(_files: &[String]) -> i32 {
    eprintln!("--verify-duplicates is available on Windows only");
    2
}

#[cfg(windows)]
mod windows {
    use super::DuplicateReview;
    use fadda_core::storage::write_guard::handle_file_id;
    use fadda_core::{
        FxHashMap, FxHashSet, IndexedFileEntry, SmartFileCategory, DUPLICATE_MAX_FILE_BYTES,
    };
    use fadda_index::smart::{
        is_duplicate_verification_protected, verify_open_duplicate_candidates,
        MIN_TRACKED_FILE_BYTES,
    };
    use fadda_ui::duplicate_review::{MatchGroup, RejectedInput};
    use std::fs::{self, File, Metadata, OpenOptions};
    use std::io::{self, Error, ErrorKind};
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::{Component, Path, PathBuf, Prefix};

    const MAX_ARGUMENTS: usize = 400;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const REPARSE_OR_RECALL: u32 = 0x400 | 0x1000 | 0x40000 | 0x0040_0000;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }

    fn dos_letter(path: &Path, allow_verbatim: bool) -> Option<u8> {
        if !path.is_absolute() {
            return None;
        }
        match path.components().next()? {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(letter) => Some(letter.to_ascii_uppercase()),
                Prefix::VerbatimDisk(letter) if allow_verbatim => Some(letter.to_ascii_uppercase()),
                _ => None,
            },
            _ => None,
        }
    }

    fn direct_file_syntax(path: &Path) -> bool {
        dos_letter(path, false).is_some()
            && path.file_name().is_some()
            && !path.components().any(|part| match part {
                Component::ParentDir => true,
                Component::Normal(name) => name.to_string_lossy().contains(':'),
                _ => false,
            })
    }

    fn same_direct_path(requested: &Path, canonical: &Path) -> bool {
        dos_letter(requested, false) == dos_letter(canonical, true)
            && requested.components().count() == canonical.components().count()
            && requested
                .components()
                .skip(1)
                .zip(canonical.components().skip(1))
                .all(|(a, b)| {
                    a.as_os_str()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
                })
    }

    fn reject_reparse_or_recall(metadata: &Metadata) -> io::Result<()> {
        if metadata.file_attributes() & REPARSE_OR_RECALL != 0 {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "reparse points and unavailable/on-demand files are not checked",
            ));
        }
        Ok(())
    }

    fn open_candidate(requested: &Path) -> io::Result<(PathBuf, File, u64)> {
        if !direct_file_syntax(requested) || is_duplicate_verification_protected(requested) {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "expected an explicit, unprotected absolute drive-letter file path",
            ));
        }
        let letter = dos_letter(requested, false).ok_or(ErrorKind::InvalidInput)?;
        let mount = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
        // Check the named drive only: DRIVE_REMOVABLE or DRIVE_FIXED, never a mapped share.
        if !matches!(unsafe { GetDriveTypeW(mount.as_ptr()) }, 2 | 3) {
            return Err(Error::new(ErrorKind::InvalidInput, "not a local drive"));
        }

        let metadata = fs::symlink_metadata(requested)?;
        reject_reparse_or_recall(&metadata)?;
        if !metadata.is_file() {
            return Err(Error::new(ErrorKind::InvalidInput, "not a regular file"));
        }
        for parent in requested.ancestors().skip(1) {
            reject_reparse_or_recall(&fs::symlink_metadata(parent)?)?;
        }

        let canonical = fs::canonicalize(requested)?;
        if !same_direct_path(requested, &canonical)
            || is_duplicate_verification_protected(&canonical)
        {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "resolved aliases and protected files are not checked",
            ));
        }

        // Hold a read-only, non-following handle without write/delete sharing through verification.
        // The verifier clones these handles and does not reopen candidate paths.
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&canonical)?;
        let metadata = file.metadata()?;
        reject_reparse_or_recall(&metadata)?;
        if !metadata.is_file() {
            return Err(Error::new(ErrorKind::InvalidInput, "not a regular file"));
        }
        Ok((canonical, file, metadata.len()))
    }

    pub(crate) fn review(paths: &[PathBuf]) -> Result<DuplicateReview, String> {
        if !(2..=MAX_ARGUMENTS).contains(&paths.len()) {
            return Err(format!("اختار من ملفين لحد {MAX_ARGUMENTS} ملف محلي"));
        }
        let mut entries = Vec::new();
        let mut handles = FxHashMap::default();
        let mut argument_numbers = FxHashMap::default();
        let mut physical_ids = FxHashSet::default();
        let mut rejected = Vec::new();
        for (i, path) in paths.iter().enumerate() {
            match open_candidate(path).and_then(|(path, file, size)| {
                let id = handle_file_id(&file)?;
                if handles.contains_key(&path) || !physical_ids.insert(id) {
                    return Err(Error::new(
                        ErrorKind::InvalidInput,
                        "same file or hard-link alias",
                    ));
                }
                Ok((path, file, size))
            }) {
                Ok((path, file, size_bytes)) => {
                    argument_numbers.insert(path.clone(), i + 1);
                    handles.insert(path.clone(), file);
                    entries.push(IndexedFileEntry {
                        path,
                        name: String::new(),
                        size_bytes,
                        mtime_secs: 0,
                        parent_frn: 0,
                        category: SmartFileCategory::DuplicateCopy,
                    });
                }
                Err(error) => rejected.push(RejectedInput {
                    input_number: i + 1,
                    reason: error.to_string(),
                }),
            }
        }
        let too_small = entries
            .iter()
            .filter(|file| file.size_bytes < MIN_TRACKED_FILE_BYTES)
            .count();
        let (groups, coverage) = verify_open_duplicate_candidates(&entries, &handles);
        let groups = groups
            .into_iter()
            .map(|group| {
                let mut input_numbers: Vec<_> = group
                    .paths
                    .iter()
                    .filter_map(|path| argument_numbers.get(path).copied())
                    .collect();
                input_numbers.sort_unstable();
                MatchGroup {
                    input_numbers,
                    logical_bytes_per_file: group.file_size,
                }
            })
            .collect();
        Ok(DuplicateReview {
            groups,
            rejected,
            accepted_inputs: entries.len(),
            below_minimum: too_small,
            above_maximum: coverage.large_candidates_skipped,
            unverified: coverage.unverified_candidates,
            limit_reached: coverage.limit_reached,
        })
    }

    pub(crate) fn run(args: &[String]) -> i32 {
        const SCOPE: &str =
            "Main file data stream only; alternate NTFS streams and file metadata are not compared.";
        if !(2..=MAX_ARGUMENTS).contains(&args.len()) {
            eprintln!("Usage: fadda --verify-duplicates <ABS_FILE> <ABS_FILE> [...]");
            eprintln!("Name 2–{MAX_ARGUMENTS} individual files on local drives.");
            eprintln!("{SCOPE}");
            return 2;
        }
        let paths: Vec<_> = args.iter().map(|arg| PathBuf::from(arg.as_str())).collect();
        let result = match review(&paths) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("{error}");
                return 2;
            }
        };
        for rejected in &result.rejected {
            eprintln!(
                "Argument #{} was not verified: {}",
                rejected.input_number, rejected.reason
            );
        }
        println!(
            "Confirmed main file data matches (review only): {} group(s)",
            result.groups.len()
        );
        println!("Scope: {SCOPE}");
        println!(
            "Coverage: explicit files only; {}–{} MiB per file; \
             rejected={}, below_minimum={}, above_maximum={}, unverified={}, limit_reached={}.",
            MIN_TRACKED_FILE_BYTES / (1024 * 1024),
            DUPLICATE_MAX_FILE_BYTES / (1024 * 1024),
            result.rejected.len(),
            result.below_minimum,
            result.above_maximum,
            result.unverified,
            result.limit_reached,
        );
        for (i, group) in result.groups.iter().enumerate() {
            println!(
                "Group {}: argument numbers {:?}, {} main-stream bytes per file",
                i + 1,
                group.input_numbers,
                group.logical_bytes_per_file,
            );
        }
        if result.accepted_inputs >= 2 {
            0
        } else {
            2
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn refuses_relative_unc_ads_and_parent_segments_without_io() {
            for input in [
                "relative.bin",
                r"C:relative.bin",
                r"\\server\share\copy.bin",
                r"\\?\C:\copy.bin",
                r"C:\dir\..\copy.bin",
                r"C:\dir\copy.bin:stream",
                r"C:\",
            ] {
                assert!(!direct_file_syntax(Path::new(input)));
            }
            assert!(direct_file_syntax(Path::new(r"C:\dir\copy.bin")));
        }

        #[test]
        fn canonical_path_must_keep_the_drive_and_every_component() {
            let p = Path::new(r"c:\Dir\copy.bin");
            assert!(same_direct_path(p, Path::new(r"\\?\C:\Dir\copy.bin")));
            assert!(!same_direct_path(p, Path::new(r"\\?\D:\Dir\copy.bin")));
            assert!(!same_direct_path(p, Path::new(r"\\?\C:\Other\copy.bin")));
        }
    }
}

#[cfg(windows)]
pub(crate) use windows::{review, run};
