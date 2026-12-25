//! Narrow read-only AppMove source admission for alternate NTFS data streams.
//! The mover copies unnamed byte streams, not named streams. Unknown stream
//! evidence must not authorize staging, swap or source cleanup. These path
//! observations are NOT an atomic snapshot or race-proof source-handle binding.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StreamRefusal {
    NamedData,
    Unverified,
}

impl StreamRefusal {
    pub(crate) fn message_ar(self) -> &'static str {
        match self {
            Self::NamedData => "المصدر فيه بيانات NTFS إضافية لا ينقلها فضّي حالياً.",
            Self::Unverified => "ما قدرناش نتأكد إن المصدر خالي من بيانات NTFS إضافية.",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ObjectKind {
    File,
    Directory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Observation {
    UnnamedData,
    NamedData,
    End,
    Unknown,
}

const ERROR_HANDLE_EOF: i32 = 38;

fn end_or_unknown(error: Option<i32>) -> Observation {
    if error == Some(ERROR_HANDLE_EOF) {
        Observation::End
    } else {
        Observation::Unknown
    }
}

fn classify_stream_name(units: &[u16]) -> Observation {
    // WIN32_FIND_STREAM_DATA name is NUL-terminated :streamname:$streamtype.
    // Inspect only bounded name units; no stream payload or name is retained
    // or reported. Malformed/unexpected observations never admit a move.
    const DEFAULT_DATA: &[u16] = &[58, 58, 36, 68, 65, 84, 65]; // ::$DATA
    const DATA_SUFFIX: &[u16] = &[58, 36, 68, 65, 84, 65]; // :$DATA
    let Some(end) = units.iter().position(|u| *u == 0) else {
        return Observation::Unknown;
    };
    let name = &units[..end];
    if name == DEFAULT_DATA {
        Observation::UnnamedData
    } else if name.len() > DEFAULT_DATA.len()
        && name.first() == Some(&58)
        && name.ends_with(DATA_SUFFIX)
    {
        Observation::NamedData
    } else {
        Observation::Unknown
    }
}

fn admit_observations(
    kind: ObjectKind,
    first: Observation,
    next: Option<Observation>,
) -> Result<(), StreamRefusal> {
    use Observation::*;
    if first == NamedData || next == Some(NamedData) {
        return Err(StreamRefusal::NamedData);
    }
    match (kind, first, next) {
        // Files always have an unnamed $DATA stream, even if zero bytes.
        (ObjectKind::File, UnnamedData, Some(End)) => Ok(()),
        // Directories have no unnamed $DATA stream; first EOF means no streams.
        (ObjectKind::Directory, End, None) => Ok(()),
        // Missing file default, unexpected directory default, API error, or
        // successful extra/malformed record is not proof of no named streams.
        _ => Err(StreamRefusal::Unverified),
    }
}

#[cfg(windows)]
fn observe_path(path: &std::path::Path, kind: ObjectKind) -> Result<(), StreamRefusal> {
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    struct FindStreamData {
        stream_size: i64,
        stream_name: [u16; 296], // MAX_PATH + 36, documented WIN32_FIND_STREAM_DATA.
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn FindFirstStreamW(
            name: *const u16,
            info_level: i32,
            data: *mut c_void,
            flags: u32,
        ) -> isize;
        fn FindNextStreamW(handle: isize, data: *mut c_void) -> i32;
        fn FindClose(handle: isize) -> i32;
    }
    if !path.is_absolute() {
        return Err(StreamRefusal::Unverified);
    }
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.is_empty() || wide.contains(&0) || wide.len() > 32767 {
        return Err(StreamRefusal::Unverified);
    }
    wide.push(0);
    let mut data = FindStreamData {
        stream_size: 0,
        stream_name: [0; 296],
    };
    // SAFETY: fully initialized documented fixed structure, live NUL-terminated
    // wide pathname, standard information level (0) and reserved flags zero.
    let handle = unsafe {
        FindFirstStreamW(
            wide.as_ptr(),
            0,
            (&mut data as *mut FindStreamData).cast(),
            0,
        )
    };
    if handle == -1 {
        return admit_observations(
            kind,
            end_or_unknown(io::Error::last_os_error().raw_os_error()),
            None,
        );
    }
    let first = classify_stream_name(&data.stream_name);
    // Only one additional observation is necessary. Any named stream is
    // already a refusal, even if its length is zero. A directory first record
    // cannot be an ordinary un-named data stream.
    let next = if kind == ObjectKind::File && first == Observation::UnnamedData {
        data = FindStreamData {
            stream_size: 0,
            stream_name: [0; 296],
        };
        // SAFETY: handle was returned by FindFirstStreamW and is still open.
        let ok = unsafe { FindNextStreamW(handle, (&mut data as *mut FindStreamData).cast()) };
        Some(if ok == 0 {
            end_or_unknown(io::Error::last_os_error().raw_os_error())
        } else {
            classify_stream_name(&data.stream_name)
        })
    } else {
        None
    };
    let result = admit_observations(kind, first, next);
    // SAFETY: search handle is closed exactly once, including refused entries.
    if unsafe { FindClose(handle) } == 0 && result.is_ok() {
        return Err(StreamRefusal::Unverified);
    }
    result
}

#[cfg(windows)]
fn ordinary_kind(path: &std::path::Path) -> Result<ObjectKind, StreamRefusal> {
    use std::os::windows::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(path).map_err(|_| StreamRefusal::Unverified)?;
    // Never deliberately follow reparse entries for this census. We cannot
    // establish that such an unsupported entry has no extra named data.
    if meta.file_type().is_symlink() || meta.file_attributes() & 0x400 != 0 {
        return Err(StreamRefusal::Unverified);
    }
    if meta.is_dir() {
        Ok(ObjectKind::Directory)
    } else if meta.is_file() {
        Ok(ObjectKind::File)
    } else {
        Err(StreamRefusal::Unverified)
    }
}

/// Read-only path census of the selected ordinary source tree. Fail closed if
/// any entry cannot be examined. DFS iterator stack retains only ancestor
/// directory handles, not the source's entire file list or stream payloads.
#[cfg(windows)]
pub(crate) fn require_no_named_data_streams(root: &std::path::Path) -> Result<(), StreamRefusal> {
    if ordinary_kind(root)? != ObjectKind::Directory {
        return Err(StreamRefusal::Unverified);
    }
    observe_path(root, ObjectKind::Directory)?;
    let mut directories = vec![std::fs::read_dir(root).map_err(|_| StreamRefusal::Unverified)?];
    while let Some(directory) = directories.last_mut() {
        let Some(entry) = directory.next() else {
            directories.pop();
            continue;
        };
        let path = entry.map_err(|_| StreamRefusal::Unverified)?.path();
        let kind = ordinary_kind(&path)?;
        observe_path(&path, kind)?;
        if kind == ObjectKind::Directory {
            directories.push(std::fs::read_dir(&path).map_err(|_| StreamRefusal::Unverified)?);
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub(crate) fn require_no_named_data_streams(_root: &std::path::Path) -> Result<(), StreamRefusal> {
    // Same-PC AppMove uses Windows NTFS junctions; other hosts cannot attest
    // the required NTFS source state.
    Err(StreamRefusal::Unverified)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admission_requires_known_no_named_streams() {
        use ObjectKind::*;
        use Observation::*;
        let cases = [
            (File, UnnamedData, Some(End), Ok(())),
            (Directory, End, None, Ok(())),
            (
                File,
                UnnamedData,
                Some(NamedData),
                Err(StreamRefusal::NamedData),
            ),
            (Directory, NamedData, None, Err(StreamRefusal::NamedData)),
            (File, NamedData, None, Err(StreamRefusal::NamedData)),
            (File, End, None, Err(StreamRefusal::Unverified)),
            (File, UnnamedData, None, Err(StreamRefusal::Unverified)),
            (
                Directory,
                UnnamedData,
                Some(End),
                Err(StreamRefusal::Unverified),
            ),
            (
                File,
                UnnamedData,
                Some(UnnamedData),
                Err(StreamRefusal::Unverified),
            ),
            (Directory, Unknown, None, Err(StreamRefusal::Unverified)),
            (File, Unknown, None, Err(StreamRefusal::Unverified)),
            (
                File,
                UnnamedData,
                Some(Unknown),
                Err(StreamRefusal::Unverified),
            ),
            (Directory, End, Some(End), Err(StreamRefusal::Unverified)),
        ];
        for (kind, first, next, expected) in cases {
            assert_eq!(admit_observations(kind, first, next), expected);
        }
        assert_eq!(end_or_unknown(Some(38)), End);
        for err in [None, Some(5), Some(87), Some(2), Some(234)] {
            assert_eq!(end_or_unknown(err), Unknown);
        }
        let unnamed: Vec<u16> = "::$DATA\0".encode_utf16().collect();
        let named: Vec<u16> = ":fixture:$DATA\0".encode_utf16().collect();
        assert_eq!(classify_stream_name(&unnamed), UnnamedData);
        assert_eq!(classify_stream_name(&named), Observation::NamedData);
        for malformed in ["", "::", ":fixture:$INDEX_ALLOCATION", "::$DATAextra"] {
            let units: Vec<u16> = malformed.encode_utf16().chain(Some(0)).collect();
            assert_eq!(classify_stream_name(&units), Unknown);
        }
        assert_eq!(
            classify_stream_name(&"::$DATA".encode_utf16().collect::<Vec<_>>()),
            Unknown
        );
        assert_eq!(classify_stream_name(&[0; 296]), Unknown);
        // No size threshold: even the metadata record for a zero-length
        // named stream cannot authorize an unnamed-only copy.
        assert!(StreamRefusal::NamedData
            .message_ar()
            .contains("بيانات NTFS إضافية"));
        assert!(StreamRefusal::Unverified
            .message_ar()
            .contains("ما قدرناش نتأكد"));
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires exact standard hosted Windows runner with fresh ordinary temp ADS fixture"]
    fn hosted_owned_ads_metadata_is_refused_without_copy_or_mutation() {
        use std::fs::{self, OpenOptions};
        use std::os::windows::fs::MetadataExt;
        use std::path::{Component, Path, PathBuf, Prefix};
        use std::time::{SystemTime, UNIX_EPOCH};
        assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
        assert_eq!(std::env::var("RUNNER_OS").as_deref(), Ok("Windows"));
        assert_eq!(
            std::env::var("FADDA_STREAM_RUNNER_ENVIRONMENT").as_deref(),
            Ok("github-hosted")
        );
        assert_eq!(
            std::env::var("GITHUB_REF").as_deref(),
            Ok("refs/heads/dot/fadda-appmove-ads-admission-review-20261225")
        );
        let run = std::env::var("GITHUB_RUN_ID").expect("hosted run id");
        let attempt = std::env::var("GITHUB_RUN_ATTEMPT").expect("hosted attempt");
        for item in [&run, &attempt] {
            assert!(
                !item.is_empty() && item.len() <= 32 && item.bytes().all(|b| b.is_ascii_digit())
            );
        }
        fn disk(path: &Path, verbatim: bool) -> u8 {
            match path.components().next() {
                Some(Component::Prefix(p)) => match p.kind() {
                    Prefix::Disk(d) => d.to_ascii_uppercase(),
                    Prefix::VerbatimDisk(d) if verbatim => d.to_ascii_uppercase(),
                    _ => panic!("fixture requires ordinary drive-letter path"),
                },
                _ => panic!("fixture needs disk prefix"),
            }
        }
        fn ordinary_dir(path: &Path) {
            let meta =
                fs::symlink_metadata(path).expect("owned ordinary fixture directory metadata");
            assert!(meta.is_dir() && meta.file_attributes() & 0x400 == 0);
        }
        fn fresh(parent: &Path, canonical_parent: &Path, leaf: &str) -> (PathBuf, PathBuf) {
            let child = parent.join(leaf);
            fs::create_dir(&child).expect("exclusive new owned fixture directory");
            ordinary_dir(&child);
            let canonical = fs::canonicalize(&child).unwrap();
            assert_eq!(canonical.parent(), Some(canonical_parent));
            (child, canonical)
        }
        fn create_empty_fixture_stream(path: &Path) {
            // Fixed synthetic stream name on an explicitly owned ordinary
            // fixture leaf. Only create zero-length metadata; never read ADS bytes.
            let mut name = path.as_os_str().to_os_string();
            name.push(":fadda_metadata_fixture");
            let stream = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(PathBuf::from(name))
                .expect("fixture filesystem must support the exact new synthetic ADS");
            drop(stream);
        }
        let temp = PathBuf::from(std::env::var_os("RUNNER_TEMP").expect("hosted runner temp"));
        assert!(temp.is_absolute());
        let drive = disk(&temp, false);
        let system = std::env::var("SystemDrive").unwrap();
        let b = system.as_bytes();
        assert!(b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':');
        assert!(drive != b'C' && drive != b[0].to_ascii_uppercase());
        let mut components = temp.components();
        assert!(matches!(components.next(), Some(Component::Prefix(_))));
        assert!(matches!(components.next(), Some(Component::RootDir)));
        let mut count = 0;
        for component in components {
            assert!(matches!(component, Component::Normal(_)));
            count += 1;
        }
        assert!(count > 0);
        for ancestor in temp.ancestors() {
            ordinary_dir(ancestor);
        }
        let canonical_temp = fs::canonicalize(&temp).unwrap();
        assert_eq!(disk(&canonical_temp, true), drive);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let name = format!(
            "fadda-appmove-ads-metadata-{run}-{attempt}-{}-{nonce}",
            std::process::id()
        );
        let (root, canonical_root) = fresh(&temp, &canonical_temp, &name);

        let (normal, canonical_normal) = fresh(&root, &canonical_root, "ordinary");
        let (empty, _) = fresh(&normal, &canonical_normal, "empty-directory");
        assert!(fs::read_dir(&empty).unwrap().next().is_none());
        let ordinary = normal.join("ordinary.bin");
        drop(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&ordinary)
                .unwrap(),
        );
        assert_eq!(require_no_named_data_streams(&normal), Ok(()));
        assert_eq!(crate::measure_dir(&normal), (0, 1));

        let (file_case, _) = fresh(&root, &canonical_root, "file-case");
        let file = file_case.join("ordinary.bin");
        drop(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&file)
                .unwrap(),
        );
        assert_eq!(require_no_named_data_streams(&file_case), Ok(()));
        let before_file = crate::measure_dir(&file_case);
        create_empty_fixture_stream(&file);
        assert_eq!(crate::measure_dir(&file_case), before_file);
        assert_eq!(fs::metadata(&file).unwrap().len(), 0);
        assert_eq!(
            require_no_named_data_streams(&file_case),
            Err(StreamRefusal::NamedData)
        );

        let (dir_case, canonical_dir_case) = fresh(&root, &canonical_root, "nested-dir-case");
        let (nested, _) = fresh(&dir_case, &canonical_dir_case, "child");
        let leaf = nested.join("ordinary.bin");
        drop(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&leaf)
                .unwrap(),
        );
        assert_eq!(require_no_named_data_streams(&dir_case), Ok(()));
        let before_dir = crate::measure_dir(&dir_case);
        create_empty_fixture_stream(&nested);
        assert_eq!(crate::measure_dir(&dir_case), before_dir);
        assert_eq!(
            require_no_named_data_streams(&dir_case),
            Err(StreamRefusal::NamedData)
        );

        let (root_stream, _) = fresh(&root, &canonical_root, "root-dir-case");
        assert_eq!(require_no_named_data_streams(&root_stream), Ok(()));
        assert_eq!(crate::measure_dir(&root_stream), (0, 0));
        create_empty_fixture_stream(&root_stream);
        assert_eq!(crate::measure_dir(&root_stream), (0, 0));
        assert_eq!(
            require_no_named_data_streams(&root_stream),
            Err(StreamRefusal::NamedData)
        );
        assert_eq!(
            require_no_named_data_streams(&root.join("absent")),
            Err(StreamRefusal::Unverified)
        );
        assert_eq!(require_no_named_data_streams(&normal), Ok(()));
        // No actual AppMove, junction, copy, device, payload recovery or
        // cleanup is invoked. Runner disposal handles this tiny synthetic tree.
        println!("APPMOVE_ADS_METADATA_FIXTURE_PASS ordinary_empty_seen=true file_zero_stream_refused=true nested_directory_stream_refused=true root_stream_refused=true missing_source_refused=true unnamed_counts_unchanged=true source_copies=0 actual_appmove=false volume_type_not_measured=true");
    }
}
