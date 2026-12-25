//! Read-only preview of three configured current-user known-folder paths.
//! This observes path strings only: no filesystem, count, identity, consent,
//! source inclusion, or destination authority is inferred from the result.

use crate::archive_path_reader::{compact_summary, ArchivePathCommand, ArchivePathRow, PathReader};
use std::fmt;

pub(crate) const ARCHIVE_SOURCE_LABELS: [&str; 3] = ["المستندات", "سطح المكتب", "الصور"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArchiveSourcePathIssue {
    ProviderUnavailable,
    LookupFailed,
    InvalidText,
    UnsupportedSyntax,
}

#[derive(Clone, PartialEq, Eq)]
pub enum ArchiveSourcePathObservation {
    ResolvedPathOnly(String),
    Unresolved(ArchiveSourcePathIssue),
}

// Resolved paths are local UI data; do not expose them through debug logs.
impl fmt::Debug for ArchiveSourcePathObservation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ResolvedPathOnly(_) => f.write_str("ResolvedPathOnly(<local path>)"),
            Self::Unresolved(issue) => f.debug_tuple("Unresolved").field(issue).finish(),
        }
    }
}

impl ArchiveSourcePathObservation {
    pub(crate) fn display_path(&self) -> Option<&str> {
        match self {
            Self::ResolvedPathOnly(path) => Some(path),
            Self::Unresolved(_) => None,
        }
    }

    pub(crate) fn status_ar(&self) -> &'static str {
        match self {
            Self::ResolvedPathOnly(_) => "المسار معروف فقط؛ الملفات ما اتحصرتش.",
            Self::Unresolved(ArchiveSourcePathIssue::ProviderUnavailable) => {
                "مراجعة المسارات غير متاحة."
            }
            Self::Unresolved(ArchiveSourcePathIssue::LookupFailed) => "تعذّر تحديد المسار.",
            Self::Unresolved(ArchiveSourcePathIssue::InvalidText) => "تعذّر عرض المسار بدقة.",
            Self::Unresolved(ArchiveSourcePathIssue::UnsupportedSyntax) => {
                "صيغة المسار مش مدعومة للمراجعة."
            }
        }
    }
}

pub type ArchiveSourcePaths = [ArchiveSourcePathObservation; 3];

pub(crate) fn unresolved_rows(issue: ArchiveSourcePathIssue) -> ArchiveSourcePaths {
    std::array::from_fn(|_| ArchiveSourcePathObservation::Unresolved(issue))
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SourceKind {
    Documents,
    Desktop,
    Pictures,
}

#[cfg(any(windows, test))]
const SOURCE_KINDS: [SourceKind; 3] = [
    SourceKind::Documents,
    SourceKind::Desktop,
    SourceKind::Pictures,
];

#[cfg(any(windows, test))]
const MAX_PATH_UNITS: usize = 32_767;

#[cfg(any(windows, test))]
fn classify_observed_path(units: &[u16]) -> ArchiveSourcePathObservation {
    use ArchiveSourcePathIssue::*;
    use ArchiveSourcePathObservation::*;
    if units.is_empty() || units.len() > MAX_PATH_UNITS {
        return Unresolved(InvalidText);
    }
    let Ok(path) = String::from_utf16(units) else {
        return Unresolved(InvalidText);
    };
    // Strict lexical display scope, not actual localness or existence. A drive
    // may be mapped to a remote location. Do not query or normalize the path.
    let b = path.as_bytes();
    if b.len() < 4
        || !b[0].is_ascii_alphabetic()
        || b[1] != b':'
        || b[2] != b'\\'
        || path[3..].split('\\').any(|part| {
            part.is_empty()
                || part == "."
                || part == ".."
                || part.ends_with([' ', '.'])
                || part
                    .chars()
                    .any(|c| c.is_control() || "<>:\"/|?*".contains(c))
        })
    {
        return Unresolved(UnsupportedSyntax);
    }
    ResolvedPathOnly(path)
}

#[cfg(any(windows, test))]
fn observe_with(
    mut lookup: impl FnMut(SourceKind) -> Result<Vec<u16>, ArchiveSourcePathIssue>,
) -> ArchiveSourcePaths {
    SOURCE_KINDS.map(|kind| match lookup(kind) {
        Ok(units) => classify_observed_path(&units),
        Err(issue) => ArchiveSourcePathObservation::Unresolved(issue),
    })
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::{ffi::c_void, ptr};
    use windows::core::{GUID, HRESULT};
    use windows::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Pictures, KF_FLAG_DONT_VERIFY,
    };

    // The documented raw signature exposes the allocated output even if the
    // HRESULT is a failure. Always release a returned non-null allocation.
    #[link(name = "shell32")]
    extern "system" {
        #[link_name = "SHGetKnownFolderPath"]
        fn known_folder_path(
            folder: *const GUID,
            flags: u32,
            token: *mut c_void,
            out: *mut *mut u16,
        ) -> HRESULT;
    }

    struct ComOwned;

    impl Drop for ComOwned {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    struct OwnedPath(*mut u16);

    impl Drop for OwnedPath {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CoTaskMemFree(Some(self.0.cast())) };
            }
        }
    }

    fn lookup(kind: SourceKind) -> Result<Vec<u16>, ArchiveSourcePathIssue> {
        let folder = match kind {
            SourceKind::Documents => FOLDERID_Documents,
            SourceKind::Desktop => FOLDERID_Desktop,
            SourceKind::Pictures => FOLDERID_Pictures,
        };
        let mut raw = ptr::null_mut();
        // NULL = current user, DONT_VERIFY only: no default or create flags,
        // no existence check or fallback. No access to the returned path.
        let hr = unsafe {
            known_folder_path(
                &folder,
                KF_FLAG_DONT_VERIFY.0 as u32,
                ptr::null_mut(),
                &mut raw,
            )
        };
        let owned = OwnedPath(raw);
        if hr.is_err() || owned.0.is_null() {
            return Err(ArchiveSourcePathIssue::LookupFailed);
        }
        // Success returns a null-terminated string. Refuse excessive length
        // rather than truncate or lossily reconstruct the configured path.
        let mut len = 0;
        while len <= MAX_PATH_UNITS && unsafe { *owned.0.add(len) } != 0 {
            len += 1;
        }
        if len > MAX_PATH_UNITS {
            return Err(ArchiveSourcePathIssue::InvalidText);
        }
        Ok(unsafe { std::slice::from_raw_parts(owned.0, len) }.to_vec())
    }

    pub(crate) fn observe_native_archive_source_paths() -> ArchiveSourcePaths {
        if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .is_err()
        {
            return unresolved_rows(ArchiveSourcePathIssue::ProviderUnavailable);
        }
        let _com = ComOwned;
        observe_with(lookup)
    }
}

#[cfg(windows)]
pub(crate) use native::observe_native_archive_source_paths;

#[derive(Debug, Clone, Default)]
pub(crate) struct ArchiveSourcePathReview {
    next_id: u64,
    phase: ReviewPhase,
    viewer: Option<ArchivePathViewer>,
}

#[derive(Debug, Clone)]
pub(crate) struct ArchivePathViewer {
    pub(crate) request_id: u64,
    pub(crate) row: ArchivePathRow,
    pub(crate) reader: PathReader,
}

#[derive(Debug, Clone, Default)]
enum ReviewPhase {
    #[default]
    Unrequested,
    Pending(u64),
    Received {
        request_id: u64,
        rows: ArchiveSourcePaths,
    },
    Unavailable,
}

impl ArchiveSourcePathReview {
    pub(crate) fn pending(&self) -> bool {
        matches!(self.phase, ReviewPhase::Pending(_))
    }

    pub(crate) fn started(&self) -> bool {
        !matches!(self.phase, ReviewPhase::Unrequested)
    }

    pub(crate) fn rows(&self) -> Option<&ArchiveSourcePaths> {
        match &self.phase {
            ReviewPhase::Received { rows, .. } => Some(rows),
            _ => None,
        }
    }

    pub(crate) fn received_generation(&self) -> Option<u64> {
        match self.phase {
            ReviewPhase::Received { request_id, .. } => Some(request_id),
            _ => None,
        }
    }

    pub(crate) fn viewer(&self) -> Option<&ArchivePathViewer> {
        self.viewer.as_ref()
    }

    pub(crate) fn can_reader_action(
        &self,
        request_id: u64,
        row: ArchivePathRow,
        page: Option<usize>,
        command: ArchivePathCommand,
    ) -> bool {
        if self.received_generation() != Some(request_id) {
            return false;
        }
        let Some(raw) = self
            .rows()
            .and_then(|rows| rows[row.index()].display_path())
        else {
            return false;
        };
        if command == ArchivePathCommand::Open {
            return page.is_none()
                && self.viewer.as_ref().is_none_or(|viewer| viewer.row != row)
                && compact_summary(raw).is_some();
        }
        let Some(viewer) = self.viewer.as_ref().filter(|viewer| {
            viewer.request_id == request_id
                && viewer.row == row
                && Some(viewer.reader.current()) == page
        }) else {
            return false;
        };
        command == ArchivePathCommand::Close || viewer.reader.target(command).is_some()
    }

    #[cfg(any(windows, test))]
    pub(crate) fn reader_action(
        &mut self,
        request_id: u64,
        row: ArchivePathRow,
        page: Option<usize>,
        command: ArchivePathCommand,
    ) -> bool {
        if !self.can_reader_action(request_id, row, page, command) {
            return false;
        }
        match command {
            ArchivePathCommand::Open => {
                let Some(reader) = self
                    .rows()
                    .and_then(|rows| rows[row.index()].display_path())
                    .and_then(PathReader::new)
                else {
                    return false;
                };
                self.viewer = Some(ArchivePathViewer {
                    request_id,
                    row,
                    reader,
                });
                true
            }
            ArchivePathCommand::Close => {
                self.viewer = None;
                true
            }
            _ => self
                .viewer
                .as_mut()
                .is_some_and(|viewer| viewer.reader.go(command)),
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn disconnect(&mut self) -> bool {
        let pending = self.fail_pending();
        let viewer = self.viewer.take().is_some();
        pending || viewer
    }

    #[cfg(any(windows, test))]
    pub(crate) fn begin(&mut self) -> Option<u64> {
        if self.pending() {
            return None;
        }
        self.viewer = None;
        let Some(id) = self.next_id.checked_add(1) else {
            self.phase = ReviewPhase::Unavailable;
            return None;
        };
        self.next_id = id;
        self.phase = ReviewPhase::Pending(id);
        Some(id)
    }

    pub(crate) fn accept(&mut self, id: u64, rows: ArchiveSourcePaths) -> bool {
        if !matches!(self.phase, ReviewPhase::Pending(active) if active == id) {
            return false;
        }
        self.viewer = None;
        self.phase = ReviewPhase::Received {
            request_id: id,
            rows,
        };
        true
    }

    #[cfg(any(windows, test))]
    pub(crate) fn retire(&mut self) {
        self.viewer = None;
        self.phase = ReviewPhase::Unrequested;
    }

    #[cfg(any(windows, test))]
    pub(crate) fn fail_pending(&mut self) -> bool {
        if !self.pending() {
            return false;
        }
        self.phase = ReviewPhase::Unavailable;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ArchiveSourcePathIssue::*;
    use ArchiveSourcePathObservation::*;

    fn wide(path: &str) -> Vec<u16> {
        path.encode_utf16().collect()
    }

    #[test]
    fn injected_lookup_preserves_three_current_paths_without_fallback() {
        // Fabricated strings only. Never call the native provider in QA.
        let mut calls = Vec::new();
        let rows = observe_with(|kind| {
            calls.push(kind);
            match kind {
                SourceKind::Documents => Ok(wide(r"D:\Synthetic\مستندات")),
                SourceKind::Desktop => Err(LookupFailed),
                SourceKind::Pictures => Ok(wide(r"E:\Synthetic\صور")),
            }
        });
        assert_eq!(calls, SOURCE_KINDS);
        assert_eq!(
            rows,
            [
                ResolvedPathOnly(r"D:\Synthetic\مستندات".into()),
                Unresolved(LookupFailed),
                ResolvedPathOnly(r"E:\Synthetic\صور".into()),
            ]
        );
        for candidate in [
            "",
            "relative",
            r"G:\",
            r"G:relative",
            r"G:\a\..\b",
            r"\\server\share\a",
            r"\\?\G:\a",
            "G:\\trailing.",
            "G:\\trailing ",
            "G:\\a:b",
        ] {
            assert!(matches!(
                classify_observed_path(&wide(candidate)),
                Unresolved(_)
            ));
        }
        assert_eq!(classify_observed_path(&[0xd800]), Unresolved(InvalidText));
        assert_eq!(
            classify_observed_path(&wide(r"C:\Synthetic\plain")),
            ResolvedPathOnly(r"C:\Synthetic\plain".into())
        );
        let debug = format!("{:?}", rows[0]);
        assert!(!debug.contains("Synthetic"));
    }
}
