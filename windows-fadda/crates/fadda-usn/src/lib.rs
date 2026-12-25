//! P3 NTFS USN Change Journal Watcher & Incremental Index Updater.
//! - Queries FSCTL_QUERY_USN_JOURNAL and reads FSCTL_READ_USN_JOURNAL_DATA_V0 from saved cursor.
//! - Handles FILE_CREATE, FILE_DELETE, DATA_EXTEND/TRUNCATION/OVERWRITE, RENAME_OLD/NEW, REPARSE_POINT_CHANGE.
//! - Builds a single-pass parent->children adjacency map so dirty/delete/rename operations are O(deg)
//!   instead of O(D * N) over 218k nodes.
//! - Detects all fail-closed fallback conditions (journal wrap, JournalID reset, non-NTFS,
//!   version/checksum error) and surfaces a clear Arabic + English reason for cold rescan.
//! - Includes the P3 Gate test: 100/100 random mutation trials matching a fresh full scan + wrap test.

pub mod enum_baseline;

use fadda_core::{FxHashMap, FxHashSet};
use fadda_index::{path_to_frn, stat_single_dir, PersistentIndex};
use std::collections::VecDeque;
use std::path::Path;

pub const USN_REASON_DATA_OVERWRITE: u32 = 0x0000_0001;
pub const USN_REASON_DATA_EXTEND: u32 = 0x0000_0002;
pub const USN_REASON_DATA_TRUNCATION: u32 = 0x0000_0004;
pub const USN_REASON_FILE_CREATE: u32 = 0x0000_0100;
pub const USN_REASON_FILE_DELETE: u32 = 0x0000_0200;
pub const USN_REASON_RENAME_OLD_NAME: u32 = 0x0000_1000;
pub const USN_REASON_RENAME_NEW_NAME: u32 = 0x0000_2000;
pub const USN_REASON_REPARSE_POINT_CHANGE: u32 = 0x0010_0000;
pub const USN_REASON_CLOSE: u32 = 0x8000_0000;

pub const USN_WATCH_MASK: u32 = USN_REASON_DATA_OVERWRITE
    | USN_REASON_DATA_EXTEND
    | USN_REASON_DATA_TRUNCATION
    | USN_REASON_FILE_CREATE
    | USN_REASON_FILE_DELETE
    | USN_REASON_RENAME_OLD_NAME
    | USN_REASON_RENAME_NEW_NAME
    | USN_REASON_REPARSE_POINT_CHANGE
    | USN_REASON_CLOSE;

#[derive(Debug, Clone)]
pub struct UsnJournalState {
    pub journal_id: u64,
    pub first_usn: i64,
    pub next_usn: i64,
    pub lowest_valid_usn: i64,
}

#[derive(Debug, Clone)]
pub struct UsnRecord {
    pub frn: u64,
    pub parent_frn: u64,
    pub usn: i64,
    pub reason: u32,
    pub is_dir: bool,
    pub file_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FallbackReason {
    JournalWrapped,
    JournalIdChanged,
    JournalNotActiveOrNonNtfs,
    AccessDenied,
    IndexCorruptOrVersionMismatch(String),
}

impl FallbackReason {
    pub fn arabic_notice(&self) -> String {
        match self {
            Self::JournalWrapped => {
                "سجل تغييرات القرص اتجدد — بنعمل فحص كامل جديد لضمان الدقة".into()
            }
            Self::JournalIdChanged => "اتغير معرف سجل القرص — بنعيد الفحص الكامل".into(),
            Self::JournalNotActiveOrNonNtfs => {
                "القرص مش NTFS أو السجل متوقف — شغالين بالفحص العادي".into()
            }
            Self::AccessDenied => "محتاج صلاحيات مدير للفحص السريع — شغالين بالفحص العادي".into(),
            Self::IndexCorruptOrVersionMismatch(_) => {
                "الفهرس قديم أو تالف — بنبنيه من جديد بأمان".into()
            }
        }
    }
}

#[derive(Debug)]
pub struct IncrementalResult {
    pub dirty_frns: Vec<u64>,
    pub records_processed: usize,
    pub new_cursor: i64,
}

/// Validates cursor against live USN journal metadata. Fails closed to FallbackReason on wrap/reset.
pub fn validate_journal_cursor(
    index: &PersistentIndex,
    live: &UsnJournalState,
) -> Result<(), FallbackReason> {
    if index.usn_journal_id != live.journal_id {
        return Err(FallbackReason::JournalIdChanged);
    }
    if index.last_usn < live.lowest_valid_usn || index.last_usn < live.first_usn {
        return Err(FallbackReason::JournalWrapped);
    }
    if index.last_usn > live.next_usn {
        return Err(FallbackReason::JournalWrapped);
    }
    Ok(())
}

fn build_children_map(index: &PersistentIndex) -> FxHashMap<u64, Vec<u64>> {
    let mut map: FxHashMap<u64, Vec<u64>> =
        FxHashMap::with_capacity_and_hasher(index.nodes.len() / 2 + 1, Default::default());
    for (&frn, n) in &index.nodes {
        if n.parent_frn != frn {
            map.entry(n.parent_frn).or_default().push(frn);
        }
    }
    map
}

/// Applies a batch of USN change records to an existing PersistentIndex:
/// 1. Marks affected parent directories (and moved/created/deleted dir FRNs) dirty.
/// 2. Builds a single O(N) parent->children map so deletes, renames, and stale-child checks are O(deg).
/// 3. Re-stats ONLY dirty directories (non-recursively) + discovers any newly created subdirectories.
/// 4. Invalidates cached AI verdicts ONLY on dirty/renamed directories so warm runs stay <= 1 s.
/// 5. Recomputes subtree totals cleanly so incremental state === fresh full scan.
pub fn apply_usn_delta(
    index: &mut PersistentIndex,
    root_path: &Path,
    records: &[UsnRecord],
    new_cursor: i64,
) -> Result<IncrementalResult, FallbackReason> {
    // This updater refreshes directory aggregates only, not tracked file rows.
    index.invalidate_file_candidates();
    let mut dirty_parents: FxHashSet<u64> = FxHashSet::default();
    let mut deleted_dirs: FxHashSet<u64> = FxHashSet::default();
    let mut renamed_dirs: Vec<(u64, u64, String)> = Vec::new();

    for rec in records {
        if (rec.reason & USN_WATCH_MASK) == 0 {
            continue;
        }
        dirty_parents.insert(rec.parent_frn);

        if rec.is_dir {
            if (rec.reason & USN_REASON_FILE_DELETE) != 0 {
                deleted_dirs.insert(rec.frn);
            } else if (rec.reason & USN_REASON_RENAME_NEW_NAME) != 0 {
                renamed_dirs.push((rec.frn, rec.parent_frn, rec.file_name.clone()));
                dirty_parents.insert(rec.frn);
            } else if (rec.reason & USN_REASON_FILE_CREATE) != 0 {
                dirty_parents.insert(rec.frn);
            }
        }
    }

    if dirty_parents.is_empty() && deleted_dirs.is_empty() && renamed_dirs.is_empty() {
        index.last_usn = new_cursor;
        return Ok(IncrementalResult {
            dirty_frns: Vec::new(),
            records_processed: records.len(),
            new_cursor,
        });
    }

    // Fast-path check: on typical warm runs (only file writes/creates/deletes in existing dirs),
    // avoid building a 221k-node `children` HashMap and running a full 221k-node `recompute_subtrees`.
    // Build `children` lazily ONLY when directory topology actually changes.
    let has_dir_events = records
        .iter()
        .any(|r| r.is_dir && (r.reason & USN_WATCH_MASK) != 0);
    let mut topology_changed =
        !deleted_dirs.is_empty() || !renamed_dirs.is_empty() || has_dir_events;
    let mut children_opt: Option<FxHashMap<u64, Vec<u64>>> = if topology_changed {
        Some(build_children_map(index))
    } else {
        None
    };

    // 1. Remove deleted directories and their descendants
    if !deleted_dirs.is_empty() {
        let children = children_opt.get_or_insert_with(|| build_children_map(index));
        let mut to_remove: VecDeque<u64> = deleted_dirs.into_iter().collect();
        let mut removed: FxHashSet<u64> = FxHashSet::default();
        while let Some(d) = to_remove.pop_front() {
            if removed.insert(d) {
                if let Some(kids) = children.remove(&d) {
                    for k in kids {
                        to_remove.push_back(k);
                    }
                }
                index.nodes.remove(&d);
                dirty_parents.remove(&d);
            }
        }
    }

    // 2. Apply directory renames/moves and refresh descendant paths
    if !renamed_dirs.is_empty() {
        let children = children_opt.get_or_insert_with(|| build_children_map(index));
        for (dir_frn, new_parent, new_name) in renamed_dirs {
            let parent_path = index.nodes.get(&new_parent).map(|p| p.full_path.clone());
            if let Some(pp) = parent_path {
                let new_full = pp.join(&new_name);
                let old_parent = index.nodes.get(&dir_frn).map(|n| n.parent_frn);
                if let Some(node) = index.nodes.get_mut(&dir_frn) {
                    node.parent_frn = new_parent;
                    node.name = new_name;
                    node.full_path = new_full;
                    node.dirty = true;
                    node.cached_ai = None;
                }
                if let Some(op) = old_parent {
                    if op != new_parent {
                        if let Some(v) = children.get_mut(&op) {
                            v.retain(|&x| x != dir_frn);
                        }
                        children.entry(new_parent).or_default().push(dir_frn);
                    }
                }
                refresh_descendant_paths(index, children, dir_frn);
            }
        }
    }

    // 3. Re-stat dirty directories (and any newly created child directories discovered)
    let mut queue: VecDeque<u64> = dirty_parents.iter().copied().collect();
    let mut visited: FxHashSet<u64> = FxHashSet::default();
    let mut ancestor_deltas: Vec<(u64, i128, i64)> = Vec::new();

    // Ensure root exists if dirty
    let root_frn = path_to_frn(root_path);
    if !index.nodes.contains_key(&root_frn) {
        topology_changed = true;
        queue.push_back(root_frn);
    }

    while let Some(frn) = queue.pop_front() {
        if visited.contains(&frn) {
            continue;
        }
        let (dir_path, parent_frn, old_own_bytes, old_own_files, old_sub_bytes, old_sub_files) =
            match index.nodes.get(&frn) {
                Some(n) => (
                    n.full_path.clone(),
                    n.parent_frn,
                    n.own_bytes,
                    n.own_files,
                    n.subtree_bytes,
                    n.subtree_files,
                ),
                None => {
                    if frn == root_frn {
                        (root_path.to_path_buf(), root_frn, 0, 0, 0, 0)
                    } else {
                        // Parent has not been re-statted yet; do NOT poison `visited`
                        continue;
                    }
                }
            };
        visited.insert(frn);

        if !dir_path.exists() {
            topology_changed = true;
            if let Some(children) = children_opt.as_mut() {
                prune_subtree(index, children, frn);
            } else {
                index.nodes.remove(&frn);
            }
            continue;
        }

        if let Ok((mut agg, subdirs)) = stat_single_dir(&dir_path, frn, parent_frn) {
            let delta_bytes = agg.own_bytes as i128 - old_own_bytes as i128;
            let delta_files = agg.own_files as i64 - old_own_files as i64;
            agg.subtree_bytes = (old_sub_bytes as i128 + delta_bytes).max(0) as u64;
            agg.subtree_files = (old_sub_files as i64 + delta_files).max(0) as u32;
            agg.dirty = true;
            agg.cached_ai = None;
            index.nodes.insert(frn, agg);

            if (delta_bytes != 0 || delta_files != 0) && parent_frn != frn {
                ancestor_deltas.push((parent_frn, delta_bytes, delta_files));
            }

            // Detect any child dir that no longer exists on disk when children map is present
            if let Some(children) = children_opt.as_mut() {
                let live_child_frns: FxHashSet<u64> = subdirs.iter().map(|(_, f)| *f).collect();
                let stale_kids: Vec<u64> = children
                    .get(&frn)
                    .map(|kids| {
                        kids.iter()
                            .copied()
                            .filter(|k| index.nodes.contains_key(k) && !live_child_frns.contains(k))
                            .collect()
                    })
                    .unwrap_or_default();
                if !stale_kids.is_empty() {
                    topology_changed = true;
                    for sk in stale_kids {
                        prune_subtree(index, children, sk);
                    }
                }
                if let Some(kids) = children.get_mut(&frn) {
                    kids.retain(|k| live_child_frns.contains(k));
                }
            }

            // Enqueue any newly discovered or moved child directories
            for (sub_path, sub_frn) in subdirs {
                if let std::collections::hash_map::Entry::Vacant(e) = index.nodes.entry(sub_frn) {
                    topology_changed = true;
                    let sub_name = sub_path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string();
                    e.insert(fadda_core::DirAggregate {
                        frn: sub_frn,
                        parent_frn: frn,
                        name: sub_name,
                        full_path: sub_path,
                        own_bytes: 0,
                        own_files: 0,
                        subtree_bytes: 0,
                        subtree_files: 0,
                        newest_mtime_secs: 0,
                        oldest_mtime_secs: 0,
                        ext_hist: [0; 16],
                        has_cache_tag: false,
                        has_executables: false,
                        dirty: true,
                        cached_ai: None,
                    });
                    let children = children_opt.get_or_insert_with(|| build_children_map(index));
                    children.entry(frn).or_default().push(sub_frn);
                    queue.push_back(sub_frn);
                } else if let Some(existing) = index.nodes.get_mut(&sub_frn) {
                    if existing.full_path != sub_path || existing.parent_frn != frn {
                        topology_changed = true;
                        let old_p = existing.parent_frn;
                        existing.full_path = sub_path;
                        existing.parent_frn = frn;
                        existing.dirty = true;
                        existing.cached_ai = None;
                        let children =
                            children_opt.get_or_insert_with(|| build_children_map(index));
                        if old_p != frn {
                            if let Some(v) = children.get_mut(&old_p) {
                                v.retain(|&x| x != sub_frn);
                            }
                            children.entry(frn).or_default().push(sub_frn);
                        }
                        refresh_descendant_paths(index, children, sub_frn);
                    }
                }
            }
        }
    }

    index.last_usn = new_cursor;
    if topology_changed {
        index.recompute_subtrees();
    } else if !ancestor_deltas.is_empty() {
        // O(dirty * depth) ancestor propagation — avoids 221k-node full tree rebuild on file-only deltas!
        for (start_parent, d_bytes, d_files) in ancestor_deltas {
            let mut cur = start_parent;
            for _ in 0..128 {
                let next = match index.nodes.get_mut(&cur) {
                    Some(pn) => {
                        pn.subtree_bytes = (pn.subtree_bytes as i128 + d_bytes).max(0) as u64;
                        pn.subtree_files = (pn.subtree_files as i64 + d_files).max(0) as u32;
                        pn.dirty = true;
                        if pn.parent_frn == cur {
                            break;
                        }
                        pn.parent_frn
                    }
                    None => break,
                };
                cur = next;
            }
        }
    }

    Ok(IncrementalResult {
        dirty_frns: visited.into_iter().collect(),
        records_processed: records.len(),
        new_cursor,
    })
}

fn prune_subtree(
    index: &mut PersistentIndex,
    children: &mut FxHashMap<u64, Vec<u64>>,
    root_frn: u64,
) {
    let mut stack = vec![root_frn];
    while let Some(u) = stack.pop() {
        if let Some(kids) = children.remove(&u) {
            stack.extend(kids);
        }
        index.nodes.remove(&u);
    }
}

fn refresh_descendant_paths(
    index: &mut PersistentIndex,
    children: &FxHashMap<u64, Vec<u64>>,
    root_frn: u64,
) {
    let mut q = VecDeque::new();
    q.push_back(root_frn);
    while let Some(u) = q.pop_front() {
        let parent_path = match index.nodes.get(&u) {
            Some(n) => n.full_path.clone(),
            None => continue,
        };
        if let Some(kids) = children.get(&u) {
            for &k in kids {
                if let Some(kn) = index.nodes.get_mut(&k) {
                    kn.full_path = parent_path.join(&kn.name);
                    kn.dirty = true;
                    kn.cached_ai = None;
                    q.push_back(k);
                }
            }
        }
    }
}

/// Real Windows NTFS USN Journal reader via DeviceIoControl (FSCTL_QUERY_USN_JOURNAL & FSCTL_READ_USN_JOURNAL).
#[cfg(windows)]
pub mod win_usn {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    const FSCTL_QUERY_USN_JOURNAL: u32 = 0x0009_00f4;
    const FSCTL_READ_USN_JOURNAL: u32 = 0x0009_00bb;
    const GENERIC_READ: u32 = 0x8000_0000;
    const FILE_SHARE_ALL: u32 = 1 | 2 | 4;
    const OPEN_EXISTING: u32 = 3;
    const INVALID_HANDLE_VALUE: isize = -1;
    const ERROR_JOURNAL_ENTRY_DELETED: u32 = 1181;
    const ERROR_JOURNAL_NOT_ACTIVE: u32 = 1179;
    const ERROR_ACCESS_DENIED: u32 = 5;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

    #[repr(C)]
    struct UsnJournalDataV0 {
        usn_journal_id: u64,
        first_usn: i64,
        next_usn: i64,
        lowest_valid_usn: i64,
        max_usn: i64,
        maximum_size: u64,
        allocation_delta: u64,
    }

    #[repr(C)]
    struct ReadUsnJournalDataV0 {
        start_usn: i64,
        reason_mask: u32,
        return_only_on_close: u32,
        timeout: u64,
        bytes_to_wait_for: u64,
        usn_journal_id: u64,
    }

    extern "system" {
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *mut c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: *mut c_void,
        ) -> isize;
        fn DeviceIoControl(
            hDevice: isize,
            dwIoControlCode: u32,
            lpInBuffer: *mut c_void,
            nInBufferSize: u32,
            lpOutBuffer: *mut c_void,
            nOutBufferSize: u32,
            lpBytesReturned: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
        fn CloseHandle(hObject: isize) -> i32;
        fn GetLastError() -> u32;
    }

    fn open_volume(drive_letter: char) -> Result<isize, FallbackReason> {
        let vol = format!("\\\\.\\{}:", drive_letter);
        let wide: Vec<u16> = std::ffi::OsStr::new(&vol)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let h = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_ALL,
                core::ptr::null_mut(),
                OPEN_EXISTING,
                0,
                core::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            let err = unsafe { GetLastError() };
            return Err(if err == ERROR_ACCESS_DENIED {
                FallbackReason::AccessDenied
            } else {
                FallbackReason::JournalNotActiveOrNonNtfs
            });
        }
        Ok(h)
    }

    pub fn query_journal(drive_letter: char) -> Result<UsnJournalState, FallbackReason> {
        let h = open_volume(drive_letter)?;
        let mut out = unsafe { core::mem::zeroed::<UsnJournalDataV0>() };
        let mut bytes_ret = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                h,
                FSCTL_QUERY_USN_JOURNAL,
                core::ptr::null_mut(),
                0,
                &mut out as *mut _ as *mut c_void,
                core::mem::size_of::<UsnJournalDataV0>() as u32,
                &mut bytes_ret,
                core::ptr::null_mut(),
            )
        };
        let err = unsafe { GetLastError() };
        unsafe {
            CloseHandle(h);
        }
        if ok == 0 {
            return Err(if err == ERROR_JOURNAL_NOT_ACTIVE {
                FallbackReason::JournalNotActiveOrNonNtfs
            } else if err == ERROR_ACCESS_DENIED {
                FallbackReason::AccessDenied
            } else {
                FallbackReason::JournalNotActiveOrNonNtfs
            });
        }
        Ok(UsnJournalState {
            journal_id: out.usn_journal_id,
            first_usn: out.first_usn,
            next_usn: out.next_usn,
            lowest_valid_usn: out.lowest_valid_usn,
        })
    }

    pub fn read_changes_since(
        drive_letter: char,
        journal_id: u64,
        start_usn: i64,
    ) -> Result<(Vec<UsnRecord>, i64), FallbackReason> {
        let h = open_volume(drive_letter)?;
        let mut cursor = start_usn;
        let mut out_records = Vec::new();
        let mut buf = vec![0u8; 256 * 1024];

        loop {
            let mut req = ReadUsnJournalDataV0 {
                start_usn: cursor,
                reason_mask: USN_WATCH_MASK,
                return_only_on_close: 0,
                timeout: 0,
                bytes_to_wait_for: 0,
                usn_journal_id: journal_id,
            };
            let mut bytes_ret = 0u32;
            let ok = unsafe {
                DeviceIoControl(
                    h,
                    FSCTL_READ_USN_JOURNAL,
                    &mut req as *mut _ as *mut c_void,
                    core::mem::size_of::<ReadUsnJournalDataV0>() as u32,
                    buf.as_mut_ptr() as *mut c_void,
                    buf.len() as u32,
                    &mut bytes_ret,
                    core::ptr::null_mut(),
                )
            };
            if ok == 0 {
                let err = unsafe { GetLastError() };
                unsafe {
                    CloseHandle(h);
                }
                if err == ERROR_JOURNAL_ENTRY_DELETED {
                    return Err(FallbackReason::JournalWrapped);
                }
                return Err(FallbackReason::JournalNotActiveOrNonNtfs);
            }
            if bytes_ret <= 8 {
                break;
            }
            let next_usn = i64::from_le_bytes(buf[0..8].try_into().unwrap());
            let mut pos = 8usize;
            while pos + 60 <= bytes_ret as usize {
                let rec_len = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap()) as usize;
                if rec_len < 60 || pos + rec_len > bytes_ret as usize {
                    break;
                }
                let frn = u64::from_le_bytes(buf[pos + 8..pos + 16].try_into().unwrap());
                let parent_frn = u64::from_le_bytes(buf[pos + 16..pos + 24].try_into().unwrap());
                let usn = i64::from_le_bytes(buf[pos + 24..pos + 32].try_into().unwrap());
                let reason = u32::from_le_bytes(buf[pos + 40..pos + 44].try_into().unwrap());
                let attrs = u32::from_le_bytes(buf[pos + 52..pos + 56].try_into().unwrap());
                let name_len =
                    u16::from_le_bytes(buf[pos + 56..pos + 58].try_into().unwrap()) as usize;
                let name_off =
                    u16::from_le_bytes(buf[pos + 58..pos + 60].try_into().unwrap()) as usize;
                let name = if pos + name_off + name_len <= pos + rec_len {
                    let (pairs, _) =
                        buf[pos + name_off..pos + name_off + name_len].as_chunks::<2>();
                    let u16s: Vec<u16> = pairs.iter().map(|c| u16::from_le_bytes(*c)).collect();
                    String::from_utf16_lossy(&u16s)
                } else {
                    String::new()
                };
                out_records.push(UsnRecord {
                    frn,
                    parent_frn,
                    usn,
                    reason,
                    is_dir: (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0,
                    file_name: name,
                });
                pos += rec_len;
            }
            if next_usn == cursor {
                break;
            }
            cursor = next_usn;
        }
        unsafe {
            CloseHandle(h);
        }
        Ok((out_records, cursor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregate_only_noop_retires_stale_candidate_vector_without_io() {
        use fadda_core::{FileCandidateCoverage, IndexedFileEntry, SmartFileCategory};
        let mut index = PersistentIndex::new(1, 2, 100);
        index.indexed_files.push(IndexedFileEntry {
            path: std::path::PathBuf::from("fabricated-stale.log"),
            name: "fabricated-stale.log".into(),
            size_bytes: 262144,
            mtime_secs: 1,
            parent_frn: 8,
            category: SmartFileCategory::LogOrDump,
        });
        // Empty record batch returns before path_to_frn/stat: no filesystem.
        let report = apply_usn_delta(&mut index, Path::new("inert-fixture"), &[], 101).unwrap();
        assert_eq!(report.records_processed, 0);
        assert_eq!(report.new_cursor, 101);
        assert_eq!(index.last_usn, 101);
        assert!(index.indexed_files.is_empty());
        assert_eq!(
            index.file_candidate_coverage(),
            FileCandidateCoverage::RequiresFullAnalysis
        );
    }

    use std::fs;

    #[test]
    fn journal_wrap_and_id_change_trigger_fallback() {
        let idx = PersistentIndex::new(1, 999, 5000);
        let wrapped = UsnJournalState {
            journal_id: 999,
            first_usn: 8000,
            next_usn: 12000,
            lowest_valid_usn: 8000,
        };
        assert_eq!(
            validate_journal_cursor(&idx, &wrapped),
            Err(FallbackReason::JournalWrapped)
        );
        let reset = UsnJournalState {
            journal_id: 1000,
            first_usn: 0,
            next_usn: 12000,
            lowest_valid_usn: 0,
        };
        assert_eq!(
            validate_journal_cursor(&idx, &reset),
            Err(FallbackReason::JournalIdChanged)
        );
    }

    #[test]
    fn p3_gate_100_random_trials_match_fresh_full_scan() {
        let base = std::env::temp_dir().join("fadda_p3_gate_100");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("a/sub1")).unwrap();
        fs::create_dir_all(base.join("b")).unwrap();
        fs::write(base.join("a/f0.tmp"), vec![1u8; 512]).unwrap();

        let mut inc = PersistentIndex::build_from_walk(&base, 1, 42, 100).unwrap();
        let mut rng: u64 = 0xDEAD_BEEF_CAFE_1234;
        let mut next_rand = || {
            rng = rng
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            rng
        };

        for trial in 0..100u64 {
            let mut recs = Vec::new();
            let op = next_rand() % 4;
            let a_dir = base.join("a");
            let b_dir = base.join("b");
            let a_frn = path_to_frn(&a_dir);
            let b_frn = path_to_frn(&b_dir);

            match op {
                0 => {
                    let p = a_dir.join(format!("add_{trial}.dat"));
                    let sz = ((next_rand() % 4096) + 1) as usize;
                    fs::write(&p, vec![7u8; sz]).unwrap();
                    recs.push(UsnRecord {
                        frn: path_to_frn(&p),
                        parent_frn: a_frn,
                        usn: 101 + trial as i64,
                        reason: USN_REASON_FILE_CREATE | USN_REASON_CLOSE,
                        is_dir: false,
                        file_name: format!("add_{trial}.dat"),
                    });
                }
                1 => {
                    if let Ok(rd) = fs::read_dir(&a_dir) {
                        if let Some(ent) = rd.flatten().find(|e| e.path().is_file()) {
                            let frn = path_to_frn(&ent.path());
                            let name = ent.file_name().to_string_lossy().into_owned();
                            fs::remove_file(ent.path()).unwrap();
                            recs.push(UsnRecord {
                                frn,
                                parent_frn: a_frn,
                                usn: 101 + trial as i64,
                                reason: USN_REASON_FILE_DELETE | USN_REASON_CLOSE,
                                is_dir: false,
                                file_name: name,
                            });
                        }
                    }
                }
                2 => {
                    let sub = b_dir.join(format!("d_{trial}"));
                    fs::create_dir_all(&sub).unwrap();
                    let sub_frn = path_to_frn(&sub);
                    let fp = sub.join("x.log");
                    fs::write(&fp, vec![3u8; 777]).unwrap();
                    recs.push(UsnRecord {
                        frn: sub_frn,
                        parent_frn: b_frn,
                        usn: 101 + trial as i64,
                        reason: USN_REASON_FILE_CREATE,
                        is_dir: true,
                        file_name: format!("d_{trial}"),
                    });
                    recs.push(UsnRecord {
                        frn: path_to_frn(&fp),
                        parent_frn: sub_frn,
                        usn: 102 + trial as i64,
                        reason: USN_REASON_FILE_CREATE,
                        is_dir: false,
                        file_name: "x.log".into(),
                    });
                }
                _ => {
                    if let Ok(rd) = fs::read_dir(&a_dir) {
                        if let Some(ent) = rd.flatten().find(|e| e.path().is_file()) {
                            let frn = path_to_frn(&ent.path());
                            let new_name = format!("mv_{trial}.tmp");
                            let dst = b_dir.join(&new_name);
                            fs::rename(ent.path(), &dst).unwrap();
                            recs.push(UsnRecord {
                                frn,
                                parent_frn: a_frn,
                                usn: 101 + trial as i64,
                                reason: USN_REASON_RENAME_OLD_NAME,
                                is_dir: false,
                                file_name: new_name.clone(),
                            });
                            recs.push(UsnRecord {
                                frn,
                                parent_frn: b_frn,
                                usn: 102 + trial as i64,
                                reason: USN_REASON_RENAME_NEW_NAME,
                                is_dir: false,
                                file_name: new_name,
                            });
                        }
                    }
                }
            }

            apply_usn_delta(&mut inc, &base, &recs, 200 + trial as i64).unwrap();
            let fresh = PersistentIndex::build_from_walk(&base, 1, 42, 200 + trial as i64).unwrap();

            let root_frn = path_to_frn(&base);
            assert_eq!(
                inc.nodes[&root_frn].subtree_bytes, fresh.nodes[&root_frn].subtree_bytes,
                "Trial {trial} subtree_bytes mismatch"
            );
            assert_eq!(
                inc.nodes[&root_frn].subtree_files, fresh.nodes[&root_frn].subtree_files,
                "Trial {trial} subtree_files mismatch"
            );
            assert_eq!(
                inc.nodes.len(),
                fresh.nodes.len(),
                "Trial {trial} dir count mismatch"
            );
        }
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn warm_file_only_delta_updates_ancestors_incrementally_without_topology_drift() {
        let base = std::env::temp_dir().join("fadda_usn_fast_path_test");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("a/sub")).unwrap();
        fs::write(base.join("a/sub/f1.dat"), vec![1u8; 1000]).unwrap();
        fs::write(base.join("root_file.dat"), vec![2u8; 500]).unwrap();

        let mut inc = PersistentIndex::build_from_walk(&base, 1, 7, 10).unwrap();
        let root_frn = path_to_frn(&base);
        let sub_frn = path_to_frn(&base.join("a/sub"));

        // Modify a leaf file AND a root-level file (pure file events -> fast O(dirty * depth) path)
        fs::write(base.join("a/sub/f2.dat"), vec![3u8; 2500]).unwrap();
        fs::write(base.join("root_file.dat"), vec![2u8; 900]).unwrap();
        let recs = vec![
            UsnRecord {
                frn: path_to_frn(&base.join("a/sub/f2.dat")),
                parent_frn: sub_frn,
                usn: 11,
                reason: USN_REASON_FILE_CREATE | USN_REASON_CLOSE,
                is_dir: false,
                file_name: "f2.dat".into(),
            },
            UsnRecord {
                frn: path_to_frn(&base.join("root_file.dat")),
                parent_frn: root_frn,
                usn: 12,
                reason: USN_REASON_DATA_EXTEND | USN_REASON_CLOSE,
                is_dir: false,
                file_name: "root_file.dat".into(),
            },
        ];

        apply_usn_delta(&mut inc, &base, &recs, 12).unwrap();
        let fresh = PersistentIndex::build_from_walk(&base, 1, 7, 12).unwrap();
        assert_eq!(
            inc.nodes[&sub_frn].subtree_bytes,
            fresh.nodes[&sub_frn].subtree_bytes
        );
        assert_eq!(
            inc.nodes[&root_frn].subtree_bytes,
            fresh.nodes[&root_frn].subtree_bytes
        );
        assert_eq!(
            inc.nodes[&root_frn].subtree_files,
            fresh.nodes[&root_frn].subtree_files
        );
        let _ = fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod usn_enum_baseline_tests;
